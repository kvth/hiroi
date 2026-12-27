package io.github.kvth.hiroi.dictionary

import android.content.Context
import android.graphics.Typeface
import android.util.AttributeSet
import android.view.View
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import io.github.kvth.hiroi.R

/**
 * [DictionaryImports]' files and updates, each with its progress, how it went, or, where its dictionary is
 * already here, whether to replace it. The activity tells it when to [show] them again.
 */
class ImportList(context: Context, attributes: AttributeSet?) : LinearLayout(context, attributes) {
    private class Row(val status: TextView, val bar: ProgressBar)

    private val rows = HashMap<DictionaryImports.Item, Row>()
    private val density = resources.displayMetrics.density

    init {
        orientation = VERTICAL
    }

    /** All of them again: one's state changed, or some came or went */
    fun show() {
        removeAllViews()
        rows.clear()
        val items = DictionaryImports.items
        visibility = if (items.isEmpty()) View.GONE else View.VISIBLE
        val asking = DictionaryImports.asking
        if (asking.size > 1) {
            addView(buttons(
                R.string.import_replace_all to { asking.forEach { DictionaryImports.replace(context, it) } },
                R.string.import_skip_all to { asking.forEach { DictionaryImports.skip(context, it) } },
            ))
        }
        for (item in items) addView(row(item))
    }

    /** How far [item] is */
    fun showProgress(item: DictionaryImports.Item) {
        val row = rows[item] ?: return
        row.status.text = item.text
        val permille = item.permille
        row.bar.isIndeterminate = permille == null
        if (permille != null) row.bar.setProgress(permille, true)
    }

    private fun row(item: DictionaryImports.Item) = LinearLayout(context).apply {
        orientation = VERTICAL
        val pad = (12 * density).toInt()
        setPadding(pad, pad * 2 / 3, pad, pad * 2 / 3)
        setBackgroundResource(R.drawable.status_card)
        layoutParams = LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply { topMargin = (6 * density).toInt() }
        addView(TextView(context).apply {
            text = item.name
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(themeColor(android.R.attr.textColorPrimary))
        })
        val status = TextView(context).apply {
            if (item.state == DictionaryImports.State.FAILED) setTextColor(themeColor(android.R.attr.colorError))
            // Screen readers say how it went, not each step on the way
            if (item.finished || item.state == DictionaryImports.State.ASKING) accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
            text = item.text
        }
        addView(status)
        val bar = ProgressBar(context, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 1000
            visibility = if (item.state == DictionaryImports.State.RUNNING) View.VISIBLE else View.GONE
        }
        addView(bar, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        rows[item] = Row(status, bar)
        showProgress(item)
        if (item.state == DictionaryImports.State.ASKING) {
            addView(buttons(
                R.string.import_replace to { DictionaryImports.replace(context, item) },
                R.string.import_skip to { DictionaryImports.skip(context, item) },
            ))
        }
    }

    private fun buttons(vararg buttons: Pair<Int, () -> Unit>) = LinearLayout(context).apply {
        for ((label, act) in buttons) addView(Button(context).apply {
            setText(label)
            setOnClickListener { act() }
        })
    }

    private fun themeColor(attribute: Int) = context.obtainStyledAttributes(intArrayOf(attribute)).run { getColor(0, 0).also { recycle() } }
}
