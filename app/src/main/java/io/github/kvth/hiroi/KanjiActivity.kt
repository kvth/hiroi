package io.github.kvth.hiroi

import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.webkit.JavascriptInterface
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import io.github.kvth.hiroi.handwriting.HandwritingPad
import io.github.kvth.hiroi.japanese.KanjiLevels
import io.github.kvth.hiroi.japanese.Radicals
import io.github.kvth.hiroi.marks.DeckKanji
import io.github.kvth.hiroi.marks.KnownWords
import io.github.kvth.hiroi.marks.MarkSettings
import io.github.kvth.hiroi.settings.ActiveProfile
import io.github.kvth.hiroi.settings.KanjiPageSettings
import io.github.kvth.hiroi.settings.activeProfile
import org.json.JSONObject
import java.util.concurrent.Executors

/**
 * The kanji, three ways, each a tab: by JLPT level and beyond ([KanjiLevels]), as a grid or a
 * list with words; by their radicals ([Radicals]), as Akebi finds them; and written by hand
 * ([HandwritingPad]). Each kanji is coloured as the marks colour your words in Anki
 * ([DeckKanji]); a tap opens its card, as the overlay shows it, with your words with it ("In
 * your deck"), each looked up with a tap.
 */
class KanjiActivity : Activity() {

    private lateinit var lookup: DictionaryLookup
    private lateinit var settings: KanjiPageSettings
    private lateinit var page: KanjiPage
    private lateinit var grid: WebView
    private lateinit var radicals: WebView
    private lateinit var writing: LinearLayout
    private lateinit var message: TextView
    private lateinit var content: FrameLayout
    private lateinit var detail: FrameLayout
    private val tabs = LinkedHashMap<String, TextView>()
    private var handwriting: HandwritingPad? = null

    /** The profile in use when the page was opened, for as long as it's open */
    private lateinit var profile: ActiveProfile.Use

    private val loader = Executors.newSingleThreadExecutor()
    private var deck: DeckKanji? = null
    private var rules = KanjiPage.Rules(emptyMap(), emptyMap())

    /** The radicals chosen, and what was typed to find radicals by name */
    private val chosen = LinkedHashSet<String>()
    private var query = ""

