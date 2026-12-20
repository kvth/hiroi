package io.github.kvth.hiroi

import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.InputType
import android.text.TextUtils
import android.text.TextWatcher
import android.view.GestureDetector
import android.view.Gravity
import android.view.KeyEvent
import android.util.TypedValue
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import io.github.kvth.hiroi.dictionary.DictionaryDb
import io.github.kvth.hiroi.dictionary.DictionarySettings
import io.github.kvth.hiroi.dictionary.LookupResult
import io.github.kvth.hiroi.dictionary.Meanings
import io.github.kvth.hiroi.dictionary.ResultTabs
import io.github.kvth.hiroi.dictionary.Wildcard
import io.github.kvth.hiroi.dictionary.get
import io.github.kvth.hiroi.japanese.Japanese
import io.github.kvth.hiroi.japanese.Romaji
import io.github.kvth.hiroi.japanese.TextVariants
import io.github.kvth.hiroi.marks.KnownWords
import io.github.kvth.hiroi.marks.MarkSettings
import io.github.kvth.hiroi.marks.MarkStyle
import io.github.kvth.hiroi.marks.MarkedTextView
import io.github.kvth.hiroi.settings.ActiveProfile
import io.github.kvth.hiroi.settings.SearchHistory
import io.github.kvth.hiroi.settings.activeProfile
import io.github.kvth.hiroi.settings.profilePreferences
import io.github.kvth.hiroi.translation.TranslationStrip
import java.util.concurrent.Executors

/**
 * Searches the dictionaries, like Yomitan's search page: results for the text typed, from its
 * first Japanese character, as it is typed. The text is shown below the search box too, with
 * furigana over its words as Yomitan's scanning parser finds them, where tapping a character
 * looks up the word starting there. Selected text from other apps can be sent here ("Hiroi search" in the selection menu). While
 * nothing is typed, it lists the searches made before. As in Akebi: a word typed comes with the
 * words it's the start of; wildcards (* and ?) find words with text anywhere in them; a link
 * (hiroi://word) opens one word; and new text on the clipboard is searched when the page comes
 * to the front, with Undo. 📚 searches only the dictionaries chosen, while the page is open. A
 * tile's word is searched when it's tapped, and Back goes back through the searches made
 * ([SearchSteps]) before it leaves the page.
 */
class SearchActivity : Activity() {

    private lateinit var lookup: DictionaryLookup
    private lateinit var input: EditText
    private lateinit var queryView: MarkedTextView
    private lateinit var queryScroll: ScrollView
    private lateinit var message: TextView
    private lateinit var hint: ScrollView
    private lateinit var historyList: LinearLayout
    private lateinit var translation: TranslationStrip
    private lateinit var containing: Button
    private lateinit var pasted: LinearLayout
    private lateinit var scopeToggle: Button
    private lateinit var scopeRow: LinearLayout
    private lateinit var scopeLabel: TextView

    private val main = Handler(Looper.getMainLooper())
    private val marker = Executors.newSingleThreadExecutor()
    private val dp by lazy { resources.displayMetrics.density }
    private val searchSoon = Runnable { search() }

    private val prefs by lazy { profilePreferences(LookupActivity.PREFS) }
    private val history by lazy { SearchHistory(this) }

    /**
     * A search that found something, kept in the history once its results have shown a while
     * ([rememberSoon]), or when another search follows that isn't it typed on or back, or the page is left.
     */
    private var pending: SearchHistory.Entry? = null
    private val rememberSoon = Runnable { pending?.let { remember(it) } }

    /** Whether the search under way was asked for outright (the keyboard's search key, a tap, another app), so it's kept right away */
    private var rememberNow = false

    /** The query this visit put in the history last, which typing on from replaces */
    private var remembered: String? = null

    /** Typed romaji is searched as kana (taberu → たべる, TEREBI → テレビ), like Yomitan's search box. */
    private var romaji: Boolean
        get() = prefs.getBoolean("search_romaji", true)
        set(value) = prefs.edit().putBoolean("search_romaji", value).apply()

    /**
     * The term dictionaries searched, by title ([DictionaryLookup.scope]); null for all those
     * turned on. Only while the page is open: leaving it searches all of them again.
     */
    private var scope: Set<String>?
        get() = lookup.scope
        set(value) {
            lookup.scope = value
            showScope()
        }

    /** The app the text came from, for a card's {document-title}; empty when typed here. */
    private var source = ""

    /** The profile in use when the search was opened (the overlay's, the settings pages'), for as long as it's open */
    private lateinit var profile: ActiveProfile.Use

