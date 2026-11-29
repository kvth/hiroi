package io.github.kvth.hiroi.saved

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.os.Bundle
import android.text.format.DateUtils
import android.util.Log
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.Button
import android.widget.CheckBox
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import io.github.kvth.hiroi.CaptureStore
import io.github.kvth.hiroi.LookupActivity
import io.github.kvth.hiroi.R
import java.util.concurrent.Executors

/**
 * The screens saved from the overlay (its Save button): tapping one opens the overlay on it
 * again, as it was; ticked ones can be exported or deleted; exports can be imported.
 */
class SavedScreensActivity : Activity() {

    private val saved by lazy { SavedScreens(this) }
    private val background = Executors.newSingleThreadExecutor()
    private val dp by lazy { resources.displayMetrics.density }

    private lateinit var list: LinearLayout
    private lateinit var empty: TextView
    private lateinit var exportButton: Button
    private lateinit var deleteButton: Button
    private lateinit var allButton: Button
    private var screens: List<SavedScreen> = emptyList()
    private val ticked = LinkedHashSet<SavedScreen>()
    private val thumbnails = HashMap<String, Bitmap?>()

    /** What an export writes, kept while the file picker is open */
    private var exporting: List<SavedScreen> = emptyList()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val pad = (24 * dp).toInt()
        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, pad / 2, pad, pad)
        }
        content.addView(TextView(this).apply { setText(R.string.saved_screens_hint) })
        val actions = LinearLayout(this).apply { gravity = Gravity.END }
        fun action(label: Int, onClick: () -> Unit) = Button(this, null, android.R.attr.borderlessButtonStyle).apply {
            setText(label)
            setOnClickListener { onClick() }
            actions.addView(this)
        }
        allButton = action(R.string.saved_screens_all) { tickAll() }
        exportButton = action(R.string.saved_screens_export) { pickExport() }
        deleteButton = action(R.string.saved_screens_delete) { confirmDelete() }
        action(R.string.saved_screens_import) { pickImport() }
        content.addView(actions, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        empty = TextView(this).apply {
            setText(R.string.saved_screens_none)
            setPadding(0, pad / 2, 0, 0)
        }
        content.addView(empty)
        list = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        content.addView(list)
        setContentView(ScrollView(this).apply {
            fitsSystemWindows = true
            addView(content)
        })
        reload()
    }

    override fun onDestroy() {
        background.shutdownNow()
        super.onDestroy()
    }

    /** Reads the list (and the thumbnails not read yet) again, keeping what's still there ticked. */
    private fun reload() {
        background.execute {
            val found = saved.list()
            val pictures = found.filter { it.file.path !in thumbnails }.associate { it.file.path to saved.thumbnail(it.file) }
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                thumbnails += pictures
                screens = found
                val paths = found.map { it.file.path }.toSet()
                ticked.removeAll { it.file.path !in paths }
                val kept = ticked.map { it.file.path }.toSet()
                ticked.clear()
                ticked += found.filter { it.file.path in kept }
                render()
            }
        }
    }

    private fun render() {
        list.removeAllViews()
        empty.visibility = if (screens.isEmpty()) View.VISIBLE else View.GONE
        for (screen in screens) list.addView(row(screen))
        showActions()
    }

    private fun row(screen: SavedScreen): View = LinearLayout(this).apply {
        gravity = Gravity.CENTER_VERTICAL
        setPadding(0, (8 * dp).toInt(), 0, (8 * dp).toInt())
        background = obtainStyledAttributes(intArrayOf(android.R.attr.selectableItemBackground)).run { getDrawable(0).also { recycle() } }
        setOnClickListener { replay(screen, reread = true) }
        setOnLongClickListener { openMenu(screen); true }
        addView(ImageView(this@SavedScreensActivity).apply {
            scaleType = ImageView.ScaleType.FIT_CENTER
            adjustViewBounds = true
            thumbnails[screen.file.path]?.let(::setImageBitmap)
            contentDescription = null
        }, LinearLayout.LayoutParams((56 * dp).toInt(), WRAP_CONTENT).apply { marginEnd = (12 * dp).toInt() })
        addView(LinearLayout(this@SavedScreensActivity).apply {
            orientation = LinearLayout.VERTICAL
            addView(TextView(this@SavedScreensActivity).apply {
                text = screen.title ?: screen.appLabel ?: getString(R.string.saved_screens_unknown_app)
                setTextAppearance(android.R.style.TextAppearance_DeviceDefault_Medium)
            })
            val details = listOfNotNull(
                screen.appLabel?.takeIf { screen.title != null },
                DateUtils.formatDateTime(this@SavedScreensActivity, screen.savedAt.toInstant().toEpochMilli(), DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_TIME),
                resources.getQuantityString(R.plurals.saved_screens_boxes, screen.boxes, screen.boxes, screen.ocrBoxes),
            )
            addView(TextView(this@SavedScreensActivity).apply { text = details.joinToString(" · ") })
        }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        addView(CheckBox(this@SavedScreensActivity).apply {
            isChecked = screen in ticked
            contentDescription = getString(R.string.saved_screens_tick)
            setOnCheckedChangeListener { _, checked ->
                if (checked) ticked += screen else ticked -= screen
                showActions()
            }
        })
    }

    private fun showActions() {
        val n = ticked.size
        exportButton.isEnabled = n > 0
        deleteButton.isEnabled = n > 0
        exportButton.text = if (n > 0) getString(R.string.saved_screens_export_n, n) else getString(R.string.saved_screens_export)
        deleteButton.text = if (n > 0) getString(R.string.saved_screens_delete_n, n) else getString(R.string.saved_screens_delete)
        allButton.visibility = if (screens.isEmpty()) View.GONE else View.VISIBLE
        allButton.setText(if (n == screens.size && n > 0) R.string.saved_screens_none_ticked else R.string.saved_screens_all)
    }

    private fun tickAll() {
        val all = ticked.size < screens.size
        ticked.clear()
        if (all) ticked += screens
        render()
    }

    /** Opening [screen] as it was saved, or with its views read as Hiroi reads screens now */
    private fun openMenu(screen: SavedScreen) {
        val items = listOfNotNull(
            getString(R.string.saved_screens_open_now).takeIf { screen.hasTree },
            getString(R.string.saved_screens_open_saved),
        )
        AlertDialog.Builder(this)
            .setTitle(screen.title ?: screen.appLabel ?: getString(R.string.saved_screens_unknown_app))
            .setItems(items.toTypedArray()) { _, which -> replay(screen, reread = screen.hasTree && which == 0) }
            .show()
    }

    /**
     * Opens the overlay on [screen], fitted to the screen as it is now (it may have turned since):
     * with its views read again ([reread], when it has them), else with the boxes as saved.
     */
    private fun replay(screen: SavedScreen, reread: Boolean) {
        val bounds = windowManager.currentWindowMetrics.bounds
        background.execute {
            val loaded = runCatching {
                val snapshot = saved.load(screen.file)
                val again = reread && snapshot.tree != null
                Replay(screen, snapshot.blocks.count { !it.ocr }, again) to (if (again) snapshot.reread() else snapshot).fitted(bounds.width(), bounds.height())
            }
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                loaded.fold(
                    { (replay, snapshot) ->
                        CaptureStore.restore(snapshot, replay)
                        startActivity(LookupActivity.intent(this))
                    },
                    { error -> failed(R.string.saved_screens_open_failed, error) },
                )
            }
        }
    }

    private fun pickExport() {
        exporting = screens.filter { it in ticked }
        if (exporting.isEmpty()) return
        val create = Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
            .setType("application/zip")
            .putExtra(Intent.EXTRA_TITLE, saved.exportName(exporting))
        @Suppress("DEPRECATION")
        startActivityForResult(create, REQUEST_EXPORT)
    }

    private fun export(uri: Uri) {
        val files = exporting.map { it.file }
        background.execute {
            val result = runCatching { contentResolver.openOutputStream(uri, "wt")!!.use { saved.export(files, it) } }
            runOnUiThread {
                result.fold(
                    { Toast.makeText(this, resources.getQuantityString(R.plurals.saved_screens_exported, files.size, files.size), Toast.LENGTH_SHORT).show() },
                    { error -> failed(R.string.saved_screens_export_failed, error) },
                )
            }
        }
    }

    private fun pickImport() {
        val pick = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
            .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        @Suppress("DEPRECATION")
        startActivityForResult(pick, REQUEST_IMPORT)
    }

    /** Each of [uris] imported on its own, so one that isn't a saved screen doesn't stop the rest. */
    private fun import(uris: List<Uri>) {
        background.execute {
            var added = 0
            val errors = mutableListOf<String>()
            for (uri in uris) {
                runCatching { contentResolver.openInputStream(uri)!!.use { saved.import(it) } }.fold(
                    { added += it.size },
                    { error ->
                        Log.w(TAG, "Import of $uri failed", error)
                        errors += error.message ?: error.javaClass.simpleName
                    },
                )
            }
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                val message = listOfNotNull(
                    resources.getQuantityString(R.plurals.saved_screens_imported, added, added),
                    errors.distinct().takeIf { it.isNotEmpty() }?.let { getString(R.string.saved_screens_import_failed, it.joinToString("; ")) },
                ).joinToString("\n")
                Toast.makeText(this, message, Toast.LENGTH_LONG).show()
                reload()
            }
        }
    }

    private fun confirmDelete() {
        val doomed = screens.filter { it in ticked }
        if (doomed.isEmpty()) return
        AlertDialog.Builder(this)
            .setMessage(resources.getQuantityString(R.plurals.saved_screens_delete_confirm, doomed.size, doomed.size))
            .setPositiveButton(R.string.saved_screens_delete) { _, _ ->
                saved.delete(doomed.map { it.file })
                ticked -= doomed.toSet()
                reload()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    private fun failed(message: Int, error: Throwable) {
        Log.w(TAG, "Saved screens", error)
        Toast.makeText(this, getString(message, error.message ?: error.javaClass.simpleName), Toast.LENGTH_LONG).show()
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
        if (resultCode != RESULT_OK || data == null) return
        when (requestCode) {
            REQUEST_EXPORT -> data.data?.let(::export)
            REQUEST_IMPORT -> {
                val clip = data.clipData
                val uris = if (clip != null) List(clip.itemCount) { clip.getItemAt(it).uri } else listOfNotNull(data.data)
                if (uris.isNotEmpty()) import(uris)
            }
        }
    }

    private companion object {
        const val TAG = "HiroiSaved"
        const val REQUEST_EXPORT = 1
        const val REQUEST_IMPORT = 2
    }
}
