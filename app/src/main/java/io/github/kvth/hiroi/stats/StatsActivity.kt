package io.github.kvth.hiroi.stats

import android.app.AlertDialog
import android.content.Intent
import android.graphics.Typeface
import android.os.Bundle
import android.text.format.DateUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.Button
import android.widget.CheckBox
import android.widget.LinearLayout
import android.widget.RadioButton
import android.widget.RadioGroup
import android.widget.ScrollView
import android.widget.TextView
import io.github.kvth.hiroi.R
import io.github.kvth.hiroi.SearchActivity
import io.github.kvth.hiroi.SubpageActivity
import io.github.kvth.hiroi.marks.KnownWords
import io.github.kvth.hiroi.settings.Profiles
import java.util.concurrent.Executors

/**
 * What the lookup history ([RustHistory]) has: lookups, words and cards added today, in the
 * last 7 and 30 days and in all; then the words, most looked up (or last looked up) first, with
 * whether they're in Anki, optionally only those that aren't. Tapping one searches it.
 */
class StatsActivity : SubpageActivity() {

    private val worker = Executors.newSingleThreadExecutor()
    private val dp by lazy { resources.displayMetrics.density }

    private lateinit var periods: LinearLayout
    private lateinit var list: LinearLayout
    private lateinit var empty: TextView
    private lateinit var more: Button

