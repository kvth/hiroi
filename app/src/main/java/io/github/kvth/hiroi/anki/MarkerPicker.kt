package io.github.kvth.hiroi.anki

import android.app.Activity
import android.app.AlertDialog
import android.graphics.Typeface
import android.text.Editable
import android.text.Html
import android.text.InputType
import android.text.TextWatcher
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.BaseAdapter
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.TextView
import io.github.kvth.hiroi.R
import io.github.kvth.hiroi.RustSetup
import java.util.concurrent.Executors

/**
 * Each marker filled in for the test word (templates_test_word_default), to show what it gives:
 * loaded once in the background, the first time it's asked for. Media, translations and example
 * sentences aren't, as they'd be fetched or are only added with a real card.
 */
class MarkerSamples(private val activity: Activity, private val anki: AnkiSettings, private val markers: List<String>) {
    /** The word the samples are for; null until they're in or if there's no entry */
    var word: String? = null
        private set
    var values: Map<String, String> = emptyMap()
        private set
    private var state = 0 // 0 not asked for, 1 loading, 2 in
    private val waiting = ArrayList<() -> Unit>()

    val loaded get() = state == 2

    /** Runs [then] on the main thread once the samples are in */
    fun whenLoaded(then: () -> Unit) {
        if (state == 2) return then()
        waiting += then
        if (state == 1) return
        state = 1
        val text = activity.getString(R.string.templates_test_word_default)
        val sampled = markers.filter(::sampled)
        val executor = Executors.newSingleThreadExecutor()
        executor.execute {
            val result = runCatching { FieldPreview.fill(activity, text, sampled.associateWith { "{$it}" }, anki.fieldTemplates) }.getOrNull()
            activity.runOnUiThread {
                word = result?.word
                values = result?.fields.orEmpty().mapValues { (_, html) -> plain(html) }.filterValues { it.isNotEmpty() }
                state = 2
                waiting.toList().also { waiting.clear() }.forEach { it() }
            }
            executor.shutdown()
        }
    }

    private val groups by lazy { RustSetup.catalog(markers, emptyList()) }

    private fun sampled(marker: String) = groups.group(marker) !in setOf(RustSetup.Catalog.PICTURES, RustSetup.Catalog.EXAMPLES) &&
        marker !in setOf("audio", "sentence-translation", "clipboard-text")

    companion object {
        private val RUBY_TEXT = Regex("<(rt|rp)[^>]*>.*?</\\1>", RegexOption.DOT_MATCHES_ALL)
        private val ELEMENT_END = Regex("</(span|li|div|td|th|p|ol|ul)>|<br\\s*/?>", RegexOption.IGNORE_CASE)

        /** A field's HTML as one line of text, cut short: furigana left out, and tags, lines and list items apart */
        fun plain(html: String, max: Int = 120): String {
            val spaced = html.replace(RUBY_TEXT, "").replace(ELEMENT_END, "$0 ")
            val text = Html.fromHtml(spaced, Html.FROM_HTML_MODE_COMPACT).toString().replace(Regex("\\s+"), " ").trim()
            return if (text.length > max) text.take(max).trimEnd() + "…" else text
        }
    }
}

/**
 * The marker menu of a field: a search box over the markers' names and what they do, the ones the
 * field's name suggests first, then the others by group, each with what it gives for the test word.
 */
