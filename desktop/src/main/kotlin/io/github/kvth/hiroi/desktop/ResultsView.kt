package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.Lookup
import io.github.kvth.hiroi.LookupHost
import io.github.kvth.hiroi.LookupSession
import io.github.kvth.hiroi.LookupText
import io.github.kvth.hiroi.PageMarkup
import io.github.kvth.hiroi.ResultsHtml
import io.github.kvth.hiroi.anki.CardCreator
import io.github.kvth.hiroi.anki.CardEditing
import io.github.kvth.hiroi.anki.CardEdits
import io.github.kvth.hiroi.anki.Screenshots
import io.github.kvth.hiroi.anki.YomitanRenderer
import io.github.kvth.hiroi.audio.AudioSource
import io.github.kvth.hiroi.translation.OnlineTranslation
import io.github.kvth.hiroi.translation.TranslationException
import javafx.application.Platform
import javafx.concurrent.Worker
import javafx.scene.input.Clipboard
import javafx.scene.web.WebView
import javafx.stage.Window
import netscape.javascript.JSObject

/**
 * The results of a [LookupSession] in [web], a JavaFX web view: the session's host and the
 * page's bridge to it, as the app's DictionaryLookup is on the phone. Used by the overlay and
 * the search page. [screenshots] fill a card's {screenshot}…; [toast] shows a short notice.
 */
