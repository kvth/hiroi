package io.github.kvth.hiroi

import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.content.ClipboardManager
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Rect
import android.graphics.Typeface
import android.util.Log
import android.webkit.JavascriptInterface
import android.webkit.WebView
import android.webkit.WebViewClient
import android.text.InputType
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.style.StyleSpan
import android.view.Gravity
import android.view.WindowManager
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.Toast
import io.github.kvth.hiroi.marks.MarkSettings
import io.github.kvth.hiroi.marks.KnownWords
import io.github.kvth.hiroi.anki.AnkiDroidApi
import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.anki.CardCreator
import io.github.kvth.hiroi.anki.CardSentence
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
    fun lookUp(text: String, offset: Int, screen: Any? = null, rubies: List<Ruby> = emptyList(), onResult: (Lookup) -> Unit) =
        session.lookUp(text, offset, screen, rubies, onResult)

    fun parse(text: String, onResult: (List<List<Furigana.Segment>>) -> Unit) = session.parse(text, onResult)

    fun lookUpWildcard(wildcard: Wildcard, onResult: (Lookup) -> Unit) = session.lookUpWildcard(wildcard, onResult)

    fun lookUpCompleting(text: String, offset: Int, onResult: (Lookup) -> Unit) = session.lookUpCompleting(text, offset, onResult)

    fun lookUpWord(expression: String, reading: String, onResult: (Lookup) -> Unit) = session.lookUpWord(expression, reading, onResult)

    fun lookUpLatin(query: String, kana: String?, correctRomaji: Boolean, onResult: (Lookup) -> Unit) =
        session.lookUpLatin(query, kana, correctRomaji, onResult)

    fun lookUpKanji(character: String, onResult: (Lookup) -> Unit) = session.lookUpKanji(character, onResult)

    fun wordsWith(kanji: String, limit: Int, onResult: (List<Pair<String, String>>) -> Unit) = session.wordsWith(kanji, limit, onResult)

    fun cancel() = session.cancel()

    fun back(): Boolean = session.back()

    fun show(found: Lookup.Found) = session.show(found)

    fun close() {
        session.close()
        player.release()
        web.destroy()
    }

    /** What the page sends ([ResultsHtml]'s hiroi()), handed to the session on the main thread */
    private inner class Bridge {
        @JavascriptInterface
        fun post(message: String) {
            activity.runOnUiThread { if (!activity.isDestroyed) session.handle(message) }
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

        /**
         * AnkiDroid's own link: Hiroi is in the foreground, so it may open it (AnkiConnect Android
         * in the background may not). With AnkiDroid's permission, [note]'s deck is made the
         * current one first, for the browser to show it ([AnkiDroidApi.selectDeckOfNote]).
         */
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

        override fun browseInLocalAnki(query: String, note: Long): Boolean {
            val intent = AnkiDroidApi.browseIntent(query).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            if (intent.resolveActivity(activity.packageManager) == null) return false
            if (AnkiDroidApi.hasPermission(activity)) {
                runCatching { AnkiDroidApi(activity).selectDeckOfNote(note) }.onFailure { Log.w(TAG, "Selecting the note's deck failed", it) }
            }
            activity.startActivity(intent)
            return true
        }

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

        override fun editSentence(text: String, sentence: Pair<Int, Int>, word: Pair<Int, Int>, onDone: (CardSentence) -> Unit) {
            val wordText = text.substring(word.first, word.second)
            // Marks the word, and follows it as the text around it is changed; gone if it's deleted
            val bold = StyleSpan(Typeface.BOLD)
            val input = EditText(activity).apply {
                inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE
                minLines = 2
                maxLines = 10
            }
            var whole = false
            fun show() {
                val (from, to) = if (whole) 0 to text.length else sentence
                input.setText(SpannableStringBuilder(text.substring(from, to)).apply {
                    setSpan(bold, word.first - from, word.second - from, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                })
            }
            show()
            // A dialog has only three buttons, so the word alone as the sentence is one under the text
            val wordOnly = Button(activity, null, android.R.attr.borderlessButtonStyle).apply {
                setText(R.string.card_sentence_word_only)
                isAllCaps = false
            }
            val pad = (20 * activity.resources.displayMetrics.density).toInt()
            val builder = AlertDialog.Builder(activity)
                .setTitle(activity.getString(R.string.card_sentence_title, wordText))
                .setMessage(R.string.card_sentence_message)
                .setView(LinearLayout(activity).apply {
                    orientation = LinearLayout.VERTICAL
                    setPadding(pad, 0, pad, 0)
                    addView(input)
                    addView(wordOnly, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { gravity = Gravity.END })
                })
                .setPositiveButton(R.string.card_sentence_add, null)
                .setNegativeButton(android.R.string.cancel, null)
            // The whole text the sentence was cut out of, and back, unless it's all of it
            val cut = sentence.first > 0 || sentence.second < text.length
            if (cut) builder.setNeutralButton(R.string.card_sentence_whole_text, null)
            val dialog = builder.create()
            dialog.window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_HIDDEN)
            dialog.setOnShowListener {
                // Neither button closes the dialog by itself: the one switches the text, the other first checks the word is still there
                dialog.getButton(AlertDialog.BUTTON_NEUTRAL)?.setOnClickListener { button ->
                    whole = !whole
                    (button as Button).setText(if (whole) R.string.card_sentence_around_word else R.string.card_sentence_whole_text)
                    show()
                }
                wordOnly.setOnClickListener {
                    dialog.dismiss()
                    onDone(CardSentence(wordText, 0))
                }
                dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener {
                    val edited = input.text
                    val start = edited.getSpanStart(bold)
                    val end = edited.getSpanEnd(bold)
                    if (start < 0 || edited.substring(start, end) != wordText) {
                        Toast.makeText(activity, activity.getString(R.string.card_sentence_needs_word, wordText), Toast.LENGTH_SHORT).show()
                        return@setOnClickListener
                    }
                    val leading = edited.length - edited.trimStart().length
                    dialog.dismiss()
                    onDone(CardSentence(edited.toString().trim(), start - leading))
                }
            }
            dialog.show()
        }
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
            LookupText.ANKI_OPEN -> R.string.anki_open
            LookupText.ANKI_OVERWRITING -> R.string.anki_overwriting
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
