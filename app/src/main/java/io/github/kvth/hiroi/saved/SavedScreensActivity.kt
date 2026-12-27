package io.github.kvth.hiroi.saved

import android.app.AlertDialog
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.ImageDecoder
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
import io.github.kvth.hiroi.Pictures
import io.github.kvth.hiroi.R
import io.github.kvth.hiroi.SubpageActivity
import io.github.kvth.hiroi.share.FileTransfer
import java.io.File
import java.util.concurrent.Executors

/**
 * The screens saved from the overlay (its Save button) or by themselves (pictures opened in
 * Hiroi), and the last ones it opened on if those are kept: tapping one opens the overlay on it
 * again; ticked ones can be shared or deleted. Import adds saved screens (.hiroi.webp) and any
 * other picture, read with OCR; so do files opened with Hiroi ([EXTRA_IMPORT]).
 */
class SavedScreensActivity : SubpageActivity() {

    private val saved by lazy { SavedScreens(this) }
    private val recent by lazy { SavedScreens(this, recent = true) }
    private val prefs by lazy { getSharedPreferences(LookupActivity.PREFS, MODE_PRIVATE) }
    private val worker = Executors.newSingleThreadExecutor()
    private val dp by lazy { resources.displayMetrics.density }

    private lateinit var list: LinearLayout
    private lateinit var empty: TextView
    private lateinit var exportButton: Button
    private lateinit var deleteButton: Button
    private lateinit var allButton: Button
    private lateinit var recentTitle: TextView
    private lateinit var recentList: LinearLayout
    private var screens: List<SavedScreen> = emptyList()
    private var recentScreens: List<SavedScreen> = emptyList()
    private val ticked = LinkedHashSet<SavedScreen>()
    private val thumbnails = HashMap<String, Bitmap?>()
    private lateinit var status: TextView

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val pad = (24 * dp).toInt()
        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, pad / 2, pad, pad)
        }
        content.addView(TextView(this).apply { setText(R.string.saved_screens_hint) })
        recentTitle = TextView(this).apply {
            setText(R.string.saved_screens_recent)
            setTextAppearance(android.R.style.TextAppearance_DeviceDefault_Medium)
            setPadding(0, pad / 2, 0, 0)
        }
        content.addView(recentTitle)
        recentList = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        content.addView(recentList)
        content.addView(TextView(this).apply {
            setText(R.string.saved_screens_saved)
            setTextAppearance(android.R.style.TextAppearance_DeviceDefault_Medium)
            setPadding(0, pad / 2, 0, 0)
        })
        val actions = LinearLayout(this).apply { gravity = Gravity.END }
        fun action(label: Int, onClick: () -> Unit) = Button(this, null, android.R.attr.borderlessButtonStyle).apply {
            setText(label)
            setOnClickListener { onClick() }
            actions.addView(this)
        }
        allButton = action(R.string.saved_screens_all) { tickAll() }
        exportButton = action(R.string.saved_screens_export) { share() }
        deleteButton = action(R.string.saved_screens_delete) { confirmDelete() }
        action(R.string.saved_screens_import) { pickImport() }
        content.addView(actions, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        status = TextView(this).apply { visibility = View.GONE }
        content.addView(status)
        empty = TextView(this).apply {
            setText(R.string.saved_screens_none)
            setPadding(0, pad / 2, 0, 0)
        }
        content.addView(empty)
        list = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        content.addView(list)
        content.addView(CheckBox(this).apply {
            setText(R.string.saved_screens_save_pictures)
            isChecked = prefs.getBoolean(SavedScreens.SAVE_PICTURES, true)
            setOnCheckedChangeListener { _, on -> prefs.edit().putBoolean(SavedScreens.SAVE_PICTURES, on).apply() }
        }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = pad })
        content.addView(TextView(this).apply { setText(R.string.saved_screens_save_pictures_hint) })
        content.addView(CheckBox(this).apply {
            text = getString(R.string.saved_screens_keep_recent, SavedScreens.RECENT)
            isChecked = prefs.getBoolean(SavedScreens.KEEP_RECENT, false)
            setOnCheckedChangeListener { _, on ->
                prefs.edit().putBoolean(SavedScreens.KEEP_RECENT, on).apply()
                // They hold whatever was on screen: gone once they're no longer wanted
                if (!on) worker.execute { recent.clear(); runOnUiThread { reload() } }
            }
        }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = pad })
        content.addView(TextView(this).apply { text = getString(R.string.saved_screens_keep_recent_hint, SavedScreens.RECENT) })
        setContentView(ScrollView(this).apply {
            fitsSystemWindows = true
            addView(content)
        })
        if (savedInstanceState == null) imported(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        imported(intent)
    }

    /** The files [intent] hands over to import ([EXTRA_IMPORT]), one saved screen opened once it's in */
    private fun imported(intent: Intent) {
        @Suppress("DEPRECATION")
        val uris = intent.getParcelableArrayListExtra<Uri>(EXTRA_IMPORT).orEmpty()
        if (uris.isNotEmpty()) import(uris, open = uris.size == 1)
    }

    override fun onResume() {
        super.onResume()
        // New recent screens since, or the list as it was when it opened
        reload()
    }

    override fun onDestroy() {
        worker.shutdownNow()
        super.onDestroy()
    }

    /** Reads the list (and the thumbnails not read yet) again, keeping what's still there ticked. */
    private fun reload() {
        worker.execute {
            val found = saved.list()
            val latest = recent.list()
            val pictures = (found + latest).filter { it.file.path !in thumbnails }.associate { it.file.path to saved.thumbnail(it.file) }
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                thumbnails += pictures
                screens = found
                recentScreens = latest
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
        for (screen in screens) list.addView(row(screen, inRecent = false))
        recentList.removeAllViews()
        recentTitle.visibility = if (recentScreens.isEmpty()) View.GONE else View.VISIBLE
        for (screen in recentScreens) recentList.addView(row(screen, inRecent = true))
        showActions()
    }

    /** A screen in the list: a recent one ([inRecent]) can be kept, a saved one ticked. */
    private fun row(screen: SavedScreen, inRecent: Boolean): View = LinearLayout(this).apply {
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
        if (inRecent) {
            addView(Button(this@SavedScreensActivity, null, android.R.attr.borderlessButtonStyle).apply {
                setText(R.string.saved_screens_keep)
                setOnClickListener { keep(screen) }
            })
        } else {
            addView(CheckBox(this@SavedScreensActivity).apply {
                isChecked = screen in ticked
                contentDescription = getString(R.string.saved_screens_tick)
                setOnCheckedChangeListener { _, checked ->
                    if (checked) ticked += screen else ticked -= screen
                    showActions()
                }
            })
        }
    }

    /** A recent screen moved to the saved ones, where newer screens don't replace it */
    private fun keep(screen: SavedScreen) {
        worker.execute {
            val kept = runCatching { recent.keep(screen) }
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                kept.onFailure { failed(R.string.saved_screens_keep_failed, it) }
                reload()
            }
        }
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
        worker.execute {
            val loaded = runCatching {
                val snapshot = saved.load(screen.file)
                val again = reread && snapshot.tree != null
                // The boxes as saved, fitted as those shown are, to compare them with
                val asSaved = snapshot.copy(screenshot = null).fitted(bounds.width(), bounds.height())
                Replay(screen, asSaved.blocks, asSaved.removed, snapshot.ocrDone, again) to (if (again) snapshot.reread() else snapshot).fitted(bounds.width(), bounds.height())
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

    /** The ticked screens sent to an app from the share sheet */
    private fun share() {
        val files = screens.filter { it in ticked }.map { it.file }
        if (files.isEmpty()) return
        worker.execute {
            val copies = runCatching { FileTransfer.sendCopies(this, files) }
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                copies.fold({ FileTransfer.send(this, it) }, { error -> failed(R.string.saved_screens_export_failed, error) })
            }
        }
    }

    private fun pickImport() {
        @Suppress("DEPRECATION")
        startActivityForResult(FileTransfer.openIntent(multiple = true), REQUEST_IMPORT)
    }

    /**
     * Each of [uris] imported on its own, so one that can't be doesn't stop the rest: a saved
     * screen as it is, any other picture read with OCR first. With [open], the one saved screen
     * imported is opened in the overlay.
     */
    private fun import(uris: List<Uri>, open: Boolean = false) {
        val bounds = windowManager.currentWindowMetrics.bounds
        status.visibility = View.VISIBLE
        status.text = getString(R.string.saved_screens_importing, 1, uris.size)
        worker.execute {
            val added = mutableListOf<SavedScreen>()
            var pictures = 0
            val errors = mutableListOf<String>()
            for ((i, uri) in uris.withIndex()) {
                fun show(text: Int) = runOnUiThread { if (!isDestroyed) status.text = getString(text, i + 1, uris.size) }
                show(R.string.saved_screens_importing)
                val temp = File.createTempFile("import", null, cacheDir)
                runCatching {
                    contentResolver.openInputStream(uri)!!.use { input -> temp.outputStream().use { input.copyTo(it) } }
                    val name = Pictures.fileName(this, uri)
                    if (saved.isSaved(temp)) {
                        added += saved.add(temp, name)
                    } else {
                        show(R.string.saved_screens_reading)
                        val label = Pictures.nameOf(this, uri) ?: getString(R.string.picture_short)
                        val snapshot = Pictures.readWithOcr(this, ImageDecoder.createSource(temp), label, bounds.width(), bounds.height())
                        saved.save(snapshot)
                        pictures++
                    }
                }.onFailure { error ->
                    Log.w(TAG, "Import of $uri failed", error)
                    errors += error.message ?: error.javaClass.simpleName
                }
                temp.delete()
            }
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                status.visibility = View.GONE
                val message = listOfNotNull(
                    resources.getQuantityString(R.plurals.saved_screens_imported, added.size, added.size).takeIf { added.isNotEmpty() || pictures == 0 },
                    resources.getQuantityString(R.plurals.saved_screens_imported_pictures, pictures, pictures).takeIf { pictures > 0 },
                    errors.distinct().takeIf { it.isNotEmpty() }?.let { getString(R.string.saved_screens_import_failed, it.joinToString("; ")) },
                ).joinToString("\n")
                Toast.makeText(this, message, Toast.LENGTH_LONG).show()
                reload()
                if (open) added.singleOrNull()?.let { replay(it, reread = true) }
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
            REQUEST_IMPORT -> {
                val clip = data.clipData
                val uris = if (clip != null) List(clip.itemCount) { clip.getItemAt(it).uri } else listOfNotNull(data.data)
                if (uris.isNotEmpty()) import(uris)
            }
        }
    }

    companion object {
        private const val TAG = "HiroiSaved"
        private const val REQUEST_IMPORT = 2

        /** Files to import (a list of content URIs, readable by Hiroi), as Import does: from Open with Hiroi */
        const val EXTRA_IMPORT = "import"
    }
}
