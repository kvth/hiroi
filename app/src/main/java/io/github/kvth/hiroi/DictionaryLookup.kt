package io.github.kvth.hiroi

import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.content.ActivityNotFoundException
import android.content.ClipboardManager
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Rect
import android.util.Log
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.text.InputType
import android.view.WindowManager
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.Toast
import io.github.kvth.hiroi.anki.AnkiDroidApi
import io.github.kvth.hiroi.anki.AnkiBridge
import io.github.kvth.hiroi.anki.AnkiException
import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.anki.AnkiTemplates
import io.github.kvth.hiroi.anki.CardEditDialog
import io.github.kvth.hiroi.anki.CardEditing
import io.github.kvth.hiroi.anki.CardEdits
import io.github.kvth.hiroi.anki.CardFormat
import io.github.kvth.hiroi.anki.WordNote
import io.github.kvth.hiroi.anki.encode
import io.github.kvth.hiroi.anki.Furigana
import io.github.kvth.hiroi.anki.OfflineExamples
import io.github.kvth.hiroi.anki.ScreenshotBox
import io.github.kvth.hiroi.audio.AudioPlayer
import io.github.kvth.hiroi.audio.AudioSettings
import io.github.kvth.hiroi.audio.AudioSource
import io.github.kvth.hiroi.audio.AudioSources
import io.github.kvth.hiroi.settings.KeyValueStore
import io.github.kvth.hiroi.settings.activeProfile
import io.github.kvth.hiroi.settings.preferences
import io.github.kvth.hiroi.translation.Translations
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong

/**
 * The results of a lookup session in [web], a WebView, on the phone: the session is the Rust
 * core's (HiroiNative's session*, rust/crates/hiroi-android/src/session.rs), this its host and
 * the page's bridge to it. Used by the overlay, the search screen and the kanji page.
 * [documentTitle] and [screenshot] fill a card's {document-title} and {screenshot}; [source] its
 * {url}, {screenshot-picture} and {playback-time}. With [briefs], results found come with the
 * word in short ([LookupOutcome.Found.brief]). While [ankiLocked], Anki isn't reached at all
 * (the overlay over the lock screen): the session sees it as not set up ([WithoutAnki]), so the
 * results have no card buttons and nothing is asked of Anki; what the page or the word in short
 * still asks of it is refused with a short message.
 */