class ResultsView(
    private val owner: () -> Window?,
    private val screenshots: () -> Screenshots = { Screenshots() },
    private val toast: (String) -> Unit,
) {
    private val dialogs = Dialogs(owner)
    private val anki = Desktop.anki()
    private val audio = Desktop.audio()

    private val session = LookupSession(
        Host(),
        Desktop.dictionaries,
        Desktop.dictionarySettings(),
        anki,
        audio,
        audio.wordAudio { null },
        Theme.resultColors(),
        Desktop.history,
        Desktop.comments,
    )

    /**
     * A second session for the word under the mouse in short ([lookUpBrief]), without a page,
     * so it doesn't take the place of the lookup the results show (their Back, their Anki buttons)
     */
    private val briefSession by lazy {
        LookupSession(
            object : LookupHost by Host() {
                override fun runScript(script: String) {}
            },
            Desktop.dictionaries,
            Desktop.dictionarySettings(),
            anki,
            audio,
            audio.wordAudio { null },
            Theme.resultColors(),
        )
    }
    private var briefUsed = false

    /** Kept, as the page holds the bridge only weakly */
    private val bridge = Bridge()

    /** Whether the results page has loaded; scripts for it wait in [pending] until it has */
    private var loaded = false
    private val pending = mutableListOf<String>()
    private var closed = false

    val web: WebView = WebView().apply {
        isContextMenuEnabled = true
        // Not white while the page loads, in the dark
        pageFill = javafx.scene.paint.Color.web(Theme.resultColors().background)
        engine.loadWorker.stateProperty().addListener { _, _, state ->
            if (state != Worker.State.SUCCEEDED || loaded) return@addListener
            (engine.executeScript("window") as JSObject).setMember("Hiroi", bridge)
            // Links out of the results (a dictionary's, Jisho's) open in the browser, not in place of the results
            engine.executeScript(
                """document.addEventListener('click', function (e) {
                    var a = e.target.closest ? e.target.closest('a[href]') : null;
                    if (a && /^https?:/i.test(a.getAttribute('href'))) { e.preventDefault(); e.stopPropagation(); Hiroi.open(a.href); }
                }, true);""",
            )
            loaded = true
            pending.forEach { engine.executeScript(it) }
            pending.clear()
        }
        // One page for all results, which each lookup's script fills
        engine.loadContent(session.html.shell())
    }

    fun lookUp(text: String, offset: Int, screen: Any? = null, onResult: (Lookup) -> Unit) =
        session.lookUp(text, offset, screen, PageMarkup(), onResult = onResult)

    /** The word at [offset] in [text], for showing it in short ([io.github.kvth.hiroi.ResultBrief]); not counted as looked up */
    fun lookUpBrief(text: String, offset: Int, onResult: (Lookup) -> Unit) {
        briefUsed = true
        briefSession.lookUp(text, offset, onResult = onResult)
    }

    fun cancelBrief() {
        if (briefUsed) briefSession.cancel()
    }

    fun lookUpCompleting(text: String, offset: Int, onResult: (Lookup) -> Unit) = session.lookUpCompleting(text, offset, onResult)

    fun lookUpLatin(query: String, kana: String?, onResult: (Lookup) -> Unit) = session.lookUpLatin(query, kana, true, onResult)

    /** [character]'s card, as the kanji page shows it */
    fun lookUpKanji(character: String, onResult: (Lookup) -> Unit) = session.lookUpKanji(character, onResult)

    /** Common words with [kanji], for the kanji page's list */
    fun wordsWith(kanji: String, limit: Int, onResult: (List<Pair<String, String>>) -> Unit) = session.wordsWith(kanji, limit, onResult)

    /** Only [expression] read [reading]: a tile's word searched */
    fun lookUpWord(expression: String, reading: String, onResult: (Lookup) -> Unit) = session.lookUpWord(expression, reading, onResult)

    /** How far the results are scrolled, in CSS pixels */
    val scrollY: Int get() = if (loaded) (web.engine.executeScript("window.scrollY") as? Number)?.toInt() ?: 0 else 0

    /** Scrolls the results to [y], as they were left, once the page has taken them */
    fun scrollTo(y: Int) = script("returnTo($y)")

    fun show(found: Lookup.Found) = session.show(found)

    /** [text] in words with their readings ([LookupSession.parse]), for the furigana and brackets over the screen */
    fun parse(text: String, onResult: (List<List<io.github.kvth.hiroi.anki.Furigana.Segment>>) -> Unit) = session.parse(text, onResult)

    fun cancel() = session.cancel()

    fun back(): Boolean = session.back()

    fun countLookedUp(found: Lookup.Found, screen: Any) = session.countLookedUp(found, screen)

    /** What a tile's tap does on the search page ([LookupSession.onTileSearch]) */
    var onTileSearch: ((expression: String, reading: String) -> Unit)?
        get() = session.onTileSearch
        set(value) { session.onTileSearch = value }

    fun close() {
        if (closed) return
        closed = true
        session.close()
        if (briefUsed) briefSession.close()
        web.engine.load(null)
    }

    private fun script(script: String) {
        if (loaded) web.engine.executeScript(script) else pending += script
    }

    /** What the page sends ([ResultsHtml]'s hiroi()), handed to the session on the JavaFX thread */
    inner class Bridge {
        fun post(message: String) {
            if (closed) return
            if (message.contains("\"swipe\"")) return
            runCatching { session.handle(message) }.onFailure { log("The results' message failed: $message", it) }
        }

        fun open(url: String) = openInBrowser(url)
    }

    private inner class Host : LookupHost {
        override fun onMain(action: () -> Unit) = Platform.runLater { if (!closed) action() }

        override fun onMain(action: () -> Unit, gone: () -> Unit) = Platform.runLater { if (closed) gone() else action() }

        override fun runScript(script: String) {
            if (Platform.isFxApplicationThread()) script(script) else Platform.runLater { script(script) }
        }

        override fun text(text: LookupText, vararg args: Any) = Texts.get(text, *args)

        override fun toast(text: String) = toast.invoke(text)

        override fun message(text: String) = dialogs.message(text)

        override fun notice(text: String) = toast.invoke(text)

        override fun log(message: String, error: Throwable?) = io.github.kvth.hiroi.desktop.log(message, error)

        override fun documentTitle() = ""

        override fun selection() = ""

        override fun pageUrl() = ""

        override fun playbackTime() = ""

        override fun hiroiVersion() = Desktop.version

        override fun screenshots() = this@ResultsView.screenshots()

        override fun translate(sentence: String) = translateOnline(sentence)

        override fun cardCreator(clipboard: String?) = cardCreator(anki) { clipboard }

        override fun clipboardText(): String? = Clipboard.getSystemClipboard().takeIf { it.hasString() }?.string

        /** Desktop Anki's browser, through AnkiConnect */
        override fun browseInLocalAnki(query: String, note: Long): Boolean =
            runCatching { anki.client().guiBrowse(query) }.isSuccess

        override fun deckWords(kanji: String): List<Pair<String, Int>> {
            val settings = Marks.settings()
            val deck = Marks.deckKanji(settings) ?: return emptyList()
            val colors = settings.markColors
            return deck.words(kanji).mapNotNull { word -> colors[word.rule]?.let { word.word to it } }
        }

        override fun kanjiRule(kanji: String): Pair<String, Int>? {
            val settings = Marks.settings()
            val rule = Marks.deckKanji(settings)?.rule(kanji) ?: return null
            return settings.rules.firstOrNull { it.id == rule && it.enabled }?.let { it.name to it.argb }
        }

        override fun wordRule(word: String): io.github.kvth.hiroi.WordRule? {
            val settings = Marks.settings()
            if (!settings.enabled) return null
            val (rule, note, memory, formOf) = Marks.rule(settings, word) ?: return null
            return io.github.kvth.hiroi.WordRule(rule.name, rule.argb, rule.query, note.takeIf { it != word && formOf == null }, memory.takeIf { settings.memoryLevels }, formOf)
        }

        override fun play(audio: ByteArray, volume: Int) = Audio.play(audio, volume)

        override fun speak(text: String, volume: Int, onFailure: () -> Unit) = Audio.speak(text, volume, onFailure)

        override fun playFallback(sound: String, volume: Int) = Audio.playFallback(sound, volume)

        override fun audioSourceLabel(source: AudioSource): String {
            val name = Texts.get(
                when (source.type) {
                    "jpod101" -> "audio_jpod101"
                    "language-pod-101" -> "audio_language_pod101"
                    "jisho" -> "audio_jisho"
                    "lingua-libre" -> "audio_lingua_libre"
                    "wiktionary" -> "audio_wiktionary"
                    "local" -> "audio_local"
                    "custom" -> "audio_custom"
                    "custom-json" -> "audio_custom_json"
                    "text-to-speech" -> "audio_tts"
                    else -> "audio_tts_reading"
                },
            )
            return if (source.url.isNotEmpty()) "$name: ${source.url}" else name
        }

        override fun choose(title: String, items: List<String>, onChosen: (Int) -> Unit) = dialogs.choose(title, items, onChosen)

        override fun editText(title: String, text: String, hint: String, onDone: (String) -> Unit) = dialogs.editText(title, text, hint, onDone)

        override fun editCard(editing: CardEditing, onDone: (CardEdits) -> Unit) = dialogs.editCard(editing, onDone)
    }

    companion object {
        /** The card creator with the user's settings, Yomitan's templates in a hidden web view ([AnkiTemplates]) */
        fun cardCreator(anki: io.github.kvth.hiroi.anki.AnkiSettings, clipboard: () -> String?): CardCreator {
            val audio = Desktop.audio()
            return CardCreator(
                anki.cardFormat, anki.client(),
                YomitanRenderer(Desktop.dictionaries, Desktop::dictionarySettings, anki, call = AnkiTemplates::call),
                anki.wordAudio, clipboard, Desktop.dictionaries::findMedia, audio.sources, audio.wordAudio { null },
                screenshotFormat = Images.screenshotFormat(anki.screenshotFormat), screenshotQuality = anki.screenshotQuality,
                styles = Desktop.noteTypeStyles.takeIf { anki.dedupStyles },
                updateNoteType = anki.updateNoteTypeCss,
            )
        }

        /** [sentence] by the online services among the translation settings' (Firefox's models and LFM2 are only on the phone) */
        fun translateOnline(sentence: String): String {
            val settings = Desktop.translation()
            val services = settings.services.filter { it.type in ONLINE }
            if (services.isEmpty()) throw TranslationException("No online translation service set (DeepL, LibreTranslate or a URL of your own): Firefox's models are only on the phone")
            val errors = mutableListOf<String>()
            for (service in services) {
                try {
                    return OnlineTranslation().translate(service, sentence, settings.target, formality = settings.formality)
                } catch (e: Exception) {
                    errors += "${service.type}: ${e.message ?: e.javaClass.simpleName}"
                }
            }
            throw TranslationException(errors.joinToString("\n"))
        }

        private val ONLINE = setOf("deepl", "libretranslate", "custom")

        fun openInBrowser(url: String) {
            runCatching { ProcessBuilder("xdg-open", url).redirectErrorStream(true).redirectOutput(ProcessBuilder.Redirect.DISCARD).start() }
                .onFailure { log("Can't open $url", it) }
        }
    }
}