    private val dp by lazy { resources.displayMetrics.density }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        profile = ActiveProfile.use(activeProfile())
        settings = KanjiPageSettings(this)
        lookup = DictionaryLookup(this, { "" }, { null })
        page = KanjiPage(
            ResultsHtml.Colors(
                css(themeColor(android.R.attr.textColorPrimary)), css(themeColor(android.R.attr.textColorSecondary)),
                css(themeColor(android.R.attr.colorAccent)), css(themeColor(android.R.attr.colorBackground)),
            ),
        )
        grid = pageView()
        radicals = pageView()
        message = TextView(this).apply {
            textSize = 16f
            setPadding(0, (8 * dp).toInt(), 0, 0)
            setText(R.string.kanji_writing_intro)
        }
        val pad = (16 * dp).toInt()
        writing = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, pad / 2, pad, 0)
        }
        content = FrameLayout(this).apply {
            addView(grid, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
            addView(radicals, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
            addView(writing, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        }
        // A kanji's card (or a word's results) over the grid or the radicals
        detail = FrameLayout(this).apply {
            setBackgroundColor(themeColor(android.R.attr.colorBackground))
            setPadding(pad / 2, 0, pad / 2, 0)
            visibility = View.GONE
        }
        val bar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(pad / 2, pad / 2, pad / 2, pad / 4)
            for ((tab, label) in listOf(
                KanjiPageSettings.JLPT to R.string.kanji_tab_jlpt,
                KanjiPageSettings.RADICALS to R.string.kanji_tab_radicals,
                KanjiPageSettings.WRITE to R.string.kanji_tab_write,
            )) {
                val view = TextView(this@KanjiActivity).apply {
                    setText(label)
                    textSize = 15f
                    gravity = Gravity.CENTER
                    setPadding(pad, pad / 3, pad, pad / 3)
                    setOnClickListener { showTab(tab) }
                }
                tabs[tab] = view
                addView(view, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            }
        }
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(bar, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(FrameLayout(this@KanjiActivity).apply {
                addView(content, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
                addView(detail, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
            }, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        }
        // The insets become the frame's padding, so the content keeps its own.
        setContentView(FrameLayout(this).apply {
            fitsSystemWindows = true
            addView(root, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        })
        showTab(intent.getStringExtra(EXTRA_TAB)?.takeIf { it in KanjiPageSettings.TABS } ?: settings.tab)
        load()
        // Your words as the overlay syncs them: when the last sync is older than the setting
        KnownWords.syncIfDue(this)
    }

    /**
     * Reads the lists and your words in Anki (the marks' last sync) off the main thread, then
     * shows the grid and the radicals; again when the words change.
     */
    private fun load() {
        loader.execute {
            val marks = MarkSettings(this)
            val deck = KnownWords.deckKanji(this, marks)
            val enabled = marks.rules.filter { it.enabled }
            val rules = KanjiPage.Rules(enabled.associate { it.id to it.name }, marks.markColors.filterKeys { id -> enabled.any { it.id == id } }, marks.opacity)
            val sections = KanjiLevels.sections(deck?.kanji.orEmpty())
            val gridHtml = page.grid(sections, deck, rules, settings.list)
            val radicalsHtml = page.radicals(Radicals.all, settings.nicknames)
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                this.deck = deck
                this.rules = rules
                grid.loadDataWithBaseURL(null, gridHtml, "text/html", "utf-8", null)
                radicals.loadDataWithBaseURL(null, radicalsHtml, "text/html", "utf-8", null)
            }
        }
    }

    private val onKnownWordsChanged: () -> Unit = { runOnUiThread { if (!isDestroyed) load() } }

    @SuppressLint("SetJavaScriptEnabled")
    private fun pageView() = WebView(this).apply {
        setBackgroundColor(Color.TRANSPARENT)
        // Only Hiroi's own HTML: nothing from the network or files
        settings.javaScriptEnabled = true
        settings.blockNetworkLoads = true
        settings.allowFileAccess = false
        settings.allowContentAccess = false
        addJavascriptInterface(Bridge(this), "Hiroi")
        webViewClient = object : WebViewClient() {
            override fun onPageFinished(view: WebView, url: String?) {
                if (view === radicals) updateRadicals()
            }
        }
    }

    /** What a page sends with hiroi() ([KanjiPage]), handled on the main thread */
    private inner class Bridge(private val view: WebView) {
        @JavascriptInterface
        fun post(text: String) {
            runOnUiThread { if (!isDestroyed) handle(view, JSONObject(text)) }
        }
    }

    private fun handle(view: WebView, message: JSONObject) {
        when (message.optString("type")) {
            "kanji" -> showKanji(message.getString("kanji"))
            "word" -> showWord(message.getString("word"))
            "mode" -> {
                settings.list = message.optBoolean("list")
                load()
            }
            "common" -> {
                val kanji = message.getString("kanji")
                lookup.wordsWith(kanji, COMMON_WORDS) { words -> if (!isDestroyed) view.evaluateJavascript(page.commonWords(kanji, words, deck), null) }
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

    /** The radical search as chosen and typed: the radicals marked, dimmed and shown, the kanji found */
    private fun updateRadicals() {
        val search = Radicals.search(chosen)
        val named = query.takeIf { it.isNotBlank() }?.let { Radicals.named(it, settings.nicknames) }
        radicals.evaluateJavascript(page.update(chosen, search.possible, named, search.kanji, deck, rules), null)
    }

    /** Your own names for [glyph], comma-separated, to find it by */
    private fun editNickname(glyph: String) {
        val nicknames = settings.nicknames
        val radical = Radicals.all.firstOrNull { it.glyph == glyph } ?: return
        val field = EditText(this).apply {
            setText(nicknames[glyph].orEmpty().joinToString(", "))
            hint = getString(R.string.kanji_nickname_hint)
            setSingleLine()
        }
        AlertDialog.Builder(this)
            .setTitle(getString(R.string.kanji_nickname_title, glyph))
            .setMessage(radical.names.joinToString(", ").ifEmpty { null })
            .setView(FrameLayout(this).apply {
                val pad = (20 * dp).toInt()
                setPadding(pad, 0, pad, 0)
                addView(field)
            })
            .setPositiveButton(R.string.save) { _, _ ->
                val names = field.text.split(',', '、').map { it.trim() }.filter { it.isNotEmpty() }
                settings.nicknames = nicknames + (glyph to names)
                val all = (radical.names + names).joinToString(", ")
                radicals.evaluateJavascript("setNames(" + JSONObject.quote(glyph) + "," + JSONObject.quote(all) + ");", null)
                updateRadicals()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    private fun showTab(tab: String) {
        settings.tab = tab
        closeDetail()
        grid.visibility = if (tab == KanjiPageSettings.JLPT) View.VISIBLE else View.GONE
        radicals.visibility = if (tab == KanjiPageSettings.RADICALS) View.VISIBLE else View.GONE
        writing.visibility = if (tab == KanjiPageSettings.WRITE) View.VISIBLE else View.GONE
        val accent = themeColor(android.R.attr.colorAccent)
        for ((name, view) in tabs) {
            val on = name == tab
            view.setTextColor(if (on) accent else themeColor(android.R.attr.textColorSecondary))
            view.paint.isFakeBoldText = on
            view.setBackgroundColor(if (on) (accent and 0xFFFFFF) or 0x1F000000 else Color.TRANSPARENT)
            view.invalidate()
        }
        if (tab == KanjiPageSettings.WRITE) startWriting()
    }

    /** The pad, made when the tab is first shown (its model may need downloading), with the card under it */
    private fun startWriting() {
        if (handwriting == null) {
            val pad = HandwritingPad(this, onCandidate = ::showKanji)
            handwriting = pad
            writing.addView(pad.view, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            writing.addView(message, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            pad.start()
        }
    }

    private val writingTab get() = settings.tab == KanjiPageSettings.WRITE

    /** [kanji]'s card: under the pad on the Write tab, else over the grid or the radicals */
    private fun showKanji(kanji: String) {
        if (writingTab) {
            message.setText(R.string.looking_up)
            message.visibility = View.VISIBLE
        }
        lookup.lookUpKanji(kanji) { outcome -> show(outcome) }
    }

    /** [word] looked up, as a search does, over the grid */
    private fun showWord(word: String) {
        lookup.lookUp(word, 0) { outcome -> show(outcome) }
    }

    private fun show(outcome: Lookup) {
        when (outcome) {
            is Lookup.Message -> if (writingTab) message.text = outcome.text
            is Lookup.Found -> {
                placeResults()
                lookup.web.visibility = View.VISIBLE
                lookup.show(outcome)
            }
        }
    }

    /** The results' page under the pad on the Write tab, else over the tab's content */
    private fun placeResults() {
        val web = lookup.web
        val parent = if (writingTab) writing else detail
        if (web.parent !== parent) {
            (web.parent as? ViewGroup)?.removeView(web)
            if (writingTab) writing.addView(web, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
            else detail.addView(web, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        }
        if (writingTab) message.visibility = View.GONE else detail.visibility = View.VISIBLE
    }

    private fun closeDetail() {
        detail.visibility = View.GONE
        if (::lookup.isInitialized && lookup.web.parent === writing && !writingTab) lookup.web.visibility = View.GONE
    }

    /** Back from a kanji or word opened from a card to the card, then from the card to the tab, else as usual */
    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        if (lookup.back()) return
        if (detail.visibility == View.VISIBLE) {
            closeDetail()
            return
        }
        @Suppress("DEPRECATION") super.onBackPressed()
    }

    override fun onStart() {
        super.onStart()
        KnownWords.listeners += onKnownWordsChanged
    }

    override fun onResume() {
        super.onResume()
        profile.resume()
    }

    override fun onStop() {
        KnownWords.listeners -= onKnownWordsChanged
        // Hidden: settings read meanwhile aren't this screen's
        profile.release()
        super.onStop()
    }

    override fun onDestroy() {
        loader.shutdownNow()
        lookup.close()
        grid.destroy()
        radicals.destroy()
        handwriting?.close()
        profile.release()
        super.onDestroy()
    }

    private fun css(color: Int) = String.format("#%06X", color and 0xFFFFFF)

    private fun themeColor(attr: Int): Int {
        val attrs = obtainStyledAttributes(intArrayOf(attr))
        try {
            return attrs.getColor(0, Color.WHITE)
        } finally {
            attrs.recycle()
        }
    }

    companion object {
        /** The tab to open on ([KanjiPageSettings.TABS]); else the one it was left on */
        const val EXTRA_TAB = "tab"

        /** How many common words a row of the list shows */
        const val COMMON_WORDS = 8

        fun intent(context: Context, tab: String? = null): Intent = Intent(context, KanjiActivity::class.java).apply { tab?.let { putExtra(EXTRA_TAB, it) } }
    }
}
