package io.github.kvth.hiroi

import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.content.ClipboardManager
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Rect
import android.util.Log
import android.webkit.JavascriptInterface
import android.webkit.WebView
import android.webkit.WebViewClient
import android.text.InputType
import android.view.WindowManager
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.Toast
import io.github.kvth.hiroi.marks.MarkSettings
import io.github.kvth.hiroi.marks.KnownWords
import io.github.kvth.hiroi.anki.AnkiDroidApi
import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.anki.CardCreator
import io.github.kvth.hiroi.anki.CardEditDialog
import io.github.kvth.hiroi.anki.CardEditing
import io.github.kvth.hiroi.anki.CardEdits
import io.github.kvth.hiroi.anki.Furigana
import io.github.kvth.hiroi.anki.OfflineExamples
import io.github.kvth.hiroi.anki.Screenshots
import io.github.kvth.hiroi.anki.ScreenshotBox
import io.github.kvth.hiroi.anki.asScreenshot
import io.github.kvth.hiroi.audio.AudioPlayer
import io.github.kvth.hiroi.audio.AudioSettings
import io.github.kvth.hiroi.audio.AudioSource
import io.github.kvth.hiroi.audio.AudioSources
import io.github.kvth.hiroi.audio.wordAudio
import io.github.kvth.hiroi.dictionary.DictionaryDb
import io.github.kvth.hiroi.dictionary.DictionarySettings
import io.github.kvth.hiroi.dictionary.Wildcard
import io.github.kvth.hiroi.dictionary.get
import io.github.kvth.hiroi.stats.LookupHistory
import io.github.kvth.hiroi.stats.WordComments
import io.github.kvth.hiroi.stats.get
import io.github.kvth.hiroi.translation.Translations
import org.json.JSONObject

