package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.KanjiPage
import io.github.kvth.hiroi.Lookup
import io.github.kvth.hiroi.japanese.KanjiLevels
import io.github.kvth.hiroi.japanese.Radicals
import io.github.kvth.hiroi.marks.DeckKanji
import io.github.kvth.hiroi.settings.KanjiPageSettings
import javafx.application.Platform
import javafx.concurrent.Worker
import javafx.scene.Node
import javafx.scene.control.SplitPane
import javafx.scene.control.Tab
import javafx.scene.control.TabPane
import javafx.scene.control.TextInputDialog
import javafx.scene.web.WebView
import javafx.stage.Window
import netscape.javascript.JSObject
import org.json.JSONObject
import java.util.concurrent.Executors

/**
 * The kanji page, as the phone's (its KanjiActivity) without handwriting: the JLPT levels' kanji
 * in a grid (or a list with common words), coloured by your words in Anki as the marks synced
 * them, and the search by radicals; a kanji's card beside them.
 */
class KanjiPane(private val owner: () -> Window?, toast: (String) -> Unit) {
    private val settings = KanjiPageSettings(Desktop.preferences("kanji"))
    private val page = KanjiPage(Theme.resultColors())
    private val results = ResultsView(owner, toast = toast)
    private val loader = Executors.newSingleThreadExecutor { Thread(it, "hiroi-kanji").apply { isDaemon = true } }
    private var deck: DeckKanji? = null
    private var rules = KanjiPage.Rules(emptyMap(), emptyMap())
    private val chosen = LinkedHashSet<String>()
    private var query = ""

    private val grid = PageView()
    private val radicals = PageView { updateRadicals() }

    val node: Node = SplitPane(
        TabPane(Tab("JLPT", grid.web), Tab("Radicals", radicals.web)).apply {
            tabClosingPolicy = TabPane.TabClosingPolicy.UNAVAILABLE
            if (settings.tab == KanjiPageSettings.RADICALS) selectionModel.select(1)
            selectionModel.selectedIndexProperty().addListener { _, _, i -> settings.tab = if (i == 1) KanjiPageSettings.RADICALS else KanjiPageSettings.JLPT }
        },
        results.web,
    ).apply { setDividerPositions(0.55) }

    private val onMarksSynced: () -> Unit = { load() }

    init {
        Marks.listeners += onMarksSynced
        load()
    }

    /** Runs [script] on the grid's page, as a tap on it would (PageSnapshotTest) */
    internal fun runInGrid(script: String) = grid.run(script)

    fun close() {
        Marks.listeners -= onMarksSynced
        results.close()
    }

    /** Reads the lists and your words in Anki off the JavaFX thread, then shows the grid and the radicals */
    private fun load() = loader.execute {
        val marks = Marks.settings()
        val deck = runCatching { Marks.deckKanji(marks) }.getOrNull()
        val enabled = marks.rules.filter { it.enabled }
        val rules = KanjiPage.Rules(enabled.associate { it.id to it.name }, marks.markColors.filterKeys { id -> enabled.any { it.id == id } }, marks.opacity)
        val gridHtml = page.grid(KanjiLevels.sections(deck?.kanji.orEmpty()), deck, rules, settings.list)
        val radicalsHtml = page.radicals(Radicals.all, settings.nicknames)
        Platform.runLater {
            this.deck = deck
            this.rules = rules
            grid.load(gridHtml)
            radicals.load(radicalsHtml)
        }
    }

    /** What a page sends with hiroi() ([KanjiPage]), on the JavaFX thread */
    private fun handle(view: PageView, message: JSONObject) {
        when (message.optString("type")) {
            "kanji" -> results.lookUpKanji(message.getString("kanji"), ::show)
            "word" -> results.lookUp(message.getString("word"), 0, onResult = ::show)
            "mode" -> {
                settings.list = message.optBoolean("list")
                load()
            }
            "common" -> {
                val kanji = message.getString("kanji")
                results.wordsWith(kanji, COMMON_WORDS) { words -> view.run(page.commonWords(kanji, words, deck)) }
            }
            "radical" -> {
                val glyph = message.getString("glyph")
                if (!chosen.remove(glyph)) chosen += glyph
                updateRadicals()
            }
            "radicalQuery" -> {
                query = message.optString("q")
                updateRadicals()
            }
            "clearRadicals" -> {
                chosen.clear()
                updateRadicals()
            }
            "nickname" -> editNickname(message.getString("glyph"))
        }
    }

    private fun show(outcome: Lookup) {
        if (outcome is Lookup.Found) results.show(outcome)
    }

    /** The radical search as chosen and typed: the radicals marked, dimmed and shown, the kanji found */
    private fun updateRadicals() {
        val search = Radicals.search(chosen)
        val named = query.takeIf { it.isNotBlank() }?.let { Radicals.named(it, settings.nicknames) }
        radicals.run(page.update(chosen, search.possible, named, search.kanji, deck, rules))
    }

    /** Your own names for [glyph], comma-separated, to find it by */
    private fun editNickname(glyph: String) {
        val nicknames = settings.nicknames
        val radical = Radicals.all.firstOrNull { it.glyph == glyph } ?: return
        val names = TextInputDialog(nicknames[glyph].orEmpty().joinToString(", ")).apply {
            owner()?.let(::initOwner)
            title = "Names for $glyph"
            headerText = radical.names.joinToString(", ").ifEmpty { null }
            contentText = "Your own, separated by commas"
        }.showAndWait().orElse(null) ?: return
        val list = names.split(',', '、').map { it.trim() }.filter { it.isNotEmpty() }
        settings.nicknames = nicknames + (glyph to list)
        radicals.run("setNames(" + JSONObject.quote(glyph) + "," + JSONObject.quote((radical.names + list).joinToString(", ")) + ");")
        updateRadicals()
    }

    /** A page of the kanji page's, with the bridge its hiroi() posts to; [onLoaded] once each page has loaded */
    private inner class PageView(private val onLoaded: () -> Unit = {}) {
        val web = WebView()
        private val bridge = Bridge()
        private var loaded = false

        init {
            web.pageFill = javafx.scene.paint.Color.web(Theme.resultColors().background)
            web.engine.loadWorker.stateProperty().addListener { _, _, state ->
                if (state != Worker.State.SUCCEEDED) return@addListener
                (web.engine.executeScript("window") as JSObject).setMember("Hiroi", bridge)
                loaded = true
                onLoaded()
            }
        }

        fun load(html: String) {
            loaded = false
            web.engine.loadContent(html)
        }

        fun run(script: String) {
            if (loaded) web.engine.executeScript(script)
        }

        inner class Bridge {
            fun post(text: String) {
                runCatching { handle(this@PageView, JSONObject(text)) }.onFailure { log("The kanji page's message failed: $text", it) }
            }
        }
    }

    private companion object {
        /** How many common words a row of the list shows */
        const val COMMON_WORDS = 8
    }
}