class DictionaryLookup(
    private val activity: Activity,
    private val documentTitle: () -> String,
    private val screenshot: () -> Bitmap?,
    /** The text selected where the word was looked up, for {popup-selection-text}. */
    private val selection: () -> String = { "" },
    /** What the app the text is from showed about where it's from (its url the page's address) */
    private val source: () -> ScreenSource = { ScreenSource() },
    /** A finger swiped sideways across the results: to the next word (true) or the one before */
    private val onSwipe: (next: Boolean) -> Unit = {},
    private val briefs: Boolean = false,
    /** Anki may not be used now: the phone is locked, the overlay shown over the lock screen */
    private val ankiLocked: () -> Boolean = { false },
    /** Where on the screen the text is (its box), for a cropped {screenshot}; null for all of it */
    private val screenshotArea: () -> Rect? = { null },
) {
    private val anki = AnkiSettings(activity)

    /** Anki as the settings choose it, for the Rust's cards ("anki.<method>") */
    private val ankiBridge = AnkiBridge { anki.client() }

    /** A card's screenshots while the Rust has them, by the number it knows them by */
    private val shots = ConcurrentHashMap<Long, Map<String, Bitmap>>()
    private val nextShots = AtomicLong()

    init {
        RustCore.start(activity)
    }

    private val session: Long = HiroiNative.sessionOpen(
        Host(),
        StoreBridge(activity.preferences("dictionaries")),
        StoreBridge(WithoutAnki(activity.preferences("anki"), ankiLocked)),
        StoreBridge(activity.preferences("audio")),
        // The words from Anki for the results' rules of words and kanji (crate marks)
        StoreBridge(activity.preferences("marks")),
        activity.activeProfile(),
        // Theme colours, so the results match the panel
        JSONArray(listOf(android.R.attr.textColorPrimary, android.R.attr.textColorSecondary, android.R.attr.colorAccent, android.R.attr.colorBackground).map { css(themeColor(it)) }).toString(),
        briefs,
    )

    @Volatile
    private var closed = false

    init {
        // Tatoeba's sentences on the phone, for the results' examples and cards (downloaded if they may be)
        OfflineExamples.start(activity)
    }

    @SuppressLint("SetJavaScriptEnabled")
    val web: WebView = WebView(activity).apply {
        setBackgroundColor(Color.TRANSPARENT)
        // Only Hiroi's own HTML: nothing from the network or files, script just for the page's buttons.
        settings.javaScriptEnabled = true
        settings.blockNetworkLoads = true
        settings.allowFileAccess = false
        settings.allowContentAccess = false
        addJavascriptInterface(Bridge(), "Hiroi")
        webViewClient = object : WebViewClient() {
            override fun onPageFinished(view: WebView, url: String?) {
                loaded = true
                pending.forEach { view.evaluateJavascript(it, null) }
                pending.clear()
            }

            /** The page is never left: a dictionary's link out (Wikipedia) opens in the browser */
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                if (request.isForMainFrame && request.hasGesture()) openLink(request.url)
                return true
            }
        }
        // One page for all results, which each lookup's script fills
        loadDataWithBaseURL(null, run("shell").orEmpty(), "text/html", "utf-8", null)
    }

    /**
     * A link in the results (structured_html.rs keeps only http and https ones) opened in the
     * browser. From the overlay on the lock screen, it shows once the phone is unlocked.
     */
    private fun openLink(url: android.net.Uri) {
        if (url.scheme?.lowercase() !in setOf("http", "https") || url.host.isNullOrEmpty()) return
        try {
            activity.startActivity(Intent(Intent.ACTION_VIEW, url).addCategory(Intent.CATEGORY_BROWSABLE))
        } catch (_: ActivityNotFoundException) {
            Toast.makeText(activity, activity.getString(R.string.no_browser, url.toString()), Toast.LENGTH_LONG).show()
        }
    }

    /** Whether the results page has loaded; scripts for it wait in [pending] until it has. */
    private var loaded = false
    private val pending = mutableListOf<String>()

    private val player by lazy { AudioPlayer(activity) }

    private fun run(kind: String, args: String = ""): String? = if (closed) null else HiroiNative.sessionRun(session, kind, args)

    /** Asks the session for [kind] with [args]; [onAnswer] gets what comes back, on the main thread */
    private fun ask(kind: String, args: JSONObject, onAnswer: (method: String, answer: String) -> Unit) {
        if (closed) return
        HiroiNative.sessionAsk(session, kind, args.toString()) { method, answer ->
            onMain { onAnswer(method, answer) }
            null
        }
    }

    private fun lookingUp(kind: String, args: JSONObject, onResult: (LookupOutcome) -> Unit) =
        ask(kind, args) { _, answer -> onResult(LookupOutcome.of(answer)) }

    /** Runs [action] on the main thread (at once if this is it), unless the activity is gone */
    private fun onMain(action: () -> Unit) = activity.runOnUiThread { if (!activity.isDestroyed && !closed) action() }

    /** [screen]: tells the screens the text is from apart, for counting the word looked up; null not to count it */
    fun lookUp(text: String, offset: Int, screen: Int? = null, page: PageMarkup = PageMarkup(), until: Int = text.length, onResult: (LookupOutcome) -> Unit) {
        val markup = JSONObject()
            .put("rubies", JSONArray(page.rubies.map { JSONArray().put(it.start).put(it.end).put(it.reading) }))
            .put("links", JSONArray(page.links.map { JSONArray().put(it.start).put(it.end).put(it.url) }))
            .put("anchor", page.anchor)
        val args = JSONObject().put("text", text).put("offset", offset).put("page", markup).put("until", until)
        if (screen != null) args.put("screen", screen)
        lookingUp("lookUp", args, onResult)
    }

    fun countLookedUp(found: LookupOutcome.Found, screen: Int) {
        run("count", JSONObject().put("found", found.handle).put("screen", screen).toString())
    }

    fun parse(text: String, onResult: (List<List<Furigana.Segment>>) -> Unit) =
        ask("parse", JSONObject().put("text", text)) { _, answer -> onResult(LookupOutcome.segments(answer)) }

    fun lookUpWildcard(wildcard: RustSetup.Wildcard, onResult: (LookupOutcome) -> Unit) =
        lookingUp("lookUpWildcard", JSONObject().put("query", wildcard.query).put("questionMarks", wildcard.questionMarks), onResult)

    fun lookUpCompleting(text: String, offset: Int, onResult: (LookupOutcome) -> Unit) =
        lookingUp("lookUpCompleting", JSONObject().put("text", text).put("offset", offset), onResult)

    fun lookUpWord(expression: String, reading: String, onResult: (LookupOutcome) -> Unit) =
        lookingUp("lookUpWord", JSONObject().put("expression", expression).put("reading", reading), onResult)

    fun lookUpLatin(query: String, kana: String?, correctRomaji: Boolean, onResult: (LookupOutcome) -> Unit) =
        lookingUp("lookUpLatin", JSONObject().put("query", query).put("kana", kana).put("correctRomaji", correctRomaji), onResult)

    fun lookUpKanji(character: String, onResult: (LookupOutcome) -> Unit) = lookingUp("lookUpKanji", JSONObject().put("character", character), onResult)

    fun wordsWith(kanji: String, limit: Int, onResult: (List<Pair<String, String>>) -> Unit) =
        ask("wordsWith", JSONObject().put("kanji", kanji).put("limit", limit)) { _, answer ->
            val words = JSONArray(answer)
            onResult(List(words.length()) { i -> words.getJSONArray(i).let { it.getString(0) to it.getString(1) } })
        }

    /** A word with a kanji, for its cue in writing practice: its reading ("" in kana), what it means in short, and where in the reading the kanji is read (none where that can't be told) */
    class ExampleWord(val word: String, val reading: String, val means: String, val read: List<IntRange> = emptyList())

    /** [limit] of the dictionaries' words with [kanji] in them, the commonest first, from the [from]th, and where the next ones are (null: there are no more) */
    fun exampleWords(kanji: String, from: Int, limit: Int, onResult: (List<ExampleWord>, Int?) -> Unit) =
        ask("exampleWords", JSONObject().put("kanji", kanji).put("from", from).put("limit", limit)) { _, answer ->
            val o = JSONObject(answer)
            val words = o.getJSONArray("words")
            onResult(
                List(words.length()) { i ->
                    val word = words.getJSONArray(i)
                    val read = word.getJSONArray(3)
                    ExampleWord(
                        word.getString(0),
                        word.getString(1),
                        word.getString(2),
                        List(read.length()) { n -> read.getJSONArray(n).let { it.getInt(0) until it.getInt(1) } },
                    )
                },
                if (o.isNull("next")) null else o.getInt("next"),
            )
        }

    /** What a kanji's cue for writing practice says of it, without it: its meanings and readings, none without a kanji dictionary that has it */
    class KanjiBrief(val meanings: List<String>, val on: List<String>, val kun: List<String>)

    fun kanjiBrief(character: String, onResult: (KanjiBrief) -> Unit) =
        ask("kanjiBrief", JSONObject().put("character", character)) { _, answer ->
            val o = JSONObject(answer)
            fun list(key: String) = o.optJSONArray(key)?.let { a -> List(a.length()) { a.getString(it) } }.orEmpty()
            onResult(KanjiBrief(list("meanings"), list("on"), list("kun")))
        }

    fun cancel() {
        run("cancel")
    }

    /** The term dictionaries lookups search, by title; null for all those turned on */
    var scope: Set<String>?
        get() = run("scope")?.takeIf { it != "null" }?.let { JSONArray(it) }?.let { a -> List(a.length()) { a.getString(it) }.toSet() }
        set(value) {
            run("setScope", if (value == null) "null" else JSONArray(value.toList()).toString())
        }

    fun back(): Boolean = run("back") == "true"

    /** The sentence around [text]'s word at [start]..[end], as the dictionary settings' sentence parsing takes it; null once closed */
    fun sentence(text: String, start: Int, end: Int): Pair<Int, Int>? =
        run("sentence", JSONObject().put("text", text).put("start", start).put("end", end).toString())?.let { JSONArray(it) }?.let { it.getInt(0) to it.getInt(1) }

    /** What a tile's tap does, with its word and reading; null to open it in place */
    var onTileSearch: ((expression: String, reading: String) -> Unit)? = null
        set(value) {
            field = value
            listen("tileSearch", value?.let { f -> { a: JSONArray -> f(a.getString(0), a.getString(1)) } })
        }

    /** Tells the session's [kind] to [listener] (each told a JSON array or object as its JSONArray, or JSONObject) on the main thread */
    private fun <T> listen(kind: String, listener: ((T) -> Unit)?) {
        if (closed) return
        HiroiNative.sessionListen(session, kind, listener?.let { l ->
            HiroiNative.Bridge { _, args ->
                @Suppress("UNCHECKED_CAST")
                val value = (if (args.startsWith("[")) JSONArray(args) else JSONObject(args)) as T
                onMain { l(value) }
                null
            }
        })
    }

    /** Scrolls the results to [y] (CSS pixels), as they were left, once the page has taken them ([scrollY]) */
    fun scrollTo(y: Int) {
        if (loaded) web.evaluateJavascript("returnTo($y)", null) else pending += "returnTo($y)"
    }

    /** Opens the card of kanji [character] of the first result's word ([LookupOutcome.Found.cardKanji]), as tapping it in its headword does */
    fun openKanji(found: LookupOutcome.Found, character: String) {
        val k = found.cardKanji.indexOf(character).takeIf { it >= 0 } ?: return
        if (loaded) web.evaluateJavascript("openKanji(0, $k)", null) else pending += "openKanji(0, $k)"
    }

    /** How far the results are scrolled, in CSS pixels */
    val scrollY: Int get() = (web.scrollY / web.resources.displayMetrics.density).toInt()

    fun show(found: LookupOutcome.Found) {
        run("show", found.handle.toString())
    }

    /** Plays the shown results' result [index]'s word, as its 🔊 does */
    fun playAudio(index: Int) = handle(JSONObject().put("type", "playAudio").put("index", index))

    /** Adds a card for the shown results' result [index], as its card button does (cancels one being added) */
    fun addCard(index: Int) = handle(JSONObject().put("type", "addCard").put("index", index).put("marks", JSONArray()))

    /** Opens the card dialog for the shown results' result [index], as its card button long-pressed does */
    fun editCard(index: Int) = handle(JSONObject().put("type", "editCard").put("index", index).put("marks", JSONArray()))

    private fun handle(message: JSONObject) {
        if (refusedLocked(message)) return
        run("handle", message.toString())
    }

    /**
     * Whether [message] (the page's, or the word in short's) would use Anki while [ankiLocked]: a
     * card button, its dialog or Open in Anki of a page shown before the phone was locked. Says
     * why, instead.
     */
    private fun refusedLocked(message: JSONObject): Boolean {
        if (message.optString("type") !in ANKI_MESSAGES || !ankiLocked()) return false
        Toast.makeText(activity, R.string.anki_locked, Toast.LENGTH_SHORT).show()
        return true
    }

    /** Refuses what reaches Anki while [ankiLocked]: what the session asks of it fails, saying why */
    private fun <T> unlocked(use: () -> T): T {
        if (ankiLocked()) throw AnkiException(activity.getString(R.string.anki_locked))
        return use()
    }

    /** The results' tabs, chosen from outside the page */
    var onTabs: ((tabs: List<Pair<String, Int>>, selected: String) -> Unit)? = null
        set(value) {
            field = value
            listen("tabs", value?.let { f ->
                { o: JSONObject ->
                    val tabs = o.getJSONArray("tabs")
                    f(List(tabs.length()) { i -> tabs.getJSONArray(i).let { it.getString(0) to it.getInt(1) } }, o.getString("selected"))
                }
            })
        }

    /** Shows the results in [tab] ("" for All), and the next results too */
    fun selectTab(tab: String) {
        run("selectTab", tab)
    }

    /** Opens the shown results' result [index]'s notes in Anki, as its Open in Anki does */
    fun openNote(index: Int) = handle(JSONObject().put("type", "openNote").put("index", index))

    /** Told what the shown results' card buttons say */
    var onCard: ((index: Int, label: String, enabled: Boolean, kind: String, inAnki: Boolean) -> Unit)? = null
        set(value) {
            field = value
            // Not while Anki's locked away: a check that came back after the phone was locked
            listen("card", value?.let { f -> { a: JSONArray -> if (!ankiLocked()) f(a.getInt(0), a.getString(1), a.getBoolean(2), a.getString(3), a.getBoolean(4)) } })
        }

    /** Told how the shown results' 🔊 are: "loading", "speech" (no recording, so text-to-speech says it), "none" or "" */
    /**
     * What a kanji card's ✎ Practise does with its kanji: the kanji page's writing practice, from
     * anywhere (over the lock screen, once it's unlocked); the kanji page itself practises it there
     */
    var onPractise: ((kanji: String) -> Unit)? = null
        set(value) {
            field = value
            listen("practise", value?.let { f -> { a: JSONArray -> f(a.getString(0)) } })
        }

    init {
        onPractise = { kanji ->
            val intent = KanjiActivity.practiseIntent(activity, kanji)
            // The overlay is a task of its own (the assistant's); in the app's, the page goes on top
            if (activity is LookupActivity) intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            activity.startActivity(intent)
        }
    }

    var onAudio: ((index: Int, state: String) -> Unit)? = null
        set(value) {
            field = value
            listen("audio", value?.let { f -> { a: JSONArray -> f(a.getInt(0), a.getString(1)) } })
        }

    /** Says [text] with the phone's Japanese voice, instead of what plays; [onEnd] once it's over, stopped or not */
    fun speak(text: String, onEnd: () -> Unit) {
        if (closed) return
        player.speak(text, AudioSettings(activity).volume, onEnd) { Toast.makeText(activity, R.string.audio_no_tts, Toast.LENGTH_LONG).show() }
    }

    fun stopAudio() {
        if (!closed) player.stop()
    }

    fun close() {
        if (closed) return
        closed = true
        HiroiNative.sessionClose(session)
        player.release()
        web.destroy()
    }

    /** What the page sends (the results page's hiroi()), handed to the session on the main thread */
    private inner class Bridge {
        @JavascriptInterface
        fun post(message: String) {
            val swipe = runCatching { JSONObject(message).takeIf { it.optString("type") == "swipe" } }.getOrNull()
            activity.runOnUiThread {
                if (activity.isDestroyed || closed) return@runOnUiThread
                when {
                    swipe != null -> onSwipe(swipe.optBoolean("next"))
                    runCatching { refusedLocked(JSONObject(message)) }.getOrDefault(false) -> {}
                    else -> run("handle", message)
                }
            }
        }
    }

    /** The session's host, for the Rust (session.rs's Host): method names and arguments as it sends them */
    private inner class Host : HiroiNative.BytesBridge {
        override fun call(method: String, args: String): String? = when (method) {
            "onMain" -> null.also { activity.runOnUiThread { HiroiNative.runMain(args.toLong(), !activity.isDestroyed) } }
            "onMainOr" -> null.also { activity.runOnUiThread { HiroiNative.runMain(args.toLong(), !(activity.isFinishing || activity.isDestroyed)) } }
            // A duplicate check can finish before the page has loaded
            "runScript" -> null.also { onUi { if (loaded) web.evaluateJavascript(args, null) else pending += args } }
            "text" -> JSONObject(args).let { o ->
                val a = o.getJSONArray("args")
                activity.getString(LookupText.valueOf(o.getString("name")).resource(), *Array(a.length()) { a.get(it) })
            }
            "toast" -> null.also { onUi { Toast.makeText(activity, args, Toast.LENGTH_LONG).show() } }
            "message" -> null.also {
                onUi {
                    if (!activity.isFinishing) AlertDialog.Builder(activity).setMessage(args).setPositiveButton(android.R.string.ok, null).show()
                }
            }
            // The app's, as the activity is gone
            // Also once the window is gone: a card's "Added" after the overlay closed
            "notice" -> null.also { activity.applicationContext.let { app -> android.os.Handler(app.mainLooper).post { Toast.makeText(app, args, Toast.LENGTH_LONG).show() } } }
            "log" -> null.also {
                val o = JSONObject(args)
                if (o.isNull("error")) Log.d(TAG, o.getString("message")) else Log.w(TAG, o.getString("message") + ": " + o.getString("error"))
            }
            "documentTitle" -> documentTitle()
            "selection" -> selection()
            "pageUrl" -> source().url.orEmpty()
            "playbackTime" -> source().playbackTime.orEmpty()
            "hiroiVersion" -> HIROI_VERSION
            "translate" -> runCatching { Translations(activity).translate(args).text }
                .fold({ JSONObject().put("text", it) }, { JSONObject().put("error", it.message ?: it.javaClass.simpleName) }).toString()
            "clipboardText" -> clipboardText()
            // AnkiDroid's card browser (AnkiDroidApi.browse)
            "browseInLocalAnki" -> JSONObject(args).let { unlocked { AnkiDroidApi.browse(activity, it.getString("query"), it.getLong("note")).toString() } }
            "speak" -> null.also {
                val o = JSONObject(args)
                val id = o.getLong("failure")
                onUi { player.speak(o.getString("text"), o.getInt("volume")) { HiroiNative.runMain(id, true) } }
            }
            "playFallback" -> null.also { JSONObject(args).let { o -> onUi { player.playFallback(o.getString("sound"), o.getInt("volume")) } } }
            "audioSourceLabel" -> JSONObject(args).let { AudioSources.label(activity, AudioSource(it.getString("type"), it.optString("url"))) }
            "choose" -> null.also {
                val o = JSONObject(args)
                val items = o.getJSONArray("items")
                onUi {
                    AlertDialog.Builder(activity)
                        .setTitle(o.getString("title"))
                        .setItems(Array(items.length()) { items.getString(it) }) { _, which -> HiroiNative.answer(o.getLong("id"), which.toString()) }
                        .setOnCancelListener { HiroiNative.answer(o.getLong("id"), null) }
                        .show()
                }
            }
            "editText" -> null.also { JSONObject(args).let { o -> onUi { editText(o) } } }
            "editCard" -> null.also {
                JSONObject(args).let { o ->
                    onUi {
                        if (!ankiLocked()) return@onUi editCard(o.getLong("id"), o.getJSONObject("editing"))
                        Toast.makeText(activity, R.string.anki_locked, Toast.LENGTH_SHORT).show()
                        HiroiNative.answer(o.getLong("id"), null)
                    }
                }
            }
            // Yomitan's templates in their hidden WebView: the result as a one-item array
            "templates" -> JSONObject(args).let { o -> JSONArray().put(AnkiTemplates.call(activity, o.getString("method"), o.getJSONObject("args")) ?: JSONObject.NULL).toString() }
            "screenshots" -> screenshots()
            "forgetScreenshots" -> null.also { shots.remove(args.toLong()) }
            else -> if (method.startsWith("anki.")) unlocked { ankiBridge.call(method.removePrefix("anki."), args) } else throw IllegalArgumentException("no such method: $method")
        }

        override fun bytes(method: String, args: String): ByteArray? = when (method) {
            "screenshot" -> JSONObject(args).let { o -> shots[o.getLong("id")]?.get(o.getString("which"))?.encode(o.getString("format"), o.getInt("quality")) }
            else -> throw IllegalArgumentException("no such method: $method")
        }

        override fun send(method: String, args: String, data: ByteArray): String? = when (method) {
            "play" -> null.also { onUi { player.play(data, args.toInt()) } }
            "anki.storeMediaFile" -> unlocked { ankiBridge.storeMediaFile(args, data) }
            else -> throw IllegalArgumentException("no such method: $method")
        }

        /**
         * The screenshots a card gets, kept until the Rust lets them go ("forgetScreenshots"):
         * the screen, the box cut out of it with a margin, the picture under the text, and where
         * the box is on the screen and on the picture (cards.rs's screenshots)
         */
        private fun screenshots(): String? {
            val full = screenshot() ?: return null
            val area = screenshotArea()
            val around = source().pictureAround(area?.box())?.rect()
            val picture = around?.let { crop(full, it, margin = false) }
            // The box in the screenshot's pixels, and in the picture's (cut out as crop() cuts it), the part on each
            val box = boxIn(area, Rect(0, 0, full.width, full.height))
            val pictureBox = around?.let { Rect(it) }?.takeIf { it.intersect(0, 0, full.width, full.height) && !it.isEmpty }?.let { boxIn(area, it) }
            val id = nextShots.incrementAndGet()
            shots[id] = listOfNotNull("full" to full, "region" to crop(full, area), picture?.let { "picture" to it }).toMap()
            fun json(b: ScreenshotBox?) = b?.let { JSONArray(listOf(it.left, it.top, it.right, it.bottom, it.width, it.height)) } ?: JSONObject.NULL
            return JSONObject().put("id", id).put("full", true).put("region", true).put("picture", picture != null)
                .put("box", json(box)).put("pictureBox", json(pictureBox)).toString()
        }

        /** The dialog of a long-pressed ＋ Anki, asking the Rust for what it shows ([HiroiNative.editingAsk]) */
        private fun editCard(id: Long, e: JSONObject) {
            fun pair(a: JSONArray) = a.getInt(0) to a.getInt(1)
            fun <T> asking(kind: String, arg: String, done: (Result<T>) -> Unit, value: (Any) -> T) =
                HiroiNative.editingAsk(id, kind, arg) { _, answer ->
                    val o = JSONObject(answer)
                    onUi { done(if (o.has("error")) Result.failure(AnkiException(o.getString("error"))) else Result.success(value(o.get("value")))) }
                    null
                }
            val editing = CardEditing(
                e.getString("text"), pair(e.getJSONArray("sentence")), pair(e.getJSONArray("word")), CardFormat.fromJson(e.getString("format")),
                translate = { sentence, done -> asking("translate", sentence, done) { it as String } },
                decks = { done -> asking("decks", "", done) { v -> (v as JSONArray).let { a -> List(a.length()) { a.getString(it) } } } },
                notes = { done ->
                    asking("notes", "", done) { v ->
                        (v as JSONArray).let { a -> List(a.length()) { a.getJSONObject(it).let { n -> WordNote(n.getLong("id"), n.getString("context"), n.getBoolean("studied")) } } }
                    }
                },
            )
            CardEditDialog(activity, anki, editing, onDone = { edits -> HiroiNative.answer(id, editsJson(edits).toString()) }, onCancelled = { HiroiNative.answer(id, null) }).show()
        }

        /** What the dialog chose, as cards.rs's card_edits reads it */
        private fun editsJson(edits: CardEdits) = JSONObject()
            .put("sentence", edits.sentence?.let { JSONObject().put("text", it.text).put("offset", it.offset) } ?: JSONObject.NULL)
            .put("translation", edits.translation)
            .put("hint", edits.hint)
            .put("picture", edits.picture.name)
            .put("tags", JSONArray(edits.tags))
            .put("deck", edits.deck)
            .put("fields", JSONObject(edits.fields as Map<*, *>))
            .put("context", edits.context)
            .put("duplicate", edits.duplicate?.name)

        private fun editText(o: JSONObject) {
            val id = o.getLong("id")
            val input = EditText(activity).apply {
                setText(o.getString("text"))
                setSelection(this.text.length)
                this.hint = o.getString("hint")
                inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
                minLines = 2
                maxLines = 8
            }
            val pad = (20 * activity.resources.displayMetrics.density).toInt()
            val dialog = AlertDialog.Builder(activity)
                .setTitle(o.getString("title"))
                .setView(FrameLayout(activity).apply {
                    setPadding(pad, 0, pad, 0)
                    addView(input)
                })
                .setPositiveButton(android.R.string.ok) { _, _ -> HiroiNative.answer(id, input.text.toString()) }
                .setNegativeButton(android.R.string.cancel) { _, _ -> HiroiNative.answer(id, null) }
                .setOnCancelListener { HiroiNative.answer(id, null) }
                .create()
            // The keyboard comes up with it, to write right away
            dialog.window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE)
            dialog.show()
            input.requestFocus()
        }
    }

    /** Runs [action] on the main thread: at once if this is it, else as soon as it can */
    private fun onUi(action: () -> Unit) = activity.runOnUiThread { if (!activity.isDestroyed) action() }

    /** The clipboard's text, for {clipboard-text}; Hiroi is in the foreground, so it may read it. */
    private fun clipboardText(): String? =
        activity.getSystemService(ClipboardManager::class.java)?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(activity)?.toString()

    /** Where [area] (screen coordinates) is in [image], a part of the screen, in its pixels; null without an area or if it's outside */
    private fun boxIn(area: Rect?, image: Rect): ScreenshotBox? {
        val inside = area?.let { Rect(it) }?.takeIf { it.intersect(image) && !it.isEmpty } ?: return null
        return ScreenshotBox(inside.left - image.left, inside.top - image.top, inside.right - image.left, inside.bottom - image.top, image.width(), image.height())
    }

    /** [area] of [full] (screen coordinates) with a [margin] around it, within the picture; all of it without an area. */
    private fun crop(full: Bitmap, area: Rect?, margin: Boolean = true): Bitmap {
        if (area == null) return full
        val margin = if (margin) (CROP_MARGIN_DP * activity.resources.displayMetrics.density).toInt() else 0
        val inside = Rect(area.left - margin, area.top - margin, area.right + margin, area.bottom + margin)
        if (!inside.intersect(0, 0, full.width, full.height) || inside.isEmpty) return full
        return Bitmap.createBitmap(full, inside.left, inside.top, inside.width(), inside.height())
    }

    private fun css(color: Int) = String.format("#%06X", color and 0xFFFFFF)

    private fun themeColor(attr: Int): Int {
        val attrs = activity.obtainStyledAttributes(intArrayOf(attr))
        try {
            return attrs.getColor(0, Color.WHITE)
        } finally {
            attrs.recycle()
        }
    }

    /**
     * The Anki settings as the session reads them, but while [locked] without the deck, the field
     * and the card format: Anki then isn't set up as far as the session knows (AnkiSettings.enabled,
     * CardFormat.complete), so its results have no card buttons and it asks Anki nothing. Back
     * as they are once unlocked, for the next results.
     */
    private class WithoutAnki(private val store: KeyValueStore, private val locked: () -> Boolean) : KeyValueStore by store {
        override fun getString(key: String, default: String?): String? =
            if (key in SETTING_UP && locked()) default else store.getString(key, default)

        private companion object {
            val SETTING_UP = setOf("deck", "field", "card_format")
        }
    }

    private companion object {
        const val TAG = "HiroiLookup"

        /** What the results page sends that uses Anki (lookup_session.rs's handle) */
        val ANKI_MESSAGES = setOf("addCard", "editCard", "openNote")
        const val CROP_MARGIN_DP = 12

        fun LookupText.resource(): Int = when (this) {
            LookupText.SEARCH_PREPARING_SUFFIX -> R.string.search_preparing_suffix
            LookupText.SECTION_JAPANESE -> R.string.section_japanese
            LookupText.SECTION_MEANING -> R.string.section_meaning
            LookupText.SECTION_DID_YOU_MEAN -> R.string.section_did_you_mean
            LookupText.SECTION_COMPLETIONS -> R.string.section_completions
            LookupText.SECTION_TYPED_AND_COMPLETIONS -> R.string.section_typed_and_completions
            LookupText.NO_MATCH -> R.string.no_match
            LookupText.SEARCH_MEANING_UNAVAILABLE -> R.string.search_meaning_unavailable
            LookupText.NO_DICTIONARIES -> R.string.no_dictionaries
            LookupText.NO_ENABLED_DICTIONARIES -> R.string.no_enabled_dictionaries
            LookupText.NOT_JAPANESE -> R.string.not_japanese
            LookupText.LOOKUP_FAILED -> R.string.lookup_failed
            LookupText.AUDIO_NO_TTS -> R.string.audio_no_tts
            LookupText.AUDIO_MENU_NONE -> R.string.audio_menu_none
            LookupText.AUDIO_MENU_TITLE -> R.string.audio_menu_title
            LookupText.ANKI_IN_DECK -> R.string.anki_in_deck
            LookupText.ANKI_UNREACHABLE -> R.string.anki_unreachable
            LookupText.ANKI_DUPLICATE -> R.string.anki_duplicate
            LookupText.ANKI_OVERWRITE -> R.string.anki_overwrite
            LookupText.ANKI_ADD_AGAIN -> R.string.anki_add_again
            LookupText.ANKI_OPEN_NOTES -> R.string.anki_open_notes
            LookupText.ANKI_CONTEXT_ONE -> R.string.anki_context_one
            LookupText.ANKI_CONTEXTS -> R.string.anki_contexts
            LookupText.ANKI_CONTEXTS_DETAILS -> R.string.anki_contexts_details
            LookupText.ANKI_NO_CONTEXT -> R.string.anki_no_context
            LookupText.ANKI_OTHER_FORMS -> R.string.anki_other_forms
            LookupText.ANKI_OPEN -> R.string.anki_open
            LookupText.ANKI_OVERWRITING -> R.string.anki_overwriting
            LookupText.ANKI_REPLACE -> R.string.anki_replace
            LookupText.ANKI_REPLACING -> R.string.anki_replacing
            LookupText.ANKI_REPLACED -> R.string.anki_replaced
            LookupText.ANKI_ADDING -> R.string.anki_adding
            LookupText.ANKI_TEMPLATE_ERRORS -> R.string.anki_template_errors
            LookupText.DEDUP_UPDATE_FAILED_TOAST -> R.string.dedup_update_failed_toast
            LookupText.DEDUP_UPDATED_TOAST -> R.string.dedup_updated_toast
            LookupText.DEDUP_CHANGED_TOAST -> R.string.dedup_changed_toast
            LookupText.ANKI_OVERWRITTEN -> R.string.anki_overwritten
            LookupText.ANKI_ADDED -> R.string.anki_added
            LookupText.ANKI_ADD -> R.string.anki_add
            LookupText.ANKI_ADD_FAILED -> R.string.anki_add_failed
            LookupText.ANKI_CARD_OF -> R.string.anki_card_of
            LookupText.COMMENT_TITLE -> R.string.comment_title
            LookupText.COMMENT_HINT -> R.string.comment_hint
        }
    }
}
