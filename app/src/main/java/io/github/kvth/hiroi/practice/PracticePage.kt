package io.github.kvth.hiroi.practice

import android.app.Activity
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.text.Editable
import android.text.Spannable
import android.text.SpannableStringBuilder
import android.text.TextUtils
import android.text.TextWatcher
import android.text.style.ForegroundColorSpan
import android.text.style.StyleSpan
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import io.github.kvth.hiroi.DictionaryLookup
import io.github.kvth.hiroi.LookupOutcome
import io.github.kvth.hiroi.R
import io.github.kvth.hiroi.RustSetup
import io.github.kvth.hiroi.settings.KanjiPageSettings
import io.github.kvth.hiroi.stats.RustHistory
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.Executors

/**
 * The kanji page's Practice tab: writing kanji or kana as they're meant to be written, stroke by
 * stroke. Its three screens: the form choosing what to practise (kanji from your words in Anki,
 * a JLPT or Kanken level, the words looked up lately or a text, with the kanji's meanings, words
 * with it left out (○), or both as the cue; or rows of the kana table, cued by their romaji, the
 * other script or their sound) and how much help there is ([KanjiPageSettings.TRACE],
 * [KanjiPageSettings.GUIDED], [KanjiPageSettings.RECALL]); writing them one after another, or back
 * and forth ([PracticePad], each stroke checked
 * by the core as it's lifted, or all at the end in Recall); and how the run went, with its missed
 * ones to practise again. Nothing is kept from a run but the form's choices ([settings]).
 * [kanjiPage] is the kanji page's core call, for your words in Anki by their marks' rules.
 */
