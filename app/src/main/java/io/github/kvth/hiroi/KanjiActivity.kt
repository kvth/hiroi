package io.github.kvth.hiroi

import android.annotation.SuppressLint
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
import io.github.kvth.hiroi.marks.KnownWords
import io.github.kvth.hiroi.practice.PracticePage
import io.github.kvth.hiroi.settings.ActiveProfile
import io.github.kvth.hiroi.settings.KanjiPageSettings
import io.github.kvth.hiroi.settings.activeProfile
import io.github.kvth.hiroi.settings.preferences
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.Executors

/**
 * The kanji, three ways, each a tab: by JLPT or Kanken level and beyond, as a grid or a list with words;
 * by their radicals, as Akebi finds them; and written by hand ([HandwritingPad]); and a fourth tab
 * to practise writing kanji and kana ([PracticePage]). Each kanji is
 * coloured as the marks colour your words in Anki; a tap opens its card, as the overlay shows
 * it, with your words with it ("In your deck"), each looked up with a tap. The pages are the Rust
 * core's ([page]: rust/crates/hiroi-android/src/marks.rs's kanji_page).
 */
class KanjiActivity : SubpageActivity() {

    private lateinit var lookup: DictionaryLookup
    private lateinit var settings: KanjiPageSettings
    /** The theme's colours for the pages: text, secondary, accent, background */
    private lateinit var colors: JSONArray
    private lateinit var grid: WebView
    private lateinit var radicals: WebView
    private lateinit var writing: LinearLayout
    private lateinit var message: TextView
    private lateinit var content: FrameLayout
    private lateinit var detail: FrameLayout
    private val tabs = LinkedHashMap<String, TextView>()
    private var handwriting: HandwritingPad? = null
    private val practiceFrame by lazy { FrameLayout(this) }
    private var practice: PracticePage? = null

    /** The profile in use when the page was opened, for as long as it's open */
    private lateinit var profile: ActiveProfile.Use

    private val loader = Executors.newSingleThreadExecutor()

    /** The radicals chosen, and what was typed to find radicals by name */
    private val chosen = LinkedHashSet<String>()
    private var query = ""

