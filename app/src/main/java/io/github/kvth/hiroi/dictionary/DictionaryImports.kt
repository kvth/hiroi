package io.github.kvth.hiroi.dictionary

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.text.format.Formatter
import android.util.Log
import io.github.kvth.hiroi.R
import io.github.kvth.hiroi.RustSetup
import java.io.File
import java.io.InputStream
import java.util.concurrent.Executors

/**
 * The dictionary zips being imported and the dictionaries being updated, one after another, and
 * how each went. They outlive the activity that shows them ([ImportList]), so a rotated screen has them still. A dictionary that's
 * already here waits for [replace] or [skip], without holding up the ones after it. Its items are
 * the main thread's.
 */
object DictionaryImports {
    enum class State { WAITING, RUNNING, ASKING, DONE, SKIPPED, FAILED }

    /** A file to import, of name [name], or the update of the dictionary called that, whose id is [updating] */
    class Item(val name: String, val updating: Long? = null) {
        var state = State.WAITING
            internal set

        /** What to say of it: how far it is, what it asks, or how it went */
        var text = ""
            internal set

        /** How far it is, of 1000; null if unknown */
        var permille: Int? = null
            internal set

        /** The file's copy, while it's asked about */
        internal var zip: File? = null

        val finished get() = state == State.DONE || state == State.SKIPPED || state == State.FAILED
    }

    /** Imports and deletes run one at a time here, and outlive the activity if the user leaves. */
    val worker = Executors.newSingleThreadExecutor()

    private const val TAG = "HiroiImport"

    /** How much of a file is read to tell a collection by its first zip entry's name */
    private const val COLLECTION_HEAD = 512

    private val main = Handler(Looper.getMainLooper())

    var items: List<Item> = emptyList()
        private set

    /** Called when an item's state changed, or items came or went */
    var onChange: (() -> Unit)? = null

    /** Called when an item is further than before */
    var onProgress: ((Item) -> Unit)? = null

    /** Whether any is being imported, or is about to be */
    val running get() = items.any { it.state == State.WAITING || it.state == State.RUNNING }

    val asking get() = items.filter { it.state == State.ASKING }

    /** The ids of the dictionaries being updated, or about to be */
    val updating get() = items.filter { !it.finished }.mapNotNullTo(HashSet()) { it.updating }

    /** Imports the dictionary, or collection, that [open] reads, of [size] bytes (0 if unknown), after those already waiting. */
    fun add(context: Context, name: String, size: Long, open: () -> InputStream) {
        val app = context.applicationContext
        val item = Item(name)
        add(app, item)
        worker.execute { work(app, item) { importFile(app, item, size, open) } }
    }

    /** Updates the dictionary [id], called [name], after what's waiting: [update] downloads and imports it, and returns what it is then. */
    fun update(context: Context, name: String, id: Long, update: ((RustDictionaries.Progress) -> Unit) -> DictionaryInfo) {
        val app = context.applicationContext
        val item = Item(name, id)
        add(app, item)
        worker.execute {
            work(app, item, R.string.updates_updating, R.string.updates_update_failed) {
                val info = update(progress(app, item))
                Log.i(TAG, "Updated to ${info.title}")
                State.DONE to app.getString(R.string.updates_done, info.revision)
            }
        }
    }

    private fun add(app: Context, item: Item) {
        item.text = app.getString(R.string.import_waiting)
        // Copies left by a Hiroi that was stopped
        if (items.all { it.finished }) worker.execute { directory(app).deleteRecursively() }
        // How the last ones went makes room for this one
        items = items.filter { !it.finished } + item
        onChange?.invoke()
    }

    /** Imports [item] in place of the dictionary of its title, which keeps its place and switches. */
    fun replace(context: Context, item: Item) {
        val zip = item.zip ?: return
        val app = context.applicationContext
        item.zip = null
        set(item, State.WAITING, app.getString(R.string.import_waiting))
        worker.execute {
            work(app, item) {
                try {
                    val title = DictionaryIndex.of(zip)?.title
                    importZip(app, item, zip, RustDictionaries.get(app).dictionaries().firstOrNull { it.title == title })
                } finally {
                    zip.delete()
                }
            }
        }
    }

    /** Leaves the dictionary that's here as it is. */
    fun skip(context: Context, item: Item) {
        val zip = item.zip ?: return
        item.zip = null
        worker.execute { zip.delete() }
        set(item, State.SKIPPED, context.getString(R.string.import_skipped))
    }

    /** Forgets how the finished ones went. */
    fun clearFinished() {
        if (items.none { it.finished }) return
        items = items.filter { !it.finished }
        onChange?.invoke()
    }