    /** New text on the clipboard is searched when the page comes to the front ([pasteClipboard]) */
    private var autoPaste: Boolean
        get() = prefs.getBoolean("search_auto_paste", true)
        set(value) = prefs.edit().putBoolean("search_auto_paste", value).apply()

    /**
     * Whether the box has text handed over (by another app, a link, the clipboard) rather than
     * typed: its question marks are no wildcards then (本当？). Typing in it makes it typed.
     */
    private var handed = false

    /** While Hiroi puts text in the box itself, which isn't typing */
    private var settingText = false

    /** The word a link asked for (hiroi://word), with its reading, while the box has it */
    private var linked: Pair<String, String>? = null

    /** The text the page came with (another app's, a link's), which the clipboard doesn't replace on that visit */
    private var cameWithText = false

    /** When the page came to the front last: text copied since was copied here, so it's not searched */
    private var resumedAt = 0L

    /** The searches made on this visit, which Back goes back through */
    private val steps = SearchSteps()

    /** While a search gone back to is shown again ([goTo]), which is no new step */
    private var stepping = false

    /** Where the results of the search gone back to were scrolled, to scroll them there once they show */
    private var returnScroll: Int? = null

    /** What the box had before the clipboard's text, for Undo */
    private var beforePaste: String? = null
    private val hidePasted = Runnable { pasted.visibility = View.GONE }

    @SuppressLint("ClickableViewAccessibility")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        profile = ActiveProfile.use(activeProfile())
        lookup = DictionaryLookup(this, { source }, { null })
        lookup.onTileSearch = { word, reading -> searchWord(word, reading) }
        val pad = (16 * dp).toInt()