    /** Each word with whether it's in Anki (null: Anki's words were never synced), most looked up first */
    private var words: List<Pair<WordStats, Boolean?>> = emptyList()
    private var notInAnki = false
    private var latestFirst = false
    private var showAll = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val pad = (24 * dp).toInt()
        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, pad / 2, pad, pad)
        }
        content.addView(TextView(this).apply { setText(R.string.stats_hint) })
        periods = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(0, pad / 2, 0, 0)
        }
        content.addView(periods)

        content.addView(TextView(this).apply {
            setText(R.string.stats_words_title)
            setTextAppearance(android.R.style.TextAppearance_DeviceDefault_Medium)
            setPadding(0, pad, 0, 0)
        })
        val order = RadioGroup(this).apply { orientation = RadioGroup.HORIZONTAL }
        for ((latest, label) in listOf(false to R.string.stats_most, true to R.string.stats_latest)) {
            order.addView(RadioButton(this).apply {
                id = View.generateViewId()
                setText(label)
                isChecked = latestFirst == latest
                setOnCheckedChangeListener { _, checked ->
                    if (!checked) return@setOnCheckedChangeListener
                    latestFirst = latest
                    render()
                }
            })
        }
        content.addView(order)
        content.addView(CheckBox(this).apply {
            setText(R.string.stats_not_in_anki)
            setOnCheckedChangeListener { _, checked ->
                notInAnki = checked
                render()
            }
        })
        empty = TextView(this).apply {
            setText(R.string.stats_none)
            setPadding(0, pad / 2, 0, 0)
        }
        content.addView(empty)
        list = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        content.addView(list)
        more = Button(this, null, android.R.attr.borderlessButtonStyle).apply {
            setOnClickListener {
                showAll = true
                render()
            }
        }
        content.addView(more, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
        content.addView(Button(this).apply {
            setText(R.string.stats_clear)
            isAllCaps = false
            setOnClickListener { confirmClear() }
        }, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { topMargin = pad })
        setContentView(ScrollView(this).apply {
            fitsSystemWindows = true
            addView(content)
        })
    }

    override fun onResume() {
        super.onResume()
        // Lookups and syncs since it was last shown
        reload()
    }

    override fun onDestroy() {
        worker.shutdownNow()
        super.onDestroy()
    }

    private fun reload() {
        worker.execute {
            val periodStats = listOf(
                R.string.stats_today to RustHistory.period(this, 1),
                R.string.stats_week to RustHistory.period(this, 7),
                R.string.stats_month to RustHistory.period(this, 30),
                R.string.stats_all to RustHistory.period(this, null),
            )
            // Whether a word is in Anki is the settings pages' profile's say (each has its own Anki)
            val profile = Profiles(this).edited
            val synced = KnownWords.syncInfo(this, profile) != null
            val all = RustHistory.words(this)
            val inAnki = if (synced) KnownWords.inAnki(this, all.map { it.word }, profile) else null
            val found = all.mapIndexed { i, stats -> stats to inAnki?.get(i) }
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                showPeriods(periodStats)
                words = found
                render()
            }
        }
    }

    /** A table: a line per period with its lookups, words and cards */
    private fun showPeriods(stats: List<Pair<Int, PeriodStats>>) {
        periods.removeAllViews()
        fun line(label: String, vararg values: String, bold: Boolean = false) {
            val row = LinearLayout(this).apply { setPadding(0, (2 * dp).toInt(), 0, (2 * dp).toInt()) }
            row.addView(TextView(this).apply {
                text = label
                if (bold) setTypeface(typeface, Typeface.BOLD)
            }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1.6f))
            for (value in values) {
                row.addView(TextView(this).apply {
                    text = value
                    gravity = Gravity.END
                    if (bold) setTypeface(typeface, Typeface.BOLD)
                }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            }
            periods.addView(row, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }
        line("", getString(R.string.stats_lookups), getString(R.string.stats_words), getString(R.string.stats_cards), bold = true)
        for ((label, period) in stats) line(getString(label), period.lookups.toString(), period.words.toString(), period.cards.toString())
    }

    private fun render() {
        list.removeAllViews()
        var shown = words.filter { (stats, inAnki) -> !notInAnki || (stats.cards == 0 && inAnki != true) }
        if (latestFirst) shown = shown.sortedByDescending { it.first.last }
        empty.visibility = if (shown.isEmpty()) View.VISIBLE else View.GONE
        for ((stats, inAnki) in if (showAll) shown else shown.take(SHOWN)) list.addView(row(stats, inAnki))
        more.visibility = if (!showAll && shown.size > SHOWN) View.VISIBLE else View.GONE
        more.text = getString(R.string.stats_show_all, shown.size)
    }

    /** A word with its reading, then how often and when it was last looked up and whether it's in Anki */
    private fun row(stats: WordStats, inAnki: Boolean?): View = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        val pad = (8 * dp).toInt()
        setPadding(0, pad, 0, pad)
        addView(TextView(context).apply {
            text = if (stats.reading.isEmpty() || stats.reading == stats.word) stats.word else "${stats.word}【${stats.reading}】"
            textSize = 20f
        })
        val parts = mutableListOf(
            resources.getQuantityString(R.plurals.stats_word_lookups, stats.lookups, stats.lookups),
        )
        if (stats.lookups > 0) parts += getString(R.string.stats_word_last, DateUtils.getRelativeTimeSpanString(stats.last))
        when {
            stats.cards > 0 -> parts += resources.getQuantityString(R.plurals.stats_word_cards, stats.cards, stats.cards)
            inAnki == true -> parts += getString(R.string.anki_in_deck)
            inAnki == false -> parts += getString(R.string.stats_word_not_in_anki)
        }
        addView(TextView(context).apply {
            text = parts.joinToString(" · ")
            textSize = 13f
            alpha = 0.75f
        })
        isClickable = true
        isFocusable = true
        setBackgroundResource(android.R.drawable.list_selector_background)
        setOnClickListener {
            startActivity(Intent(this@StatsActivity, SearchActivity::class.java).putExtra(SearchActivity.EXTRA_QUERY, stats.word))
        }
    }

    private fun confirmClear() {
        AlertDialog.Builder(this)
            .setMessage(R.string.stats_clear_confirm)
            .setPositiveButton(R.string.stats_clear) { _, _ -> worker.execute { RustHistory.clear(this); runOnUiThread { if (!isDestroyed) reload() } } }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    private companion object {
        /** Words listed until "Show all" */
        const val SHOWN = 100
    }
}