    /**
     * Imports the collection in [input], of [size] bytes (0 if unknown): its dictionaries that
     * aren't here yet, after the ones here. Returns what to show.
     */
    fun importCollection(context: Context, input: InputStream, size: Long, progress: (RustDictionaries.Progress) -> Unit): String {
        fun fileSize(bytes: Long) = Formatter.formatShortFileSize(context, bytes)
        val started = SystemClock.elapsedRealtime()
        val result = RustDictionaries.get(context).importCollection(input) { read ->
            progress(
                if (size > 0) RustDictionaries.Progress(context.getString(R.string.collection_import_progress_of, fileSize(read), fileSize(size)), read, size)
                else RustDictionaries.Progress(context.getString(R.string.collection_import_progress, fileSize(read))),
            )
        }
        Log.i(TAG, "Imported a collection of ${result.added.size} dictionaries in ${SystemClock.elapsedRealtime() - started} ms")
        return listOfNotNull(
            context.getString(R.string.collection_imported, result.added.size, result.added.joinToString(", ")),
            result.skipped.takeIf { it.isNotEmpty() }?.let { context.getString(R.string.collection_skipped, it.joinToString(", ")) },
        ).joinToString("\n")
    }

    /** Where the files are copied to: importing needs to read them anywhere, and what a picker gives is read once, in order */
    private fun directory(context: Context) = File(context.cacheDir, "imports")

    private fun set(item: Item, state: State, text: String) {
        item.state = state
        item.text = text
        item.permille = null
        onChange?.invoke()
    }

    /** Runs [import] for [item] on the worker, saying [start], and [failed] if it throws; what it returns is how it went. */
    private fun work(context: Context, item: Item, start: Int = R.string.import_copying, failed: Int = R.string.import_failed, import: () -> Pair<State, String>) {
        main.post { set(item, State.RUNNING, context.getString(start)) }
        val (state, text) = try {
            import()
        } catch (e: Exception) {
            Log.w(TAG, "Import failed: ${e.message}", e)
            State.FAILED to context.getString(failed, e.message?.removePrefix("Rust error: ") ?: e.javaClass.simpleName)
        }
        main.post { set(item, state, text) }
    }

    private fun importFile(context: Context, item: Item, size: Long, open: () -> InputStream): Pair<State, String> =
        open().buffered(1 shl 16).use { input ->
            val progress = progress(context, item)
            // Read as it comes: a collection can be gigabytes, too much to copy first
            if (isCollection(input)) return State.DONE to importCollection(context, input, size, progress)
            directory(context).mkdirs()
            val zip = File.createTempFile("import", ".zip", directory(context))
            var keep = false
            try {
                zip.outputStream().use { out ->
                    val buffer = ByteArray(1 shl 16)
                    var copied = 0L
                    while (true) {
                        val n = input.read(buffer)
                        if (n < 0) break
                        out.write(buffer, 0, n)
                        copied += n
                        progress(RustDictionaries.Progress(context.getString(R.string.import_copying), copied, size))
                    }
                }
                val index = DictionaryIndex.of(zip)
                val here = index?.let { i -> RustDictionaries.get(context).dictionaries().firstOrNull { it.title == i.title } }
                if (index == null || here == null) return importZip(context, item, zip, null)
                Log.i(TAG, "Not imported yet: ${here.title} is already here")
                keep = true
                main.post { item.zip = zip }
                State.ASKING to if (here.revision == index.revision) context.getString(R.string.import_exists_same, here.title, here.revision)
                else context.getString(R.string.import_exists, here.title, here.revision, index.revision)
            } finally {
                if (!keep) zip.delete()
            }
        }

    /** Imports the dictionary in [zip], in place of [old] if there is one. */
    private fun importZip(context: Context, item: Item, zip: File, old: DictionaryInfo?): Pair<State, String> {
        val started = SystemClock.elapsedRealtime()
        val dictionaries = RustDictionaries.get(context)
        val info = if (old == null) dictionaries.import(zip, progress(context, item)) else dictionaries.replace(old.id, zip, progress(context, item))
        Log.i(TAG, "Imported ${info.title} in ${SystemClock.elapsedRealtime() - started} ms: ${info.terms} terms, ${info.meta} meta, ${info.kanji} kanji")
        return State.DONE to context.getString(if (old == null) R.string.import_done else R.string.import_replaced, info.title)
    }

    /** What shows how far [item] is, a few times a second at most, as some work tells it after each 64 kB. */
    private fun progress(context: Context, item: Item): (RustDictionaries.Progress) -> Unit {
        var shown = 0L
        var known = false
        return { progress ->
            val now = SystemClock.elapsedRealtime()
            // At once when it goes from unknown to known or back, so a long last step shows as one
            if (now - shown >= 100 || (progress.total > 0) != known) {
                shown = now
                known = progress.total > 0
                val permille = if (known) (progress.done * 1000 / progress.total).toInt().coerceIn(0, 1000) else null
                main.post {
                    item.permille = permille
                    item.text = if (permille == null) progress.text else context.getString(R.string.progress_percent, progress.text, permille / 10)
                    onProgress?.invoke(item)
                }
            }
        }
    }

    /** Whether [input] (marked and reset: what's read stays to read) is a collection of dictionaries, by its first zip entry */
    private fun isCollection(input: InputStream): Boolean {
        input.mark(COLLECTION_HEAD)
        val head = ByteArray(COLLECTION_HEAD)
        var n = 0
        while (n < head.size) {
            val read = input.read(head, n, head.size - n)
            if (read < 0) break
            n += read
        }
        input.reset()
        return RustSetup.isCollection(head.copyOf(n))
    }
}