        input = EditText(this).apply {
            setHint(R.string.search_hint)
            textSize = 20f
            isSingleLine = true
            inputType = InputType.TYPE_CLASS_TEXT
            imeOptions = EditorInfo.IME_ACTION_SEARCH
            setOnEditorActionListener { _, action, event ->
                val enter = event?.keyCode == KeyEvent.KEYCODE_ENTER && event.action == KeyEvent.ACTION_DOWN
                if (action == EditorInfo.IME_ACTION_SEARCH || enter) {
                    main.removeCallbacks(searchSoon)
                    rememberNow = true
                    search()
                    hideKeyboard()
                    true
                } else {
                    false
                }
            }
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
                override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
                override fun afterTextChanged(s: Editable?) {
                    if (!settingText) handed = false
                    // Search as you type, once typing pauses (and the IME has committed its conversion).
                    rememberNow = false
                    main.removeCallbacks(searchSoon)
                    main.postDelayed(searchSoon, SEARCH_DELAY_MS)
                }
            })
        }
        val clear = Button(this, null, android.R.attr.borderlessButtonStyle).apply {
            text = "✕"
            minWidth = 0
            minimumWidth = 0
            contentDescription = getString(R.string.search_clear)
            setOnClickListener {
                input.setText("")
                input.requestFocus()
                getSystemService(InputMethodManager::class.java).showSoftInput(input, 0)
            }
        }
        val romajiToggle = Button(this, null, android.R.attr.borderlessButtonStyle).apply {
            text = "a→あ"
            isAllCaps = false
            minWidth = 0
            minimumWidth = 0
            fun showState() {
                alpha = if (romaji) 1f else 0.4f
                contentDescription = getString(if (romaji) R.string.search_romaji_on else R.string.search_romaji_off)
                tooltipText = contentDescription
            }
            showState()
            setOnClickListener {
                romaji = !romaji
                showState()
                Toast.makeText(this@SearchActivity, contentDescription, Toast.LENGTH_SHORT).show()
                search()
            }
        }
        val pasteToggle = Button(this, null, android.R.attr.borderlessButtonStyle).apply {
            text = "📋"
            minWidth = 0
            minimumWidth = 0
            fun showState() {
                alpha = if (autoPaste) 1f else 0.4f
                contentDescription = getString(if (autoPaste) R.string.search_auto_paste_on else R.string.search_auto_paste_off)
                tooltipText = contentDescription
            }
            showState()
            setOnClickListener {
                autoPaste = !autoPaste
                showState()
                Toast.makeText(this@SearchActivity, contentDescription, Toast.LENGTH_SHORT).show()
            }
        }
        scopeToggle = Button(this, null, android.R.attr.borderlessButtonStyle).apply {
            text = "📚"
            minWidth = 0
            minimumWidth = 0
            setOnClickListener { chooseScope() }
        }
        val searchRow = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(input, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            addView(scopeToggle)
            addView(romajiToggle)
            addView(pasteToggle)
            addView(clear)
        }

        // "Only in Jitendex, 大辞林" while dictionaries are chosen, with All to search them all again
        scopeLabel = TextView(this).apply {
            textSize = 14f
            alpha = 0.7f
            isSingleLine = true
            ellipsize = TextUtils.TruncateAt.END
            setOnClickListener { chooseScope() }
        }
        scopeRow = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            visibility = View.GONE
            addView(scopeLabel, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            addView(Button(this@SearchActivity, null, android.R.attr.borderlessButtonStyle).apply {
                setText(R.string.search_scope_all)
                isAllCaps = false
                setOnClickListener {
                    scope = null
                    search()
                }
            })
        }

        // "Pasted from the clipboard", with Undo, for a while after the clipboard's text was searched
        pasted = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            visibility = View.GONE
            addView(TextView(this@SearchActivity).apply {
                setText(R.string.search_pasted)
                textSize = 14f
                alpha = 0.7f
            }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            addView(Button(this@SearchActivity, null, android.R.attr.borderlessButtonStyle).apply {
                setText(R.string.search_pasted_undo)
                isAllCaps = false
                setOnClickListener { undoPaste() }
            })
        }

        // Words with the text searched in them, not only at their start (*十分*), as Akebi's "Find containing"
        containing = Button(this, null, android.R.attr.borderlessButtonStyle).apply {
            isAllCaps = false
            minHeight = 0
            minimumHeight = 0
            gravity = Gravity.START or Gravity.CENTER_VERTICAL
            setPadding(0, 0, 0, 0)
            visibility = View.GONE
            setOnClickListener {
                (tag as? String)?.let { word ->
                    hideKeyboard()
                    searchFor("*$word*")
                }
            }
        }

        queryView = MarkedTextView(this).apply {
            textSize = 22f
            setLineSpacing(0f, 1.2f)
            setPadding(0, (4 * dp).toInt(), 0, (4 * dp).toInt())
        }
        val taps = GestureDetector(this, object : GestureDetector.SimpleOnGestureListener() {
            override fun onSingleTapUp(e: MotionEvent): Boolean {
                val offset = queryView.characterAt(e.x, e.y)
                if (offset >= 0) {
                    hideKeyboard()
                    rememberNow = true
                    steps.show(step(at = offset), lookup.scrollY)
                    returnScroll = null
                    lookUpAt(offset)
                }
                return true
            }
        })
        queryView.setOnTouchListener { _, event -> taps.onTouchEvent(event); true }
        val maxQueryHeight = (resources.displayMetrics.heightPixels * 0.25f).toInt()
        queryScroll = object : ScrollView(this) {
            override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) = super.onMeasure(
                widthMeasureSpec,
                MeasureSpec.makeMeasureSpec(maxQueryHeight, MeasureSpec.AT_MOST),
            )
        }
        queryScroll.addView(queryView)
        // Translates what was searched
        translation = TranslationStrip(this) { queryView.text.toString().trim().takeIf { it.any(Japanese::isJapanese) } }

        message = TextView(this).apply {
            textSize = 16f
            setPadding(0, (8 * dp).toInt(), 0, 0)
        }

        // While nothing is typed: the searches made before, then how to search
        historyList = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        hint = ScrollView(this).apply {
            addView(LinearLayout(this@SearchActivity).apply {
                orientation = LinearLayout.VERTICAL
                addView(historyList, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
                addView(TextView(this@SearchActivity).apply {
                    textSize = 16f
                    setPadding(0, (8 * dp).toInt(), 0, pad)
                    setText(R.string.search_intro)
                }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            })
        }

        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, pad / 2, pad, 0)
            addView(searchRow, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(scopeRow, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(pasted, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(queryScroll, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(containing, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(translation.view, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(message, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(FrameLayout(this@SearchActivity).apply {
                addView(lookup.web, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
                addView(hint, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
            }, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        }
        // The insets become the frame's padding, so the content keeps its own.
        setContentView(FrameLayout(this).apply {
            fitsSystemWindows = true
            addView(content, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        })
        show(Shown.Hint)
        // Kept when the page is made again (turning the phone), not when it's left
        scope = savedInstanceState?.getStringArrayList(STATE_SCOPE)?.toSet()
        val shown = savedInstanceState?.getString(STATE_STEPS)?.let {
            steps.restore(it)
            steps.current
        }
        if (shown != null) {
            source = sourceApp()
            goTo(shown)
        } else {
            takeText(intent)
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        scope?.let { outState.putStringArrayList(STATE_SCOPE, ArrayList(it)) }
        outState.putString(STATE_STEPS, steps.save(lookup.scrollY))
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        takeText(intent)
    }

    /** Back from results looked up in a definition to those they're from, else to the search before, else as usual */
    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        if (::lookup.isInitialized && lookup.back()) return
        val before = steps.back()
        if (before != null) goTo(before) else @Suppress("DEPRECATION") super.onBackPressed()
    }

    /**
     * Shows [step], a search made before, again as it was: its text in the box, its word if it
     * was a tile's, the character tapped if one was, the results scrolled where they were left.
     */
    private fun goTo(step: SearchSteps.Step) {
        hideKeyboard()
        linked = step.word.takeIf { it.isNotEmpty() }?.let { it to step.reading }
        settingText = true
        input.setText(step.query)
        input.setSelection(input.text.length)
        settingText = false
        handed = step.handed
        main.removeCallbacks(searchSoon)
        rememberNow = false
        stepping = true
        search()
        stepping = false
        returnScroll = step.scroll.takeIf { it > 0 }
        if (step.at >= 0 && step.at < queryView.text.length) lookUpAt(step.at)
    }

    /** The search the page has now, [at] the character of the query tapped, if one was ([SearchSteps.Step]) */
    private fun step(at: Int = -1) = SearchSteps.Step(
        input.text.toString().trim(), linked?.first.orEmpty(), linked?.second.orEmpty(), handed, at,
    )

    /** A tile's [word] (with its [reading]), tapped: it's searched, only that word showing, as a link to it does */
    private fun searchWord(word: String, reading: String) {
        hideKeyboard()
        linked = word to reading
        searchFor(word, handed = true)
    }

    override fun onResume() {
        super.onResume()
        profile.resume()
        resumedAt = System.currentTimeMillis()
        // Dictionaries turned off or deleted meanwhile aren't searched; with none left, all are
        scope?.let { chosen ->
            val on = DictionaryDb.get(this).enabledDictionaries().mapTo(HashSet()) { it.title }
            val kept = chosen.filterTo(HashSet()) { it in on }
            if (kept != chosen) {
                scope = kept.ifEmpty { null }
                search()
            }
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        // Android lets an app read the clipboard only while it has the focus
        if (hasFocus) pasteClipboard()
    }

    override fun onPause() {
        cameWithText = false
        super.onPause()
    }

    override fun onStop() {
        pending?.let { remember(it) }
        // Hidden: settings read meanwhile aren't this screen's
        profile.release()
        super.onStop()
    }

    override fun onDestroy() {
        main.removeCallbacks(searchSoon)
        main.removeCallbacks(rememberSoon)
        main.removeCallbacks(hidePasted)
        marker.shutdownNow()
        lookup.close()
        profile.release()
        translation.close()
        super.onDestroy()
    }

    /**
     * Text selected in another app (PROCESS_TEXT), linked to (hiroi://search?q=…, or one word:
     * hiroi://word?term=…&reading=…) or handed over by Hiroi itself (EXTRA_QUERY).
     */
    private fun takeText(intent: Intent) {
        val link = intent.data?.takeIf { it.scheme == "hiroi" }
        val word = link?.takeIf { it.host == "word" }?.getQueryParameter("term")?.trim()?.takeIf { it.isNotEmpty() }
        val text = intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT) ?: intent.getStringExtra(EXTRA_QUERY)
            ?: link?.getQueryParameter("q") ?: word
        source = sourceApp()
        if (text.isNullOrBlank()) {
            input.requestFocus()
            window.setSoftInputMode(android.view.WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE)
            return
        }
        cameWithText = true
        linked = word?.let { it to link?.getQueryParameter("reading").orEmpty().trim() }
        searchFor(text.toString().trim(), handed = true)
    }

    /**
     * Puts [text] in the search box and searches it, kept in the history once it finds something;
     * [handed]: it's not typed ([handed]).
     */
    private fun searchFor(text: String, handed: Boolean = false) {
        settingText = true
        input.setText(text)
        input.setSelection(input.text.length)
        settingText = false
        this.handed = handed
        main.removeCallbacks(searchSoon)
        rememberNow = true
        search()
    }

    /**
     * Searches what was copied since the page last looked, if it's Japanese (and not marked as
     * sensitive, as passwords are) and it's on ([autoPaste]): not when the page came with text
     * of its own, nor what was copied on the page itself. "Pasted from the clipboard" says so for
     * a while, with Undo.
     */
    private fun pasteClipboard() {
        if (!autoPaste || cameWithText) return
        val clipboard = getSystemService(ClipboardManager::class.java) ?: return
        val description = clipboard.primaryClipDescription ?: return
        val seen = prefs.getLong("search_paste_seen", -1L)
        val time = description.timestamp
        if (time <= seen) return
        prefs.edit().putLong("search_paste_seen", time).apply()
        // The first time, only something just copied; never something copied here
        if (seen < 0 && System.currentTimeMillis() - time > FIRST_PASTE_MS || time > resumedAt) return
        if (!description.hasMimeType(ClipDescription.MIMETYPE_TEXT_PLAIN) && !description.hasMimeType(ClipDescription.MIMETYPE_TEXT_HTML)) return
        if (android.os.Build.VERSION.SDK_INT >= 33 && description.extras?.getBoolean(ClipDescription.EXTRA_IS_SENSITIVE) == true) return
        val text = clipboard.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(this)?.toString()?.trim() ?: return
        if (text.isEmpty() || text.length > MAX_PASTED || text.none(Japanese::isJapanese) || text == input.text.toString().trim()) return
        beforePaste = input.text.toString()
        linked = null
        searchFor(text, handed = true)
        hideKeyboard()
        pasted.visibility = View.VISIBLE
        main.removeCallbacks(hidePasted)
        main.postDelayed(hidePasted, PASTED_SHOWN_MS)
    }

    /** Puts back what the box had before the clipboard's text, and forgets that search */
    private fun undoPaste() {
        val before = beforePaste ?: return
        beforePaste = null
        main.removeCallbacks(hidePasted)
        pasted.visibility = View.GONE
        val text = input.text.toString().trim()
        forgetPending()
        steps.forgetCurrent()
        history.remove(text)
        if (remembered == text) remembered = null
        if (before.isEmpty()) {
            settingText = true
            input.setText("")
            settingText = false
            handed = false
        } else {
            searchFor(before)
        }
    }

    /**
     * Searches the box's text (as kana, if typed in romaji), from its first Japanese character;
     * text in Latin letters that isn't romaji by meaning (eat, essen), and romaji that finds
     * nothing too. Without the characters that show nothing (Spotify's between every two).
     */
    private fun search() {
        val typed = Japanese.withoutInvisible(input.text.toString()).trim()
        val text = if (romaji && Romaji.hasRomaji(typed)) Romaji.toKana(typed) else typed
        queryView.text = text
        queryView.highlight = null
        queryView.marks = emptyList()
        queryView.rubies = emptyList()
        queryView.furigana = false
        queryScroll.visibility = if (text.isEmpty()) View.GONE else View.VISIBLE
        // The search shown before is kept, unless this is it typed on or back
        pending?.let { if (text.isEmpty() || !(text.startsWith(it.query) || it.query.startsWith(text))) remember(it) else forgetPending() }
        val first = text.indexOfFirst(Japanese::isJapanese)
        val wildcard = Wildcard.parse(text, questionMarks = !handed)
        if (linked?.first != text) linked = null
        if (!stepping) {
            steps.show(step(), lookup.scrollY)
            returnScroll = null
        }
        containing.visibility = View.GONE
        when {
            text.isEmpty() -> {
                lookup.cancel()
                rememberNow = false
                show(Shown.Hint)
            }
            wildcard != null && wildcard.literal.isEmpty() -> {
                lookup.cancel()
                rememberNow = false
                show(Shown.Message, getString(R.string.search_wildcard_empty))
            }
            wildcard != null -> lookUpWildcard(wildcard)
            // Latin letters only: English, German… or romaji that's all kana now
            typed.none(Japanese::isJapanese) && Meanings.words(typed).isNotEmpty() ->
                lookUpLatin(typed, kana = text.takeIf { first == 0 && it.none { c -> c in 'a'..'z' || c in 'A'..'Z' } })
            first < 0 -> {
                lookup.cancel()
                rememberNow = false
                show(Shown.Message, getString(R.string.search_not_japanese))
            }
            linked != null -> {
                val (word, reading) = linked!!
                show(Shown.Message, getString(R.string.looking_up))
                lookup.lookUpWord(word, reading) { showOutcome(text, it, 0) }
                showFurigana(text)
            }
            else -> {
                // From the Latin letters right before it (Tシャツ, ＣＤを), or from it if they're no word with it
                var start = first
                while (start > 0 && TextVariants.isLatin(text[start - 1])) start--
                lookUpAt(start, fallback = first, complete = true)
                showFurigana(text)
            }
        }
        translation.refresh()
        markQuery(text)
    }

    /** 📚 dimmed while all the dictionaries are searched; else full, with the line naming those that are */
    private fun showScope() {
        val scope = scope
        scopeToggle.alpha = if (scope == null) 0.4f else 1f
        scopeToggle.contentDescription = getString(if (scope == null) R.string.search_scope_all_shown else R.string.search_scope)
        scopeToggle.tooltipText = scopeToggle.contentDescription
        scopeRow.visibility = if (scope == null) View.GONE else View.VISIBLE
        if (scope == null) return
        val aliases = DictionarySettings(this).aliases
        val names = DictionaryDb.get(this).enabledDictionaries().filter { it.title in scope }.map { aliases[it.title] ?: it.title }
        scopeLabel.text = getString(R.string.search_scope_only, names.joinToString(", "))
    }

    /** Lets the user choose the dictionaries to search, once their tabs are known (read from their files, so not here) */
    private fun chooseScope() {
        val db = DictionaryDb.get(this)
        val settings = DictionarySettings(this)
        marker.execute {
            val titles = db.enabledDictionaries().filter { it.terms > 0 }.map { it.title }
            val tabs = runCatching { settings.tabs(db) }.getOrDefault(emptyMap())
            val aliases = settings.aliases
            runOnUiThread { if (!isDestroyed) showScopeChoice(titles, tabs, aliases) }
        }
    }

    /**
     * The term dictionaries turned on, [titles], each to tick, with the result tabs that have more
     * than one of them ([tabs]) first, which tick all of theirs. Search searches those ticked;
     * none, or all, is all the dictionaries, as All dictionaries is.
     */
    private fun showScopeChoice(titles: List<String>, tabs: Map<String, String>, aliases: Map<String, String>) {
        if (titles.size < 2) {
            Toast.makeText(this, R.string.search_scope_one, Toast.LENGTH_SHORT).show()
            return
        }
        val groups = titles.groupBy { tabs[it] ?: ResultTabs.JAPANESE }.toList().filter { (_, members) -> members.size in 2 until titles.size }
        val labels = groups.map { (tab, members) ->
            val name = ResultTabs.flag(tab)?.let { "${it.emoji} $tab" } ?: tab
            getString(R.string.search_scope_group, name, members.size)
        } + titles.map { aliases[it] ?: it }
        val scope = scope
        val checked = BooleanArray(labels.size) { i -> i >= groups.size && scope != null && titles[i - groups.size] in scope }
        fun place(title: String) = groups.size + titles.indexOf(title)
        fun groupsFollow(list: android.widget.ListView?) = groups.forEachIndexed { g, (_, members) ->
            checked[g] = members.all { checked[place(it)] }
            list?.setItemChecked(g, checked[g])
        }
        groupsFollow(null)
        AlertDialog.Builder(this)
            .setTitle(R.string.search_scope)
            .setMultiChoiceItems(labels.toTypedArray(), checked) { dialog, which, isChecked ->
                val list = (dialog as AlertDialog).listView
                if (which < groups.size) for (title in groups[which].second) {
                    checked[place(title)] = isChecked
                    list.setItemChecked(place(title), isChecked)
                }
                groupsFollow(list)
            }
            .setPositiveButton(R.string.search_scope_search) { _, _ ->
                val chosen = titles.filterIndexedTo(HashSet()) { i, _ -> checked[groups.size + i] }
                this.scope = chosen.takeIf { it.isNotEmpty() && it.size < titles.size }
                search()
            }
            .setNeutralButton(R.string.search_scope_all) { _, _ ->
                this.scope = null
                search()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /**
     * Looks up the word at [offset], or at [fallback] if there's none there; [complete]: with the
     * words the text from there may be the start of first ([DictionaryLookup.lookUpCompleting]).
     */
    private fun lookUpAt(offset: Int, fallback: Int = offset, complete: Boolean = false) {
        val text = queryView.text.toString()
        show(Shown.Message, getString(R.string.looking_up))
        val onResult = { outcome: Lookup ->
            if (outcome !is Lookup.Found && fallback != offset) lookUpAt(fallback, complete = complete) else showOutcome(text, outcome, 0)
        }
        if (complete) lookup.lookUpCompleting(text, offset) { outcome ->
            onResult(outcome)
            if (outcome is Lookup.Found && queryView.text.toString() == text) {
                showContaining(text.substring(outcome.result.start, outcome.result.end.coerceAtMost(text.length)))
            }
        } else {
            lookup.lookUp(text, offset, onResult = onResult)
        }
    }

    /** "Words containing …" for [word], the word found in what was typed (kana and kanji, not too long), which searches *[word]* */
    private fun showContaining(word: String) {
        if (word.length !in 1..MAX_CONTAINING || !word.all { Japanese.isKanji(it) || Japanese.isKanaOnly(it.toString()) }) return
        containing.tag = word
        containing.text = getString(R.string.search_containing, word)
        containing.visibility = View.VISIBLE
    }

    /**
     * Text in Latin letters, in sections: the word [kana] (the query typed as romaji) is all of,
     * the words of its meaning, and what it might have been meant as. The query box shows it as typed.
     */
    private fun lookUpLatin(query: String, kana: String?) {
        queryView.text = query
        show(Shown.Message, getString(R.string.looking_up))
        lookup.lookUpLatin(query, kana, correctRomaji = romaji) { showOutcome(query, it, 0) }
    }

    /** Words the wildcards match ([Wildcard]); the longest text without them is highlighted. */
    private fun lookUpWildcard(wildcard: Wildcard) {
        val text = queryView.text.toString()
        show(Shown.Message, getString(R.string.looking_up))
        lookup.lookUpWildcard(wildcard) { showOutcome(text, it, wildcard.start) }
    }

    /** [outcome] of looking up in [text], unless it changed meanwhile; the result's text starts at [shift] in it. */
    private fun showOutcome(text: String, outcome: Lookup, shift: Int) {
        if (queryView.text.toString() != text) return
        when (outcome) {
            is Lookup.Message -> {
                rememberNow = false
                show(Shown.Message, outcome.text)
            }
            is Lookup.Found -> {
                queryView.highlight = outcome.result.start + shift to outcome.result.end + shift
                show(Shown.Results)
                lookup.show(outcome)
                returnScroll?.let { lookup.scrollTo(it) }
                returnScroll = null
                found(text, outcome.result)
            }
        }
    }

    /** [result] found for [text]: kept in the history now if the search was asked for outright, else once it has shown a while */
    private fun found(text: String, result: LookupResult) {
        val first = result.terms.firstOrNull()
        val entry = SearchHistory.Entry(text, first?.expression.orEmpty(), first?.reading.orEmpty())
        forgetPending()
        if (rememberNow) {
            rememberNow = false
            history.add(entry)
            remembered = entry.query
        } else {
            pending = entry
            main.postDelayed(rememberSoon, REMEMBER_DELAY_MS)
        }
    }

    /**
     * Puts [entry] in the history, instead of the query this visit kept last if it's that typed
     * on (たべ, then たべさせ), and not at all if it's that typed back.
     */
    private fun remember(entry: SearchHistory.Entry) {
        forgetPending()
        val last = remembered
        when {
            last == null || !(entry.query.startsWith(last) || last.startsWith(entry.query)) -> history.add(entry)
            entry.query.length >= last.length -> history.add(entry, replacing = last)
            else -> return
        }
        remembered = entry.query
    }

    private fun forgetPending() {
        main.removeCallbacks(rememberSoon)
        pending = null
    }

    /** The searches made before, each to search again or remove, and a button that removes them all */
    private fun showHistory() {
        historyList.removeAllViews()
        val entries = history.list()
        if (entries.isEmpty()) return
        historyList.addView(LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(TextView(this@SearchActivity).apply {
                setText(R.string.search_history)
                textSize = 14f
                alpha = 0.7f
            }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            addView(Button(this@SearchActivity, null, android.R.attr.borderlessButtonStyle).apply {
                setText(R.string.search_history_clear)
                isAllCaps = false
                setOnClickListener { confirmClearHistory() }
            })
        })
        for (entry in entries) historyList.addView(historyRow(entry), LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
    }

    /** [entry]'s query, with the word it found under it if that's another; tapping it searches it again */
    private fun historyRow(entry: SearchHistory.Entry): View = LinearLayout(this).apply {
        gravity = Gravity.CENTER_VERTICAL
        setBackgroundResource(TypedValue().also { theme.resolveAttribute(android.R.attr.selectableItemBackground, it, true) }.resourceId)
        setOnClickListener {
            hideKeyboard()
            searchFor(entry.query)
        }
        addView(LinearLayout(this@SearchActivity).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(0, (6 * dp).toInt(), 0, (6 * dp).toInt())
            addView(TextView(this@SearchActivity).apply {
                text = entry.query
                textSize = 18f
                isSingleLine = true
                ellipsize = TextUtils.TruncateAt.END
            })
            val word = listOf(entry.word, entry.reading).filter { it.isNotEmpty() }.distinct().joinToString("・")
            if (entry.word.isNotEmpty() && entry.word != entry.query) addView(TextView(this@SearchActivity).apply {
                text = getString(R.string.search_history_found, word)
                textSize = 14f
                alpha = 0.7f
                isSingleLine = true
                ellipsize = TextUtils.TruncateAt.END
            })
        }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        addView(Button(this@SearchActivity, null, android.R.attr.borderlessButtonStyle).apply {
            text = "✕"
            minWidth = 0
            minimumWidth = 0
            alpha = 0.6f
            contentDescription = getString(R.string.search_history_remove, entry.query)
            tooltipText = contentDescription
            setOnClickListener {
                history.remove(entry.query)
                if (remembered == entry.query) remembered = null
                showHistory()
            }
        })
    }

    private fun confirmClearHistory() {
        AlertDialog.Builder(this)
            .setMessage(R.string.search_history_clear_confirm)
            .setPositiveButton(R.string.search_history_clear) { _, _ ->
                history.clear()
                remembered = null
                showHistory()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /** Readings over the query's words, once they're found (after its results). */
    private fun showFurigana(text: String) {
        queryView.furigana = true
        lookup.parse(text) { words ->
            if (queryView.text.toString() != text) return@parse
            val rubies = mutableListOf<MarkedTextView.Ruby>()
            var offset = 0
            for (segment in words.flatten()) {
                segment.reading?.let { rubies += MarkedTextView.Ruby(offset, offset + segment.text.length, it) }
                offset += segment.text.length
            }
            queryView.rubies = rubies
        }
    }

    /** The words you have in Anki, marked in the query as in the overlay's panel. */
    private fun markQuery(text: String) {
        if (text.isEmpty()) return
        marker.execute {
            val marks = KnownWords.marksIn(this, text)
            val style = MarkStyle.of(MarkSettings(this))
            runOnUiThread {
                if (isDestroyed || queryView.text.toString() != text) return@runOnUiThread
                queryView.markStyle = style
                queryView.marks = marks
            }
        }
    }

    private enum class Shown { Hint, Message, Results }

    private fun show(what: Shown, text: String = "") {
        message.text = text
        message.visibility = if (what == Shown.Message) View.VISIBLE else View.GONE
        lookup.web.visibility = if (what == Shown.Results) View.VISIBLE else View.INVISIBLE
        hint.visibility = if (what == Shown.Hint) View.VISIBLE else View.GONE
        if (what == Shown.Hint) showHistory()
    }

    private fun hideKeyboard() {
        getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(input.windowToken, 0)
    }

    /** The app that sent the page here, if not Hiroi itself, for a card's {document-title} */
    private fun sourceApp(): String = referrer?.host?.takeIf { it != packageName }?.let(::appLabel).orEmpty()

    private fun appLabel(packageName: String): String =
        runCatching { packageManager.getApplicationLabel(packageManager.getApplicationInfo(packageName, 0)).toString() }.getOrDefault(packageName)

    companion object {
        private const val SEARCH_DELAY_MS = 300L

        /** How long a search's results show before it's kept in the history, unless it's asked for outright */
        private const val REMEMBER_DELAY_MS = 2000L

        /** Clipboard text longer than this is no search */
        private const val MAX_PASTED = 300

        /** How long "Pasted from the clipboard" and its Undo show */
        private const val PASTED_SHOWN_MS = 15_000L

        /** The first time, the clipboard is searched only if its text was copied this recently */
        private const val FIRST_PASTE_MS = 10 * 60 * 1000L

        /** The longest word "Words containing" is offered for */
        private const val MAX_CONTAINING = 8
        const val EXTRA_QUERY = "io.github.kvth.hiroi.QUERY"

        /** The dictionaries chosen ([scope]), kept while the page is made again */
        private const val STATE_SCOPE = "scope"

        /** The searches Back goes back through ([steps]), kept while the page is made again */
        private const val STATE_STEPS = "steps"

        fun intent(context: Context, query: String? = null): Intent =
            Intent(context, SearchActivity::class.java).apply { if (query != null) putExtra(EXTRA_QUERY, query) }
    }
}