class PracticePage(
    private val activity: Activity,
    private val settings: KanjiPageSettings,
    private val lookup: DictionaryLookup,
    private val kanjiPage: (kind: String, args: JSONObject) -> String,
) {
    private val dp = activity.resources.displayMetrics.density
    private val primary = themeColor(android.R.attr.textColorPrimary)
    private val secondary = themeColor(android.R.attr.textColorSecondary)
    private val accent = themeColor(android.R.attr.colorAccent)
    private val worker = Executors.newSingleThreadExecutor()
    private var closed = false

    val view = FrameLayout(activity)

    private val setup = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
    private val summary = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
    private val setupScroll = ScrollView(activity).apply { addView(setup) }
    private val summaryScroll = ScrollView(activity).apply { addView(summary) }
    private val writing = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }

    private var kana: RustSetup.KanaTable? = null
    private var rules: List<Rule>? = null

    /** A rule of the marks', with how many kanji it colours */
    private class Rule(val id: String, val name: String, val color: Int, val kanji: Int)

    /** The set the form chooses, once it's been worked out (null meanwhile), and which time it's of */
    private var set: List<PracticeItem>? = null
    private var setGeneration = 0
    private val startButton = button(R.string.practice_start) { start() }
    private val setStatus = text(14f, secondary)

    // Writing
    private val progress = text(14f, secondary)
    private val previousButton = button(R.string.practice_previous) { previous() }.apply { textSize = 26f; contentDescription = activity.getString(R.string.practice_previous_about) }
    private val forwardButton = button(R.string.practice_forward) { next() }.apply { textSize = 26f; contentDescription = activity.getString(R.string.practice_forward_about) }
    private val tally = text(14f, secondary)
    private val cue = text(CUE_SIZE, primary).apply { gravity = Gravity.CENTER }
    private val cueDetail = text(15f, secondary).apply { gravity = Gravity.CENTER }
    private val speakButton = button(R.string.practice_speak) { speakCue() }
    /** The words with a kanji its cue shows ([examples]), and the button for the next ones */
    private val exampleLines = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
    private val moreWordsButton = button(R.string.practice_more_words) { moreExamples(MORE_EXAMPLES) }
    private val cueScroll = ScrollView(activity).apply { isFillViewport = true }
    private val feedback = text(15f, primary).apply { gravity = Gravity.CENTER }
    private val pad = PracticePad(activity, PracticePad.Colors(primary, secondary, accent, WRONG, SLIPPED)).apply { onStroke = ::stroked }
    private val hintButton = button(R.string.practice_hint) { hint() }
    private val showButton = button(R.string.practice_show) { showStrokes() }
    private val undoButton = button(R.string.practice_undo) { undo() }
    private val clearButton = button(R.string.practice_clear) { clearWriting() }
    private val checkButton = button(R.string.practice_check) { checkAll() }
    private val result = text(20f, primary).apply { gravity = Gravity.CENTER }
    private val reveal = text(16f, secondary).apply { gravity = Gravity.CENTER }
    private val rightButton = button(R.string.practice_wrote_it_right) { wroteItRight() }
    private val againButton = button(R.string.practice_again) { showItem() }
    private val nextButton = button(R.string.practice_next) { next() }
    private val resultPanel = LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
        visibility = View.GONE
        addView(result, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        addView(reveal, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        addView(LinearLayout(activity).apply {
            gravity = Gravity.CENTER
            addView(rightButton)
            addView(againButton)
            addView(nextButton)
        }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
    }

    private var run: PracticeRun? = null
    private var attempt = Attempt()
    /** The help the run started with, kept while it goes */
    private var help = KanjiPageSettings.GUIDED
    private var kanaRun = false
    /** The current character's strokes (the main form's count), once known; 0 meanwhile */
    private var total = 0
    /** Strokes lifted while one was being checked, to check after it */
    private val waiting = ArrayDeque<FloatArray>()
    private var checking = false
    /** Changes when the stroke being checked is taken back, so its answer is dropped */
    private var checks = 0
    /** Changes with each character shown, so answers for the one before are dropped */
    private var shown = 0
    /** What the cue says aloud, for a kana */
    private var spoken: String? = null
    /** The word a kanji's cue left it out of, to show it in once written */
    private var cueWord: String? = null
    /** The words with a kanji shown under its cue, the commonest first, where the next ones are (null: no more), and whether the kanji is in them, once written */
    private val examples = mutableListOf<DictionaryLookup.ExampleWord>()
    private var nextExample: Int? = null
    private var revealed = false

    init {
        val pad16 = (16 * dp).toInt()
        setup.setPadding(pad16, pad16 / 2, pad16, pad16)
        summary.setPadding(pad16, pad16 / 2, pad16, pad16)
        writing.setPadding(pad16 / 2, 0, pad16 / 2, pad16 / 2)
        writing.addView(LinearLayout(activity).apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(previousButton)
            addView(progress)
            addView(forwardButton)
            addView(View(activity), LinearLayout.LayoutParams(0, 1, 1f))
            addView(tally)
            addView(button(R.string.practice_end) { end() })
        }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        // The cue has the room the rest leaves, so the box stays where it is
        cueScroll.addView(LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            for (v in listOf(cue, cueDetail)) addView(v, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(speakButton, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
            addView(exampleLines, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { topMargin = (4 * dp).toInt() })
            addView(moreWordsButton, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
        })
        writing.addView(cueScroll, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        writing.addView(feedback, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { bottomMargin = (4 * dp).toInt() })
        writing.addView(resultPanel, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        val buttons = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            for (b in listOf(hintButton, showButton, undoButton, clearButton, checkButton)) addView(b, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
        }
        val height = (activity.resources.displayMetrics.heightPixels * PAD_OF_SCREEN).toInt()
        writing.addView(LinearLayout(activity).apply {
            addView(pad, LinearLayout.LayoutParams(0, MATCH_PARENT, 1f))
            addView(buttons, LinearLayout.LayoutParams(WRAP_CONTENT, MATCH_PARENT))
        }, LinearLayout.LayoutParams(MATCH_PARENT, height))
        view.addView(setupScroll, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        view.addView(writing, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        view.addView(summaryScroll, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        showScreen(setupScroll)
        // The kana table and the marks' rules, and the strokes read once, off the main thread
        background({
            RustSetup.practiceKana() to readRules()
        }) { (table, found) ->
            kana = table
            rules = found
            if (setupScroll.visibility == View.VISIBLE) buildSetup()
        }
    }

    /** Shown again: the form, unless a run is going on */
    fun show() {
        if (run == null && setupScroll.visibility == View.VISIBLE) buildSetup()
    }

    /** A run of just [kanji], as a kanji card's ✎ Practise asks */
    fun practise(kanji: String) {
        background({
            val found = JSONArray(kanjiPage("practiceSet", JSONObject().put("source", "list").put("kanji", JSONArray().put(kanji))))
            items(found)
        }) { items ->
            if (items.isEmpty()) {
                buildSetup()
                setStatus.text = activity.getString(R.string.practice_no_strokes, kanji)
            } else {
                startRun(PracticeRun(items), kanjiRun = true)
            }
        }
    }

    /** Back: from writing to how it went, from that to the form; false on the form */
    fun back(): Boolean = when {
        writing.visibility == View.VISIBLE -> {
            end()
            true
        }
        summaryScroll.visibility == View.VISIBLE -> {
            run = null
            buildSetup()
            true
        }
        else -> false
    }

    fun close() {
        closed = true
        worker.shutdownNow()
    }

    private fun showScreen(screen: View) {
        for (s in listOf(setupScroll, writing, summaryScroll)) s.visibility = if (s === screen) View.VISIBLE else View.GONE
    }

    // ---- The form ------------------------------------------------------------------------------

    private fun buildSetup() {
        showScreen(setupScroll)
        setup.removeAllViews()
        row(R.string.practice_what, listOf(KanjiPageSettings.KANJI to R.string.practice_kanji, KanjiPageSettings.KANA to R.string.practice_kana), settings.practiceKind) {
            settings.practiceKind = it
            buildSetup()
        }
        if (settings.practiceKind == KanjiPageSettings.KANA) kanaSetup() else kanjiSetup()
        row(
            R.string.practice_how_many,
            KanjiPageSettings.COUNTS.map { n -> n.toString() to if (n == 0) R.string.practice_all else 0 },
            settings.practiceCount.toString(),
        ) {
            settings.practiceCount = it.toInt()
            buildSetup()
        }
        row(
            R.string.practice_order,
            listOf("false" to R.string.practice_in_order, "true" to R.string.practice_shuffled),
            settings.practiceShuffle.toString(),
        ) {
            settings.practiceShuffle = it.toBoolean()
            buildSetup()
        }
        row(
            R.string.practice_help,
            listOf(KanjiPageSettings.TRACE to R.string.practice_trace, KanjiPageSettings.GUIDED to R.string.practice_guided, KanjiPageSettings.RECALL to R.string.practice_recall),
            settings.practiceLevelOfHelp,
        ) {
            settings.practiceLevelOfHelp = it
            buildSetup()
        }
        setup.addView(text(14f, secondary).apply {
            setText(
                when (settings.practiceLevelOfHelp) {
                    KanjiPageSettings.TRACE -> R.string.practice_trace_about
                    KanjiPageSettings.RECALL -> R.string.practice_recall_about
                    else -> R.string.practice_guided_about
                },
            )
        })
        setup.addView(startButton, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = (16 * dp).toInt() })
        setup.addView(setStatus)
        findSet()
    }

    private fun kanjiSetup() {
        row(
            R.string.practice_from,
            listOf(
                KanjiPageSettings.FROM_DECK to R.string.practice_from_deck,
                KanjiPageSettings.FROM_JLPT to R.string.practice_from_jlpt,
                KanjiPageSettings.FROM_KANKEN to R.string.practice_from_kanken,
                KanjiPageSettings.FROM_RECENT to R.string.practice_from_recent,
                KanjiPageSettings.FROM_TEXT to R.string.practice_from_text,
            ),
            settings.practiceSource,
        ) {
            settings.practiceSource = it
            buildSetup()
        }
        when (settings.practiceSource) {
            KanjiPageSettings.FROM_DECK -> {
                val rules = rules
                when {
                    rules == null -> setup.addView(text(14f, secondary).apply { setText(R.string.looking_up) })
                    rules.isEmpty() || rules.all { it.kanji == 0 } -> setup.addView(text(14f, secondary).apply { setText(R.string.practice_no_deck) })
                    else -> {
                        val chosen = settings.practiceRules.filter { id -> rules.any { it.id == id } }.toSet()
                        chips(rules.map { "${it.name} ${it.kanji}" }, rules.map { it.id in chosen || chosen.isEmpty() }, rules.map { it.color }) { i ->
                            val all = rules.map { it.id }.toSet()
                            val now = (chosen.ifEmpty { all }).toMutableSet()
                            if (!now.remove(rules[i].id)) now += rules[i].id
                            settings.practiceRules = if (now == all || now.isEmpty()) emptySet() else now
                            buildSetup()
                        }
                    }
                }
            }
            KanjiPageSettings.FROM_JLPT -> chips((5 downTo 1).map { "N$it" }, (5 downTo 1).map { it == settings.practiceLevel }) { i ->
                settings.practiceLevel = 5 - i
                buildSetup()
            }
            KanjiPageSettings.FROM_KANKEN -> chips(KanjiPageSettings.KANKEN_LEVELS, KanjiPageSettings.KANKEN_LEVELS.map { it == settings.practiceKanken }) { i ->
                settings.practiceKanken = KanjiPageSettings.KANKEN_LEVELS[i]
                buildSetup()
            }
            KanjiPageSettings.FROM_RECENT -> setup.addView(text(14f, secondary).apply { setText(R.string.practice_from_recent_about) })
            KanjiPageSettings.FROM_TEXT -> setup.addView(EditText(activity).apply {
                setText(settings.practiceText)
                hint = activity.getString(R.string.practice_text_hint)
                minLines = 2
                addTextChangedListener(object : TextWatcher {
                    override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
                    override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
                    override fun afterTextChanged(s: Editable?) {
                        settings.practiceText = s?.toString().orEmpty()
                        findSet()
                    }
                })
            }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }
        row(
            R.string.practice_cue,
            listOf(KanjiPageSettings.CUE_BOTH to R.string.practice_cue_both, KanjiPageSettings.CUE_WORD to R.string.practice_cue_word, KanjiPageSettings.CUE_KANJI to R.string.practice_cue_kanji),
            settings.practiceCue,
        ) {
            settings.practiceCue = it
            buildSetup()
        }
    }

    private fun kanaSetup() {
        row(
            R.string.practice_script,
            listOf(KanjiPageSettings.HIRAGANA to R.string.practice_hiragana, KanjiPageSettings.KATAKANA to R.string.practice_katakana, KanjiPageSettings.BOTH to R.string.practice_both),
            settings.kanaScript,
        ) {
            settings.kanaScript = it
            buildSetup()
        }
        val table = kana ?: return setup.addView(text(14f, secondary).apply { setText(R.string.looking_up) })
        val chosen = chosenRows(table)
        label(R.string.practice_rows)
        chips(table.rows.map { rowLabel(it) }, table.rows.map { it.id in chosen }) { i ->
            val now = chosen.toMutableSet()
            if (!now.remove(table.rows[i].id)) now += table.rows[i].id
            settings.kanaRows = now
            buildSetup()
        }
        row(
            R.string.practice_cue,
            listOf(KanjiPageSettings.CUE_ROMAJI to R.string.practice_cue_romaji, KanjiPageSettings.CUE_OTHER to R.string.practice_cue_other, KanjiPageSettings.CUE_SOUND to R.string.practice_cue_sound),
            settings.kanaCue,
        ) {
            settings.kanaCue = it
            buildSetup()
        }
    }

    /** The rows chosen; the plain ones while none are */
    private fun chosenRows(table: RustSetup.KanaTable): Set<String> =
        settings.kanaRows.filter { id -> table.rows.any { it.id == id } }.toSet().ifEmpty { table.rows.filter { it.group == "plain" }.map { it.id }.toSet() }

    /** A row as its chip says it: あ行 (ア行), small ゃ っ, look-alikes */
    private fun rowLabel(row: RustSetup.KanaRow): String {
        val kana = if (settings.kanaScript == KanjiPageSettings.KATAKANA) row.katakana else row.hiragana
        return when (row.group) {
            "small" -> activity.getString(R.string.practice_row_small, kana.take(4).joinToString(""))
            "alike" -> activity.getString(R.string.practice_row_alike, kana.take(2).joinToString("/"))
            else -> kana.firstOrNull().orEmpty() + "行"
        }
    }

    /** What the form chooses, worked out off the main thread; the start button says how many */
    private fun findSet() {
        val generation = ++setGeneration
        set = null
        startButton.isEnabled = false
        setStatus.text = activity.getString(R.string.looking_up)
        val kind = settings.practiceKind
        val table = kana
        if (kind == KanjiPageSettings.KANA && table == null) return
        background({ if (kind == KanjiPageSettings.KANA) kanaSet(table!!) else kanjiSet() }) { found ->
            if (generation != setGeneration) return@background
            set = found
            val count = settings.practiceCount.takeIf { it > 0 }?.coerceAtMost(found.size) ?: found.size
            startButton.isEnabled = found.isNotEmpty()
            startButton.text = activity.getString(R.string.practice_start_count, count)
            setStatus.text = when {
                found.isEmpty() -> activity.getString(R.string.practice_empty_set)
                kind == KanjiPageSettings.KANA -> activity.getString(R.string.practice_kana_in_set, found.size)
                else -> activity.getString(R.string.practice_kanji_in_set, found.size)
            }
        }
    }

    private fun kanaSet(table: RustSetup.KanaTable): List<PracticeItem> {
        val rows = chosenRows(table)
        val script = settings.kanaScript
        return table.rows.filter { it.id in rows }.flatMap { row ->
            val note = when (row.id) {
                "da" -> "だ行"
                "small" -> activity.getString(R.string.practice_small)
                else -> null
            }
            val kana = when (script) {
                KanjiPageSettings.HIRAGANA -> row.hiragana
                KanjiPageSettings.KATAKANA -> row.katakana
                else -> row.hiragana + row.katakana
            }
            kana.map { PracticeItem(it, note = note) }
        }.distinctBy { it.character }
    }

    /** The kanji the form chooses, with your words with each (for its cue) */
    private fun kanjiSet(): List<PracticeItem> {
        val args = JSONObject()
        var recent = emptyMap<String, String>()
        when (settings.practiceSource) {
            KanjiPageSettings.FROM_DECK -> {
                args.put("source", "deck")
                val ids = settings.practiceRules.ifEmpty { rules.orEmpty().map { it.id }.toSet() }
                args.put("rules", JSONArray(ids.toList()))
            }
            KanjiPageSettings.FROM_JLPT -> args.put("source", "jlpt").put("level", settings.practiceLevel)
            KanjiPageSettings.FROM_KANKEN -> args.put("source", "kanken").put("level", settings.practiceKanken)
            KanjiPageSettings.FROM_RECENT -> {
                // The latest first, each kanji with the word it was last looked up in
                val words = RustHistory.words(activity).sortedByDescending { it.last }.map { it.word }
                val found = LinkedHashMap<String, String>()
                for (w in words) for (k in kanjiOf(w)) found.putIfAbsent(k, w)
                recent = found
                args.put("source", "list").put("kanji", JSONArray(found.keys.toList()))
            }
            else -> args.put("source", "list").put("kanji", JSONArray(kanjiOf(settings.practiceText)))
        }
        return items(JSONArray(kanjiPage("practiceSet", args))).map { item ->
            recent[item.character]?.let { item.copy(words = listOf(it) + (item.words - it)) } ?: item
        }
    }

    private fun items(found: JSONArray): List<PracticeItem> = List(found.length()) { i ->
        val o = found.getJSONObject(i)
        val words = o.getJSONArray("words")
        PracticeItem(o.getString("kanji"), List(words.length()) { words.getString(it) })
    }

    private fun readRules(): List<Rule> {
        val a = JSONArray(kanjiPage("practiceRules", JSONObject()))
        return List(a.length()) { a.getJSONObject(it) }.map { Rule(it.getString("id"), it.getString("name"), it.getInt("color"), it.getInt("kanji")) }
    }

    private fun start() {
        val found = set ?: return
        startRun(PracticeRun.of(found, settings.practiceCount, settings.practiceShuffle), kanjiRun = settings.practiceKind != KanjiPageSettings.KANA)
    }

    // ---- Writing ---------------------------------------------------------------------------------

    private fun startRun(practice: PracticeRun, kanjiRun: Boolean) {
        run = practice
        kanaRun = !kanjiRun
        help = settings.practiceLevelOfHelp
        showScreen(writing)
        showItem()
    }

    /** The run's current character, to write anew */
    private fun showItem() {
        val run = run ?: return
        val item = run.current ?: return showSummary()
        shown++
        attempt = Attempt()
        total = 0
        dropUnchecked()
        undoButton.isEnabled = true
        pad.clear()
        pad.writable = true
        resultPanel.visibility = View.GONE
        feedback.text = ""
        progress.text = activity.getString(R.string.practice_progress, run.index + 1, run.items.size)
        previousButton.isEnabled = run.index > 0
        forwardButton.isEnabled = run.index + 1 < run.items.size
        updateTally()
        val recall = help == KanjiPageSettings.RECALL
        checkButton.visibility = if (recall) View.VISIBLE else View.GONE
        hintButton.visibility = if (recall) View.GONE else View.VISIBLE
        showCue(item)
        val showing = shown
        // Its strokes where they go, once the pad has its size: their number, and to trace them
        pad.post {
            val (w, h) = pad.width.toFloat() to pad.height.toFloat()
            background({ RustSetup.practiceGuide(emptyList(), w, h, item.character) }) { guide ->
                if (showing != shown || guide == null) return@background
                total = guide.strokes.size
                cueStrokes()
                if (help == KanjiPageSettings.TRACE) {
                    pad.guide = guide.strokes
                    pad.nextStart = 0
                }
            }
        }
    }

    private fun updateTally() {
        val run = run ?: return
        tally.text = activity.getString(R.string.practice_tally, run.count(Outcome.RIGHT), run.count(Outcome.SLIPS), run.count(Outcome.MISSED))
        // One gone back to says how it was written
        progress.setTextColor(run.outcome(run.index)?.let(::color) ?: secondary)
    }

    /** What to write: a kanji's meanings and words with it left out, one or both; a kana's romaji, the other script or its sound */
    private fun showCue(item: PracticeItem) {
        cue.text = "…"
        cue.textSize = CUE_SIZE
        cueDetail.text = ""
        examples.clear()
        nextExample = null
        revealed = false
        showExamples()
        cueScroll.scrollTo(0, 0)
        spoken = null
        cueWord = null
        speakButton.visibility = View.GONE
        if (kanaRun) return kanaCue(item)
        val showing = shown
        nextExample = 0
        if (settings.practiceCue == KanjiPageSettings.CUE_BOTH) return bothCue(item)
        // The words with it are for the button
        showExamples()
        val word = item.words.firstOrNull()
        if (settings.practiceCue == KanjiPageSettings.CUE_KANJI) return kanjiCue(item)
        if (word != null) return wordCue(item, word, "")
        lookup.wordsWith(item.character, 1) { words ->
            if (showing != shown) return@wordsWith
            val (common, reading) = words.firstOrNull() ?: return@wordsWith kanjiCue(item)
            wordCue(item, common, reading)
        }
    }

    private fun wordCue(item: PracticeItem, word: String, reading: String) {
        val showing = shown
        cueWord = word
        showExamples()
        cue.text = blanked(word, item.character)
        cueDetail.text = reading
        lookup.lookUpWord(word, reading) { outcome ->
            if (showing != shown) return@lookUpWord
            val brief = (outcome as? LookupOutcome.Found)?.brief
            val read = brief?.reading?.takeIf { it.isNotEmpty() && it != word } ?: reading
            val meanings = brief?.meanings.orEmpty().take(MEANINGS).joinToString("; ") { it.text }
            cueDetail.text = listOf(read, meanings).filter { it.isNotEmpty() }.joinToString("\n")
            cueStrokes()
        }
    }

    /** The kanji's meanings, where a kanji dictionary has them, and the commonest words with it left out */
    private fun bothCue(item: PracticeItem) {
        val showing = shown
        cue.text = BLANK
        lookup.kanjiBrief(item.character) { brief ->
            if (showing != shown || brief.meanings.isEmpty()) return@kanjiBrief
            cue.textSize = MEANINGS_SIZE
            cue.text = brief.meanings.take(MEANINGS + 1).joinToString(", ")
        }
        moreExamples(EXAMPLES)
    }

    /** The next [count] words with the current kanji, under those shown */
    private fun moreExamples(count: Int) {
        val item = run?.current ?: return
        val from = nextExample ?: return
        val showing = shown
        moreWordsButton.isEnabled = false
        lookup.exampleWords(item.character, from, count) { words, next ->
            if (showing != shown) return@exampleWords
            moreWordsButton.isEnabled = true
            nextExample = next
            examples += words
            // No dictionary has one: yours, as Anki has them
            if (from == 0 && words.isEmpty()) examples += item.words.take(count).map { DictionaryLookup.ExampleWord(it, "", "") }
            showExamples()
            // Those asked for into sight, where they don't all fit
            if (from > 0) cueScroll.post { cueScroll.smoothScrollTo(0, cueScroll.getChildAt(0).height) }
        }
    }

    /** [examples], a line each (勉強 べんきょう study, as ○強 until 勉 is written), and the button for more while there are some */
    private fun showExamples() {
        val item = run?.current
        // The cue's own word isn't shown twice
        val words = examples.filter { it.word != cueWord && it.word != item?.character }
        exampleLines.removeAllViews()
        if (item != null) {
            for (w in words) {
                exampleLines.addView(text(16f, secondary).apply {
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                    text = exampleLine(w, item.character)
                })
            }
        }
        moreWordsButton.setText(if (words.isEmpty()) R.string.practice_words else R.string.practice_more_words)
        moreWordsButton.visibility = if (nextExample == null) View.GONE else View.VISIBLE
    }

    /** [word] on a line: the [kanji] in the accent colour, and its part of the reading in it too, in bold */
    private fun exampleLine(word: DictionaryLookup.ExampleWord, kanji: String): CharSequence {
        val left = if (revealed) kanji else BLANK
        val written = if (revealed) word.word else blanked(word.word, kanji)
        val line = SpannableStringBuilder(written)
        line.setSpan(ForegroundColorSpan(primary), 0, line.length, Spannable.SPAN_EXCLUSIVE_EXCLUSIVE)
        var at = written.indexOf(left)
        while (at >= 0) {
            line.setSpan(ForegroundColorSpan(accent), at, at + left.length, Spannable.SPAN_EXCLUSIVE_EXCLUSIVE)
            at = written.indexOf(left, at + left.length)
        }
        if (word.reading.isNotEmpty()) {
            val from = line.append("  ").length
            line.append(word.reading)
            for (part in word.read) {
                for (span in listOf(ForegroundColorSpan(accent), StyleSpan(Typeface.BOLD))) {
                    line.setSpan(span, from + part.first, from + part.last + 1, Spannable.SPAN_EXCLUSIVE_EXCLUSIVE)
                }
            }
        }
        if (word.means.isNotEmpty()) line.append("  ").append(word.means)
        return line
    }

    private fun kanjiCue(item: PracticeItem) {
        val showing = shown
        cue.text = BLANK
        lookup.kanjiBrief(item.character) { brief ->
            if (showing != shown) return@kanjiBrief
            val lines = mutableListOf<String>()
            if (brief.meanings.isNotEmpty()) lines += brief.meanings.take(MEANINGS + 1).joinToString(", ")
            val readings = listOfNotNull(
                brief.on.takeIf { it.isNotEmpty() }?.let { activity.getString(R.string.practice_on, it.joinToString("・")) },
                brief.kun.takeIf { it.isNotEmpty() }?.let { activity.getString(R.string.practice_kun, it.joinToString("・")) },
            )
            if (readings.isNotEmpty()) lines += readings.joinToString(" · ")
            if (lines.isEmpty()) lines += activity.getString(R.string.practice_no_kanji_dictionary)
            cueDetail.text = lines.joinToString("\n")
            cueStrokes()
        }
    }

    /** The cue's last line: how many strokes, once known */
    private fun cueStrokes() {
        if (total == 0 || kanaRun) return
        val line = activity.getString(if (total == 1) R.string.practice_stroke else R.string.practice_strokes, total)
        val text = cueDetail.text.toString()
        if (!text.endsWith(line)) cueDetail.text = if (text.isEmpty()) line else "$text\n$line"
    }

    private fun kanaCue(item: PracticeItem) {
        val table = kana
        val katakana = item.character.first() in '゠'..'ヿ'
        val script = activity.getString(if (katakana) R.string.practice_in_katakana else R.string.practice_in_hiragana)
        val note = item.note?.let { " · $it" }.orEmpty()
        when (settings.kanaCue) {
            KanjiPageSettings.CUE_OTHER -> {
                cue.text = table?.other?.get(item.character) ?: item.character
                cueDetail.text = script
            }
            KanjiPageSettings.CUE_SOUND -> {
                cue.text = "🔊"
                cueDetail.text = activity.getString(R.string.practice_what_you_hear, script)
                spoken = item.character
                speakButton.visibility = View.VISIBLE
                speakCue()
            }
            else -> {
                cue.text = table?.romaji?.get(item.character) ?: "?"
                cueDetail.text = script + note
            }
        }
    }

    private fun speakCue() {
        spoken?.let { lookup.speak(it) {} }
    }

    /** A stroke lifted: kept to check at the end in Recall, else checked now (after any being checked) */
    private fun stroked(points: FloatArray) {
        if (points.size < 2) return
        if (help == KanjiPageSettings.RECALL) {
            pad.add(points)
            pad.marked = emptyMap()
            pad.meant = emptyList()
            feedback.text = ""
            if (total > 0 && pad.strokes.size >= total) checkAll()
            return
        }
        waiting += points
        if (!checking) checkNext()
    }

    private fun checkNext() {
        val item = run?.current ?: return
        val points = waiting.removeFirstOrNull() ?: return
        checking = true
        val showing = shown
        val check = checks
        val strokes = pad.strokes + listOf(points)
        val (w, h) = pad.width.toFloat() to pad.height.toFloat()
        background({ RustSetup.practiceStroke(strokes, w, h, item.character) }) { checked ->
            if (showing != shown || check != checks) return@background
            checking = false
            if (checked == null) return@background
            if (checked.verdict == "right") {
                pad.add(points)
                pad.wrong = null
                pad.meant = hintedAfter(checked.stroke)
                feedback.text = activity.getString(R.string.practice_stroke_right, checked.stroke + 1, checked.total)
                feedback.setTextColor(accent)
                if (help == KanjiPageSettings.TRACE) pad.nextStart = checked.stroke + 1
                if (checked.done) return@background finish()
                checkNext()
            } else {
                // Strokes written after a wrong one are dropped: it's to be written again
                waiting.clear()
                if (checked.verdict == "extra") return@background
                attempt.mistake(checked.verdict)
                val number = pad.strokes.size + 1
                // The strokes before it leave no room either: all of it again
                val again = checked.verdict == "room" && checked.stroke == 0
                if (again) clearWriting()
                val order = checked.verdict == "order"
                pad.wrong = points to if (order) PracticePad.Fault.ORDER else PracticePad.Fault.WRONG
                pad.meant = listOf(checked.meant to checked.stroke) + hintedAfter(checked.stroke)
                feedback.setTextColor(if (order) SLIPPED else WRONG)
                feedback.text = when (checked.verdict) {
                    "room" -> activity.getString(if (again) R.string.practice_no_room_again else R.string.practice_no_room, number, sideName(checked.side))
                    "direction" -> activity.getString(R.string.practice_wrong_direction, checked.stroke + 1)
                    "order" -> activity.getString(R.string.practice_wrong_order, checked.asStroke + 1, checked.stroke + 1)
                    else -> activity.getString(R.string.practice_wrong_shape, checked.stroke + 1)
                }
            }
        }
    }

    /** The strokes a hint shows that come after the [stroke]th: they stay until they're written */
    private fun hintedAfter(stroke: Int) = pad.meant.filter { (_, number) -> number > stroke }

    /** The strokes lifted but not checked yet, dropped */
    private fun dropUnchecked() {
        waiting.clear()
        checking = false
        checks++
    }

    /** Recall: everything written checked at once, which ends the character */
    private fun checkAll() {
        val item = run?.current ?: return
        if (pad.strokes.isEmpty()) return
        val showing = shown
        val strokes = pad.strokes
        val (w, h) = pad.width.toFloat() to pad.height.toFloat()
        pad.writable = false
        background({ RustSetup.practiceCheck(strokes, w, h, item.character) }) { checked ->
            if (showing != shown) return@background
            if (checked == null) {
                pad.writable = true
                return@background
            }
            checked.mistakes.forEach { attempt.mistake(it.kind) }
            pad.marked = checked.mistakes.filter { it.kind != "missing" }.groupBy({ it.written }, { it.kind })
                .mapValues { (_, kinds) -> if (kinds.all { it == "order" }) PracticePad.Fault.ORDER else PracticePad.Fault.WRONG }
            pad.meant = checked.mistakes.filter { it.kind != "extra" && it.stroke >= 0 }.mapNotNull { m -> checked.strokes.getOrNull(m.stroke)?.let { it to m.stroke } }
            feedback.setTextColor(
                when {
                    checked.mistakes.isEmpty() -> accent
                    checked.mistakes.all { it.kind == "order" } -> SLIPPED
                    else -> WRONG
                },
            )
            feedback.text = if (checked.mistakes.isEmpty()) {
                activity.getString(R.string.handwriting_right)
            } else {
                checked.mistakes.joinToString(" · ") { m ->
                    when (m.kind) {
                        "order" -> activity.getString(R.string.handwriting_mistake_order, m.written + 1, m.stroke + 1)
                        "direction" -> activity.getString(R.string.handwriting_mistake_direction, m.written + 1)
                        "extra" -> activity.getString(R.string.handwriting_mistake_extra, m.written + 1)
                        "shape" -> activity.getString(R.string.handwriting_mistake_shape, m.written + 1, m.stroke + 1)
                        else -> activity.getString(R.string.handwriting_mistake_missing, m.stroke + 1)
                    }
                }
            }
            finish()
        }
    }

    /** The next stroke dashed where it goes, and with each tap more the one after it; each counts as a slip */
    private fun hint() {
        val item = run?.current ?: return
        val n = pad.strokes.size
        val showing = shown
        val strokes = pad.strokes
        val (w, h) = pad.width.toFloat() to pad.height.toFloat()
        background({ RustSetup.practiceGuide(strokes, w, h, item.character) }) { guide ->
            if (showing != shown) return@background
            // A stroke was added or taken back meanwhile: the hint is for what's written now
            if (pad.strokes.size != n) return@background hint()
            val next = maxOf(n, (pad.meant.maxOfOrNull { it.second } ?: -1) + 1)
            if (guide == null || next >= guide.strokes.size) return@background
            attempt.hint(next)
            pad.meant = (n..next).map { guide.strokes[it] to it }
        }
    }

    /** The character written stroke by stroke, which misses it: it can be written on after */
    private fun showStrokes() {
        val item = run?.current ?: return
        attempt.shown = true
        val showing = shown
        val strokes = pad.strokes
        val (w, h) = pad.width.toFloat() to pad.height.toFloat()
        background({ RustSetup.practiceGuide(strokes, w, h, item.character) }) { guide ->
            if (showing == shown && guide != null) pad.play(guide.strokes)
        }
    }

    /** The last stroke taken back: one still to be checked, the wrong one shown, else the last kept (the mistakes made stay) */
    private fun undo() {
        if (!pad.writable) return
        when {
            waiting.removeLastOrNull() != null -> return
            checking -> return dropUnchecked()
            pad.wrong != null -> pad.wrong = null
            else -> pad.removeLast()
        }
        pad.meant = emptyList()
        feedback.text = ""
        if (help == KanjiPageSettings.TRACE) pad.nextStart = pad.strokes.size
    }

    /** The strokes written taken off, to start the character again (the mistakes made stay) */
    private fun clearWriting() {
        val guide = pad.guide
        pad.clear()
        pad.writable = true
        if (help == KanjiPageSettings.TRACE) {
            pad.guide = guide
            pad.nextStart = 0
        }
        dropUnchecked()
        undoButton.isEnabled = true
        feedback.text = ""
    }

    /** The character written: how it went, and it shown */
    private fun finish() {
        val run = run ?: return
        val item = run.current ?: return
        pad.writable = false
        undoButton.isEnabled = false
        waiting.clear()
        val outcome = run.finish(attempt)
        updateTally()
        result.setTextColor(color(outcome))
        result.text = when (outcome) {
            Outcome.RIGHT -> activity.getString(R.string.practice_right)
            Outcome.SLIPS -> activity.getString(if (slips() == 1) R.string.practice_slip else R.string.practice_slips, slips())
            Outcome.MISSED -> activity.getString(R.string.practice_missed)
        }
        reveal.text = if (kanaRun) {
            listOfNotNull(item.character, kana?.romaji?.get(item.character)).joinToString(" · ")
        } else {
            listOfNotNull(item.character, (cueWord ?: item.words.firstOrNull())?.takeIf { it != item.character }).joinToString(" · ")
        }
        rightButton.visibility = if (outcome == Outcome.RIGHT) View.GONE else View.VISIBLE
        nextButton.setText(if (run.index + 1 < run.items.size) R.string.practice_next else R.string.practice_how_it_went)
        resultPanel.visibility = View.VISIBLE
        cue.text = cue.text.toString().replace(BLANK, item.character)
        revealed = true
        showExamples()
    }

    private fun slips() = attempt.mistakes.values.sum() + attempt.hints

    private fun wroteItRight() {
        run?.wroteItRight()
        updateTally()
        result.setTextColor(color(Outcome.RIGHT))
        result.text = activity.getString(R.string.practice_right)
        rightButton.visibility = View.GONE
    }

    private fun next() {
        val run = run ?: return
        if (run.next()) showItem() else showSummary()
    }

    private fun previous() {
        if (run?.previous() == true) showItem()
    }

    /** The run stopped: how it went, if anything was written; else back to the form */
    private fun end() {
        val run = run ?: return buildSetup()
        if ((0 until run.items.size).any { run.outcome(it) != null }) showSummary() else {
            this.run = null
            buildSetup()
        }
    }

    // ---- How it went -----------------------------------------------------------------------------

    private fun showSummary() {
        val run = run ?: return buildSetup()
        showScreen(summaryScroll)
        summary.removeAllViews()
        val done = (0 until run.items.size).count { run.outcome(it) != null }
        summary.addView(text(20f, primary).apply { text = activity.getString(R.string.practice_done, done) })
        summary.addView(text(15f, secondary).apply { text = activity.getString(R.string.practice_tally, run.count(Outcome.RIGHT), run.count(Outcome.SLIPS), run.count(Outcome.MISSED)) })
        val grid = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
        run.items.indices.chunked(GRID_COLUMNS).forEach { line ->
            grid.addView(LinearLayout(activity).apply {
                for (i in line) {
                    addView(text(26f, run.outcome(i)?.let(::color) ?: secondary).apply {
                        text = run.items[i].character
                        gravity = Gravity.CENTER
                        if (run.outcome(i) == null) alpha = 0.4f
                    }, LinearLayout.LayoutParams((44 * dp).toInt(), (48 * dp).toInt()))
                }
            })
        }
        summary.addView(grid, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { topMargin = (8 * dp).toInt() })
        val mistakes = run.mistakes
        if (mistakes.isNotEmpty()) {
            summary.addView(text(15f, secondary).apply {
                text = activity.getString(R.string.practice_mistakes, mistakes.joinToString(" · ") { (kind, n) -> "${mistakeName(kind)} $n" })
            }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = (8 * dp).toInt() })
        }
        val missed = run.missed
        if (missed.isNotEmpty()) {
            summary.addView(Button(activity).apply {
                isAllCaps = false
                text = activity.getString(R.string.practice_missed_again, missed.size)
                setOnClickListener { startRun(PracticeRun(missed), !kanaRun) }
            }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = (16 * dp).toInt() })
        }
        summary.addView(Button(activity).apply {
            isAllCaps = false
            setText(R.string.practice_same_again)
            setOnClickListener { startRun(PracticeRun(run.items), !kanaRun) }
        }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        summary.addView(Button(activity).apply {
            isAllCaps = false
            setText(R.string.practice_another_set)
            setOnClickListener {
                this@PracticePage.run = null
                buildSetup()
            }
        }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
    }

    private fun mistakeName(kind: String) = activity.getString(
        when (kind) {
            "order" -> R.string.practice_mistake_order
            "direction" -> R.string.practice_mistake_direction
            "room" -> R.string.practice_mistake_room
            "missing" -> R.string.practice_mistake_missing
            "extra" -> R.string.practice_mistake_extra
            else -> R.string.practice_mistake_shape
        },
    )

    private fun sideName(side: String?) = activity.getString(
        when (side) {
            "left" -> R.string.practice_room_left
            "top" -> R.string.practice_room_top
            "bottom" -> R.string.practice_room_bottom
            else -> R.string.practice_room_right
        },
    )

    private fun color(outcome: Outcome) = when (outcome) {
        Outcome.RIGHT -> accent
        Outcome.SLIPS -> SLIPPED
        Outcome.MISSED -> WRONG
    }

    // ---- Widgets ---------------------------------------------------------------------------------

    private fun text(size: Float, color: Int) = TextView(activity).apply {
        textSize = size
        setTextColor(color)
    }

    private fun button(label: Int, onClick: () -> Unit) = Button(activity, null, android.R.attr.borderlessButtonStyle).apply {
        setText(label)
        isAllCaps = false
        minWidth = 0
        minimumWidth = (48 * dp).toInt()
        setOnClickListener { onClick() }
    }

    private fun label(title: Int) {
        setup.addView(text(13f, secondary).apply {
            setText(title)
            setPadding(0, (12 * dp).toInt(), 0, (4 * dp).toInt())
        })
    }

    /** A labelled row of [options] (value and label, or the value itself for 0), one of them [selected] */
    private fun row(title: Int, options: List<Pair<String, Int>>, selected: String, onPick: (String) -> Unit) {
        label(title)
        chips(options.map { (value, label) -> if (label == 0) value else activity.getString(label) }, options.map { it.first == selected }) { onPick(options[it].first) }
    }

    /** Chips to tap, each [on] or not, in [colors] where given, as many to a line as fit */
    private fun chips(labels: List<String>, on: List<Boolean>, colors: List<Int>? = null, onTap: (Int) -> Unit) {
        setup.addView(FlowLayout(activity, (6 * dp).toInt()).apply {
            labels.indices.forEach { i -> addView(chip(labels[i], on[i], colors?.getOrNull(i)) { onTap(i) }) }
        }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
    }

    private fun chip(label: String, on: Boolean, color: Int?, onTap: () -> Unit) = TextView(activity).apply {
        text = label
        textSize = 15f
        isSingleLine = true
        val c = color?.let { it or 0xFF000000.toInt() } ?: accent
        setTextColor(if (on) c else secondary)
        isSelected = on
        setPadding((12 * dp).toInt(), (6 * dp).toInt(), (12 * dp).toInt(), (6 * dp).toInt())
        background = GradientDrawable().apply {
            cornerRadius = 16 * dp
            setStroke((1 * dp).toInt().coerceAtLeast(1), if (on) c else (secondary and 0xFFFFFF) or 0x60000000)
            setColor(if (on) (c and 0xFFFFFF) or 0x1F000000 else Color.TRANSPARENT)
        }
        setOnClickListener { onTap() }
    }

    private fun <T> background(work: () -> T, done: (T) -> Unit) {
        if (closed) return
        worker.execute {
            val value = runCatching(work)
            activity.runOnUiThread {
                if (closed || activity.isDestroyed) return@runOnUiThread
                value.onSuccess(done).onFailure { setStatus.text = it.message ?: it.javaClass.simpleName }
            }
        }
    }

    private fun themeColor(attr: Int): Int {
        val attrs = activity.obtainStyledAttributes(intArrayOf(attr))
        try {
            return attrs.getColor(0, Color.GRAY)
        } finally {
            attrs.recycle()
        }
    }

    companion object {
        /** The box's height, of the screen's */
        const val PAD_OF_SCREEN = 0.42f

        /** How many meanings a cue shows */
        const val MEANINGS = 3

        /** How many words with a kanji its cue starts with, and how many more a tap shows */
        const val EXAMPLES = 3
        const val MORE_EXAMPLES = 5

        /** The cue's size: a word's or a kana's, and a kanji's meanings' */
        const val CUE_SIZE = 30f
        const val MEANINGS_SIZE = 22f

        /** What a character left out of its cue is shown as */
        const val BLANK = "○"

        const val GRID_COLUMNS = 7

        /** What's wrong, and what slipped */
        const val WRONG = 0xFFE53935.toInt()
        const val SLIPPED = 0xFFFB8C00.toInt()

        /** [word] with each [kanji] in it left out, as ○ */
        fun blanked(word: String, kanji: String): String = word.replace(kanji, BLANK)

        /** The kanji of [text], in order, each once (not 々, which repeats the one before) */
        fun kanjiOf(text: String): List<String> = text.codePoints().toArray()
            .filter { it != '々'.code && Character.UnicodeScript.of(it) == Character.UnicodeScript.HAN && Character.isLetter(it) }
            .map { String(Character.toChars(it)) }
            .distinct()
    }
}
