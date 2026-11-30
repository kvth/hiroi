package io.github.kvth.hiroi.settings

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.graphics.drawable.Drawable
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.BaseAdapter
import android.widget.CheckBox
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.TextView
import io.github.kvth.hiroi.R
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * Asks which apps to tick, each with its icon and name, and a search box over names and package
 * names. The ones ticked come first, then those Hiroi was opened over lately ([RecentApps]), which
 * may have no launcher icon (the system's notifications), then every app with one. [note] is a
 * line under an app's name, such as the profile it's in now; [done] gets the apps ticked.
 */
object AppPicker {
    private class App(val packageName: String, val label: String, val note: String?)

    fun show(activity: Activity, title: String, chosen: Set<String>, note: (String) -> String? = { null }, done: (Set<String>) -> Unit) {
        val background = Executors.newSingleThreadExecutor()
        background.execute {
            val pm = activity.packageManager
            fun app(packageName: String) = App(
                packageName,
                runCatching { pm.getApplicationLabel(pm.getApplicationInfo(packageName, 0)).toString() }.getOrDefault(packageName),
                note(packageName),
            )
            val recent = RecentApps(activity).list().filter { it != activity.packageName }
            @Suppress("DEPRECATION")
            val launchable = pm.queryIntentActivities(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), 0)
                .map { it.activityInfo.packageName }
                .filter { it != activity.packageName }
            val sections = listOf(
                R.string.app_picker_chosen to chosen.map(::app).sortedBy { it.label.lowercase() },
                R.string.app_picker_recent to (recent - chosen).map(::app),
                R.string.app_picker_all to (launchable.distinct() - chosen - recent.toSet()).map(::app).sortedBy { it.label.lowercase() },
            ).filter { it.second.isNotEmpty() }
            activity.runOnUiThread {
                if (activity.isDestroyed) background.shutdown() else show(activity, title, chosen, sections, background, done)
            }
        }
    }

    private fun show(
        activity: Activity,
        title: String,
        chosen: Set<String>,
        sections: List<Pair<Int, List<App>>>,
        background: ExecutorService,
        done: (Set<String>) -> Unit,
    ) {
        val density = activity.resources.displayMetrics.density
        fun px(dp: Int) = (dp * density).toInt()
        val ticked = LinkedHashSet(chosen)
        val icons = HashMap<String, Drawable?>()
        val main = Handler(Looper.getMainLooper())
        val accent = activity.obtainStyledAttributes(intArrayOf(android.R.attr.colorAccent)).run { getColor(0, 0).also { recycle() } }

        val adapter = object : BaseAdapter() {
            // Section titles (Int) and apps, of those the search matches
            var items: List<Any> = emptyList()

            fun filter(query: String) {
                val q = query.trim()
                items = sections.flatMap { (header, apps) ->
                    val matching = apps.filter { it.label.contains(q, ignoreCase = true) || it.packageName.contains(q, ignoreCase = true) }
                    if (matching.isEmpty()) emptyList() else listOf<Any>(header) + matching
                }
                notifyDataSetChanged()
            }

            override fun getCount() = items.size
            override fun getItem(position: Int) = items[position]
            override fun getItemId(position: Int) = position.toLong()
            override fun getViewTypeCount() = 2
            override fun getItemViewType(position: Int) = if (items[position] is Int) 0 else 1
            override fun isEnabled(position: Int) = items[position] is App
            override fun areAllItemsEnabled() = false

            override fun getView(position: Int, convertView: View?, parent: ViewGroup): View {
                val item = items[position]
                if (item is Int) {
                    return (convertView as? TextView ?: TextView(activity).apply {
                        setTextColor(accent)
                        textSize = 14f
                        isAllCaps = true
                        setPadding(px(20), px(16), px(20), px(4))
                    }).apply { setText(item) }
                }
                val app = item as App
                val row = convertView as? LinearLayout ?: LinearLayout(activity).apply {
                    gravity = Gravity.CENTER_VERTICAL
                    setPadding(px(20), px(8), px(12), px(8))
                    addView(ImageView(activity), LinearLayout.LayoutParams(px(40), px(40)).apply { marginEnd = px(16) })
                    addView(LinearLayout(activity).apply {
                        orientation = LinearLayout.VERTICAL
                        addView(TextView(activity).apply { setTextAppearance(android.R.style.TextAppearance_DeviceDefault_Medium) })
                        addView(TextView(activity).apply { textSize = 13f })
                    }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
                    // The row's tap ticks it, so the box itself doesn't take taps
                    addView(CheckBox(activity).apply {
                        isClickable = false
                        isFocusable = false
                    })
                }
                val icon = row.getChildAt(0) as ImageView
                val texts = row.getChildAt(1) as LinearLayout
                (texts.getChildAt(0) as TextView).text = app.label
                (texts.getChildAt(1) as TextView).apply {
                    text = app.note
                    visibility = if (app.note == null) View.GONE else View.VISIBLE
                }
                (row.getChildAt(2) as CheckBox).isChecked = app.packageName in ticked
                row.contentDescription = listOfNotNull(app.label, app.note).joinToString(", ")
                // Icons load off the main thread, once; a row reused meanwhile for another app keeps that one's.
                icon.tag = app.packageName
                if (icons.containsKey(app.packageName)) {
                    icon.setImageDrawable(icons[app.packageName])
                } else {
                    icon.setImageDrawable(null)
                    background.execute {
                        val drawable = runCatching { activity.packageManager.getApplicationIcon(app.packageName) }.getOrNull()
                        main.post {
                            icons[app.packageName] = drawable
                            if (icon.tag == app.packageName) icon.setImageDrawable(drawable)
                        }
                    }
                }
                return row
            }
        }
        adapter.filter("")

        val list = ListView(activity).apply {
            this.adapter = adapter
            divider = null
            setOnItemClickListener { _, view, position, _ ->
                val app = adapter.getItem(position) as? App ?: return@setOnItemClickListener
                if (!ticked.remove(app.packageName)) ticked += app.packageName
                ((view as LinearLayout).getChildAt(2) as CheckBox).isChecked = app.packageName in ticked
            }
        }
        val empty = TextView(activity).apply {
            setText(R.string.app_picker_none)
            setPadding(px(20), px(16), px(20), px(16))
            visibility = View.GONE
        }
        list.emptyView = empty
        val search = EditText(activity).apply {
            setHint(R.string.app_picker_search)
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
            addView(empty, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            // A fixed height, so the dialog doesn't jump as the search narrows the list
            addView(list, LinearLayout.LayoutParams(MATCH_PARENT, (activity.resources.displayMetrics.heightPixels * 0.55f).toInt()))
        }
        AlertDialog.Builder(activity)
            .setTitle(title)
            .setView(content)
            .setPositiveButton(android.R.string.ok) { _, _ -> done(ticked) }
            .setNegativeButton(android.R.string.cancel, null)
            .setOnDismissListener { background.shutdownNow() }
            .show()
    }
}