/**
 * The results of a [LookupSession] in [web], a WebView, on the phone: the session's host and the
 * page's bridge to it. Used by the overlay and the search screen. [documentTitle] and
 * [screenshot] fill a card's {document-title} and {screenshot}; [source] its {url},
 * {screenshot-picture} and {playback-time}.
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
    /** Where on the screen the text is (its box), for a cropped {screenshot}; null for all of it */
    private val screenshotArea: () -> Rect? = { null },
) {
    private val anki = AnkiSettings(activity)
    private val audio = AudioSettings(activity)

    private val session = LookupSession(
        Host(),
        DictionaryDb.get(activity),
        DictionarySettings(activity),
        anki,
        audio,
        audio.wordAudio(activity),
        // Theme colours, so the results match the panel
        ResultsHtml.Colors(
            css(themeColor(android.R.attr.textColorPrimary)),
            css(themeColor(android.R.attr.textColorSecondary)),
            css(themeColor(android.R.attr.colorAccent)),
            css(themeColor(android.R.attr.colorBackground)),
        ),
        LookupHistory.get(activity),
        WordComments.get(activity),
    )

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
        }
        // One page for all results, which each lookup's script fills
        loadDataWithBaseURL(null, session.html.shell(), "text/html", "utf-8", null)
    }

    /** Whether the results page has loaded; scripts for it wait in [pending] until it has. */
    private var loaded = false
    private val pending = mutableListOf<String>()

    private val player by lazy { AudioPlayer(activity) }

    /** [screen]: tells the screens the text is from apart, for counting the word looked up ([LookupSession.lookUp]); null not to count it */
    fun lookUp(text: String, offset: Int, screen: Any? = null, page: PageMarkup = PageMarkup(), until: Int = text.length, onResult: (Lookup) -> Unit) =
        session.lookUp(text, offset, screen, page, until, onResult)

    fun countLookedUp(found: Lookup.Found, screen: Any) = session.countLookedUp(found, screen)

    fun parse(text: String, onResult: (List<List<Furigana.Segment>>) -> Unit) = session.parse(text, onResult)

    fun lookUpWildcard(wildcard: Wildcard, onResult: (Lookup) -> Unit) = session.lookUpWildcard(wildcard, onResult)

    fun lookUpCompleting(text: String, offset: Int, onResult: (Lookup) -> Unit) = session.lookUpCompleting(text, offset, onResult)

    fun lookUpWord(expression: String, reading: String, onResult: (Lookup) -> Unit) = session.lookUpWord(expression, reading, onResult)

    fun lookUpLatin(query: String, kana: String?, correctRomaji: Boolean, onResult: (Lookup) -> Unit) =
        session.lookUpLatin(query, kana, correctRomaji, onResult)

    fun lookUpKanji(character: String, onResult: (Lookup) -> Unit) = session.lookUpKanji(character, onResult)

    fun wordsWith(kanji: String, limit: Int, onResult: (List<Pair<String, String>>) -> Unit) = session.wordsWith(kanji, limit, onResult)

    fun cancel() = session.cancel()

    /** The term dictionaries lookups search, by title; null for all those turned on ([LookupSession.scope]) */
    var scope: Set<String>?
        get() = session.scope
        set(value) { session.scope = value }

    fun back(): Boolean = session.back()

    /** What a tile's tap does, with its word and reading ([LookupSession.onTileSearch]); null to open it in place */
    var onTileSearch: ((expression: String, reading: String) -> Unit)?
        get() = session.onTileSearch
        set(value) { session.onTileSearch = value }

    /** Scrolls the results to [y] (CSS pixels), as they were left, once the page has taken them ([scrollY]) */
    fun scrollTo(y: Int) {
        if (loaded) web.evaluateJavascript("returnTo($y)", null) else pending += "returnTo($y)"
    }

    /** Opens the card of kanji [character] of the first result's word ([Lookup.Found.cardKanji]), as tapping it in its headword does */
    fun openKanji(found: Lookup.Found, character: String) {
        val k = found.cardKanji.indexOf(character).takeIf { it >= 0 } ?: return
        if (loaded) web.evaluateJavascript("openKanji(0, $k)", null) else pending += "openKanji(0, $k)"
    }

    /** How far the results are scrolled, in CSS pixels */
    val scrollY: Int get() = (web.scrollY / web.resources.displayMetrics.density).toInt()

    fun show(found: Lookup.Found) = session.show(found)

    /** Plays the shown results' result [index]'s word, as its 🔊 does */
    fun playAudio(index: Int) = session.handle(JSONObject().put("type", "playAudio").put("index", index).toString())

    /** Adds a card for the shown results' result [index], as its card button does (cancels one being added) */
    fun addCard(index: Int) = session.handle(JSONObject().put("type", "addCard").put("index", index).put("marks", org.json.JSONArray()).toString())

    /** The results' tabs, chosen from outside the page ([LookupSession.onTabs]) */
    var onTabs: ((tabs: List<Pair<String, Int>>, selected: String) -> Unit)?
        get() = session.onTabs
        set(value) { session.onTabs = value }

    /** Shows the results in [tab] ("" for All), and the next results too */
    fun selectTab(tab: String) = session.selectTab(tab)

    /** Opens the shown results' result [index]'s notes in Anki, as its Open in Anki does */
    fun openNote(index: Int) = session.handle(JSONObject().put("type", "openNote").put("index", index).toString())

    /** Told what the shown results' card buttons say ([LookupSession.onCard]) */
    var onCard: ((index: Int, label: String, enabled: Boolean, kind: String, inAnki: Boolean) -> Unit)?
        get() = session.onCard
        set(value) { session.onCard = value }

    fun close() {
        session.close()
        player.release()
        web.destroy()
    }

    /** What the page sends ([ResultsHtml]'s hiroi()), handed to the session on the main thread */
    private inner class Bridge {
        @JavascriptInterface
        fun post(message: String) {
            val swipe = runCatching { JSONObject(message).takeIf { it.optString("type") == "swipe" } }.getOrNull()
            activity.runOnUiThread {
                if (activity.isDestroyed) return@runOnUiThread
                if (swipe != null) onSwipe(swipe.optBoolean("next")) else session.handle(message)
            }
        }
    }

    private inner class Host : LookupHost {
        override fun onMain(action: () -> Unit) = activity.runOnUiThread { if (!activity.isDestroyed) action() }

        override fun onMain(action: () -> Unit, gone: () -> Unit) =
            activity.runOnUiThread { if (activity.isFinishing || activity.isDestroyed) gone() else action() }

        // A duplicate check can finish before the page has loaded
        override fun runScript(script: String) {
            if (loaded) web.evaluateJavascript(script, null) else pending += script
        }

        override fun text(text: LookupText, vararg args: Any): String = activity.getString(text.resource(), *args)

        override fun toast(text: String) = Toast.makeText(activity, text, Toast.LENGTH_LONG).show()

        override fun message(text: String) {
            if (activity.isFinishing) return
            AlertDialog.Builder(activity)
                .setMessage(text)
                .setPositiveButton(android.R.string.ok, null)
                .show()
        }

        // The app's, as the activity is gone
        override fun notice(text: String) = Toast.makeText(activity.applicationContext, text, Toast.LENGTH_LONG).show()

        override fun log(message: String, error: Throwable?) {
            if (error == null) Log.d(TAG, message) else Log.w(TAG, message, error)
        }

        override fun documentTitle() = this@DictionaryLookup.documentTitle()

        override fun selection() = this@DictionaryLookup.selection()

        override fun pageUrl() = source().url.orEmpty()

        override fun playbackTime() = source().playbackTime.orEmpty()

        override fun hiroiVersion() = HIROI_VERSION

        override fun screenshots(): Screenshots {
            val full = screenshot() ?: return Screenshots()
            val area = screenshotArea()
            val around = source().pictureAround(area?.box())?.rect()
            val picture = around?.let { crop(full, it, margin = false).asScreenshot() }
            // The box in the screenshot's pixels, and in the picture's (cut out as crop() cuts it), the part on each
            val box = boxIn(area, Rect(0, 0, full.width, full.height))
            val pictureBox = around?.let { Rect(it) }?.takeIf { it.intersect(0, 0, full.width, full.height) && !it.isEmpty }?.let { boxIn(area, it) }
            return Screenshots(full.asScreenshot(), crop(full, area).asScreenshot(), picture, box, pictureBox)
        }

        override fun translate(sentence: String) = Translations(activity).translate(sentence).text

        override fun cardCreator(clipboard: String?) = CardCreator(activity, anki) { clipboard }

        override fun clipboardText(): String? = this@DictionaryLookup.clipboardText()

        override fun deckWords(kanji: String): List<Pair<String, Int>> {
            val settings = MarkSettings(activity)
            val deck = KnownWords.deckKanji(activity, settings) ?: return emptyList()
            val colors = settings.markColors
            return deck.words(kanji).mapNotNull { word -> colors[word.rule]?.let { word.word to it } }
        }

        override fun kanjiRule(kanji: String): Pair<String, Int>? {
            val settings = MarkSettings(activity)
            val rule = KnownWords.deckKanji(activity, settings)?.rule(kanji) ?: return null
            return settings.rules.firstOrNull { it.id == rule && it.enabled }?.let { it.name to it.argb }
        }

        override fun wordRule(word: String): WordRule? {
            val settings = MarkSettings(activity)
            if (!settings.enabled) return null
            val (rule, note, memory, formOf) = KnownWords.rule(activity, settings, word) ?: return null
            return WordRule(rule.name, rule.argb, rule.query, note.takeIf { it != word && formOf == null }, memory.takeIf { settings.memoryLevels }, formOf)
        }

        /** AnkiDroid's card browser ([AnkiDroidApi.browse]) */
        override fun browseInLocalAnki(query: String, note: Long): Boolean = AnkiDroidApi.browse(activity, query, note)

        override fun play(audio: ByteArray, volume: Int) = player.play(audio, volume)

        override fun speak(text: String, volume: Int, onFailure: () -> Unit) = player.speak(text, volume, onFailure)

        override fun playFallback(sound: String, volume: Int) = player.playFallback(sound, volume)

        override fun audioSourceLabel(source: AudioSource) = AudioSources.label(activity, source)

        override fun choose(title: String, items: List<String>, onChosen: (Int) -> Unit) {
            AlertDialog.Builder(activity)
                .setTitle(title)
                .setItems(items.toTypedArray()) { _, which -> onChosen(which) }
                .show()
        }

        override fun editText(title: String, text: String, hint: String, onDone: (String) -> Unit) {
            val input = EditText(activity).apply {
                setText(text)
                setSelection(this.text.length)
                this.hint = hint
                inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
                minLines = 2
                maxLines = 8
            }
            val pad = (20 * activity.resources.displayMetrics.density).toInt()
            val dialog = AlertDialog.Builder(activity)
                .setTitle(title)
                .setView(FrameLayout(activity).apply {
                    setPadding(pad, 0, pad, 0)
                    addView(input)
                })
                .setPositiveButton(android.R.string.ok) { _, _ -> onDone(input.text.toString()) }
                .setNegativeButton(android.R.string.cancel, null)
                .create()
            // The keyboard comes up with it, to write right away
            dialog.window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE)
            dialog.show()
            input.requestFocus()
        }

        override fun editCard(editing: CardEditing, onDone: (CardEdits) -> Unit) = CardEditDialog(activity, anki, editing, onDone).show()
    }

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

    private companion object {
        const val TAG = "HiroiLookup"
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