object MarkerPicker {
    fun show(activity: Activity, fieldName: String, markers: List<String>, samples: MarkerSamples, pick: (String) -> Unit) {
        val density = activity.resources.displayMetrics.density
        fun px(dp: Int) = (dp * density).toInt()
        val accent = activity.obtainStyledAttributes(intArrayOf(android.R.attr.colorAccent)).run { getColor(0, 0).also { recycle() } }
        val groupNames = activity.resources.getStringArray(R.array.cards_marker_groups)
        // The Rust core's catalog of markers: their groups, what they are, what the field's name suggests
        val catalog = RustSetup.catalog(markers, listOf(fieldName))
        val suggested = catalog.suggestions[fieldName].orEmpty()
        val sections: List<Pair<String, List<String>>> =
            listOf(activity.getString(R.string.cards_marker_for_field, fieldName) to suggested) +
                (0 until RustSetup.Catalog.GROUPS).map { group -> groupNames[group] to markers.filter { catalog.group(it) == group && it !in suggested } }

        val adapter = object : BaseAdapter() {
            // Section titles (String) and markers (MarkerRow), of those the search matches
            var items: List<Any> = emptyList()

            fun filter(query: String) {
                val q = query.trim().removePrefix("{").removeSuffix("}")
                items = sections.flatMap { (title, list) ->
                    val matching = list.filter { it.contains(q, ignoreCase = true) || catalog.descriptions[it]?.contains(q, ignoreCase = true) == true }
                    if (matching.isEmpty()) emptyList() else listOf<Any>(title) + matching.map(::MarkerRow)
                }
                notifyDataSetChanged()
            }

            override fun getCount() = items.size
            override fun getItem(position: Int) = items[position]
            override fun getItemId(position: Int) = position.toLong()
            override fun getViewTypeCount() = 2
            override fun getItemViewType(position: Int) = if (items[position] is String) 0 else 1
            override fun isEnabled(position: Int) = items[position] is MarkerRow
            override fun areAllItemsEnabled() = false

            override fun getView(position: Int, convertView: View?, parent: ViewGroup): View {
                val item = items[position]
                if (item is String) {
                    return (convertView as? TextView ?: TextView(activity).apply {
                        setTextColor(accent)
                        textSize = 14f
                        isAllCaps = true
                        setPadding(px(20), px(16), px(20), px(4))
                    }).apply { text = item }
                }
                val marker = (item as MarkerRow).marker
                val row = convertView as? LinearLayout ?: LinearLayout(activity).apply {
                    orientation = LinearLayout.VERTICAL
                    setPadding(px(20), px(8), px(20), px(8))
                    addView(TextView(activity).apply {
                        typeface = Typeface.MONOSPACE
                        textSize = 15f
                    })
                    addView(TextView(activity).apply { textSize = 13f })
                    addView(TextView(activity).apply {
                        textSize = 13f
                        setTypeface(typeface, Typeface.ITALIC)
                        maxLines = 2
                    })
                }
                (row.getChildAt(0) as TextView).text = "{$marker}"
                (row.getChildAt(1) as TextView).apply {
                    text = catalog.descriptions[marker]
                    visibility = if (text.isNullOrEmpty()) View.GONE else View.VISIBLE
                }
                (row.getChildAt(2) as TextView).apply {
                    text = samples.values[marker]?.let { "→ $it" }
                    visibility = if (text.isNullOrEmpty()) View.GONE else View.VISIBLE
                }
                return row
            }
        }
        adapter.filter("")

        var dialog: AlertDialog? = null
        val list = ListView(activity).apply {
            this.adapter = adapter
            divider = null
            setOnItemClickListener { _, _, position, _ ->
                val row = adapter.getItem(position) as? MarkerRow ?: return@setOnItemClickListener
                pick(row.marker)
                dialog?.dismiss()
            }
        }
        val empty = TextView(activity).apply {
            setText(R.string.cards_marker_none)
            setPadding(px(20), px(16), px(20), px(16))
            visibility = View.GONE
        }
        list.emptyView = empty
        val status = TextView(activity).apply {
            textSize = 12f
            setPadding(px(20), px(4), px(20), 0)
        }
        fun showStatus() {
            status.text = when {
                !samples.loaded -> activity.getString(R.string.cards_marker_samples_loading)
                samples.word != null -> activity.getString(R.string.cards_marker_samples, samples.word)
                else -> null
            }
            status.visibility = if (status.text.isNullOrEmpty()) View.GONE else View.VISIBLE
        }
        showStatus()
        samples.whenLoaded {
            showStatus()
            adapter.notifyDataSetChanged()
        }
        val search = EditText(activity).apply {
            setHint(R.string.cards_marker_search)
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_FILTER
            isSingleLine = true
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
                override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
                override fun afterTextChanged(s: Editable) {
                    adapter.filter(s.toString())
                    list.setSelection(0)
                }
            })
        }
        val content = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            addView(search, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
                marginStart = px(20)
                marginEnd = px(20)
            })
            addView(status, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(empty, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            // A fixed height, so the dialog doesn't jump as the search narrows the list
            addView(list, LinearLayout.LayoutParams(MATCH_PARENT, (activity.resources.displayMetrics.heightPixels * 0.55f).toInt()))
        }
        dialog = AlertDialog.Builder(activity)
            .setTitle(R.string.cards_marker_menu)
            .setView(content)
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /** A marker in the list (its own type, as section titles are strings too) */
    private class MarkerRow(val marker: String)
}