    private val dp by lazy { resources.displayMetrics.density }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        profile = ActiveProfile.use(activeProfile())
        settings = KanjiPageSettings(this)
        // Briefs: a word's reading and meanings for a practice cue
        lookup = DictionaryLookup(this, { "" }, { null }, briefs = true)
        // A card's ✎ Practise here: the Practice tab
        lookup.onPractise = { kanji ->
            showTab(KanjiPageSettings.PRACTICE)
            practicePage().practise(kanji)
        }
        colors = JSONArray(
            listOf(android.R.attr.textColorPrimary, android.R.attr.textColorSecondary, android.R.attr.colorAccent, android.R.attr.colorBackground)
                .map { css(themeColor(it)) },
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
            addView(practiceFrame, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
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
                KanjiPageSettings.JLPT to R.string.kanji_tab_levels,
                KanjiPageSettings.RADICALS to R.string.kanji_tab_radicals,
                KanjiPageSettings.WRITE to R.string.kanji_tab_write,
                KanjiPageSettings.PRACTICE to R.string.kanji_tab_practice,
            )) {
                val view = TextView(this@KanjiActivity).apply {
                    setText(label)
                    textSize = 15f
                    gravity = Gravity.CENTER
                    setPadding(pad / 4, pad / 3, pad / 4, pad / 3)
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
        intent.getStringExtra(EXTRA_PRACTISE)?.let { practicePage().practise(it) }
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
            val pages = JSONObject(page("pages"))
            val gridHtml = pages.getString("grid")
            val radicalsHtml = pages.getString("radicals")
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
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

    /** What a page sends with hiroi() (core's KanjiPage scripts), handled on the main thread */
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
            "levels" -> {
                settings.kanken = message.optBoolean("kanken")
                load()
            }
            "mode" -> {
                settings.list = message.optBoolean("list")
                load()
            }
            "common" -> {
                val kanji = message.getString("kanji")
                lookup.wordsWith(kanji, COMMON_WORDS) { words ->
                    if (isDestroyed) return@wordsWith
                    val list = JSONArray(words.map { (word, reading) -> JSONArray().put(word).put(reading) })
                    view.evaluateJavascript(JSONArray("[" + page("commonWords", JSONObject().put("kanji", kanji).put("words", list)) + "]").getString(0), null)
                }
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
        val script = page("update", JSONObject().put("chosen", JSONArray(chosen.toList())).put("query", query))
        radicals.evaluateJavascript(JSONArray("[$script]").getString(0), null)
    }

    /**
     * The Rust core's kanji page ([kind]: pages, commonWords, update, radicalNames) with [args],
     * in the profile in use's colours of your words in Anki; its JSON
     */
    private fun page(kind: String, args: Any = JSONObject()): String {
        val a = if (args is JSONObject) args.put("colors", colors) else args
        val profile = activeProfile()
        return HiroiNative.kanjiPage(
            kind, profile, KnownWords.marks(this, profile), KnownWords.anki(this, profile), StoreBridge(preferences("kanji")),
            JSONArray().put(a).toString().removeSurrounding("[", "]"),
        )
    }

    /** Your own names for [glyph], comma-separated, to find it by */
    private fun editNickname(glyph: String) {
        val nicknames = settings.nicknames
        val radicalNames = JSONArray("[" + page("radicalNames", glyph) + "]").optJSONArray(0)?.let { a -> List(a.length()) { a.getString(it) } } ?: return
        val field = EditText(this).apply {
            setText(nicknames[glyph].orEmpty().joinToString(", "))
            hint = getString(R.string.kanji_nickname_hint)
            setSingleLine()
        }
        AlertDialog.Builder(this)
            .setTitle(getString(R.string.kanji_nickname_title, glyph))
            .setMessage(radicalNames.joinToString(", ").ifEmpty { null })
            .setView(FrameLayout(this).apply {
                val pad = (20 * dp).toInt()
                setPadding(pad, 0, pad, 0)
                addView(field)
            })
            .setPositiveButton(R.string.save) { _, _ ->
                val names = field.text.split(',', '、').map { it.trim() }.filter { it.isNotEmpty() }
                settings.nicknames = nicknames + (glyph to names)
                val all = (radicalNames + names).joinToString(", ")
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
        practiceFrame.visibility = if (tab == KanjiPageSettings.PRACTICE) View.VISIBLE else View.GONE
        val accent = themeColor(android.R.attr.colorAccent)
        for ((name, view) in tabs) {
            val on = name == tab
            view.setTextColor(if (on) accent else themeColor(android.R.attr.textColorSecondary))
            view.paint.isFakeBoldText = on
            view.setBackgroundColor(if (on) (accent and 0xFFFFFF) or 0x1F000000 else Color.TRANSPARENT)
            view.invalidate()
        }
        if (tab == KanjiPageSettings.WRITE) startWriting()
        if (tab == KanjiPageSettings.PRACTICE) practicePage().show()
    }

    /** Opened again, as a card's ✎ Practise does with the page already open: its tab and kanji */
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        intent.getStringExtra(EXTRA_TAB)?.takeIf { it in KanjiPageSettings.TABS }?.let { showTab(it) }
        intent.getStringExtra(EXTRA_PRACTISE)?.let { practicePage().practise(it) }
    }

    /** The Practice tab's page, made when it's first wanted */
    private fun practicePage(): PracticePage = practice ?: PracticePage(this, settings, lookup) { kind, args -> page(kind, args) }.also {
        practice = it
        practiceFrame.addView(it.view, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
    }

    /** The pad, made when the tab is first shown (its model may need downloading), with the card under it */
    private fun startWriting() {
        if (handwriting == null) {
            val pad = HandwritingPad(this, settings, onCandidate = ::showKanji)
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

    private fun show(outcome: LookupOutcome) {
        when (outcome) {
            is LookupOutcome.Message -> if (writingTab) message.text = outcome.text
            is LookupOutcome.Found -> {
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
        if (settings.tab == KanjiPageSettings.PRACTICE && practice?.back() == true) return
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
        practice?.close()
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

        /** The kanji to practise writing on opening, on the Practice tab */
        const val EXTRA_PRACTISE = "practise"

        fun intent(context: Context, tab: String? = null): Intent = Intent(context, KanjiActivity::class.java).apply { tab?.let { putExtra(EXTRA_TAB, it) } }

        /** The Practice tab, writing [kanji]: in the kanji page already open, if one is */
        fun practiseIntent(context: Context, kanji: String): Intent = intent(context, KanjiPageSettings.PRACTICE).putExtra(EXTRA_PRACTISE, kanji)
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
    }
}
