package io.github.kvth.hiroi.anki

import android.content.Context
import android.net.ConnectivityManager
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.util.Log
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import io.github.kvth.hiroi.RustSetup
import java.util.concurrent.CopyOnWriteArraySet

/**
 * Tatoeba's sentences on the phone (the Rust core's example corpus), so that a result's examples and a card's
 * come without asking Tatoeba's website: the Tanaka Corpus from the EDRDG, Tatoeba's furigana
 * and its list of recordings (about 14 MB), made into one file of about 28 MB in Hiroi's files.
 * On unless turned off. It's downloaded when it's missing, and again when it's older than
 * [UPDATE_DAYS] days (the EDRDG updates it every week), by itself only without mobile data;
 * [download] does it now, on any network. [installedFile] is the file the core reads.
 */
object OfflineExamples {
    private const val TAG = "HiroiExamples"
    private const val PREFS = "offline_examples"
    private const val UPDATE_DAYS = 30L

    /** How long after a download failed one is tried again by itself */
    private const val RETRY_MS = 60 * 60 * 1000L

    /** What the page says: downloading (with how far, 0–1), or what the phone has, or why it failed */
    data class Status(val working: Boolean, val progress: Float, val sentences: Int, val updated: Long, val size: Long, val error: String?)

    private val listeners = CopyOnWriteArraySet<(Status) -> Unit>()
    private val main = Handler(Looper.getMainLooper())

    @Volatile
    private var working = false

    @Volatile
    private var progress = 0f

    @Volatile
    private var error: String? = null

    @Volatile
    private var failedAt = 0L

    /** The phone's file, once it opened */
    @Volatile
    private var opened: File? = null

    private fun prefs(context: Context) = context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    private fun file(context: Context) = File(context.applicationContext.filesDir, "examples/tatoeba.bin")

    /** Whether the phone keeps the sentences: on by default */
    fun enabled(context: Context): Boolean = prefs(context).getBoolean("enabled", true)

    /** Turns it on (and downloads, if it may now) or off (and deletes the file) */
    fun setEnabled(context: Context, on: Boolean) {
        prefs(context).edit().putBoolean("enabled", on).apply()
        if (on) {
            start(context)
        } else {
            synchronized(this) {
                opened = null
                file(context).delete()
                prefs(context).edit().remove("sentences").remove("updated").apply()
                error = null
            }
        }
        notifyListeners(context)
    }

    /** Opens the file the phone has, if it's on, and downloads it if it's missing or old and the network is no mobile data */
    fun start(context: Context) {
        if (!enabled(context)) return
        val updated = prefs(context).getLong("updated", 0)
        val stale = System.currentTimeMillis() - updated > UPDATE_DAYS * 24 * 60 * 60 * 1000
        val retry = System.currentTimeMillis() - failedAt > RETRY_MS
        if ((installedFile(context) == null || stale) && !metered(context) && retry) download(context)
    }

    /** The sentences' file, if the phone has them and they're on, for the Rust core's examples; null if it has none or it can't be opened */
    fun installedFile(context: Context): File? = synchronized(this) {
        opened ?: if (!enabled(context)) null else file(context).takeIf { it.exists() }?.let { f ->
            if (RustSetup.examplesCount(f) != null) f.also { opened = it } else null.also { Log.w(TAG, "Couldn't open ${f.name}") }
        }
    }

    /** Downloads and makes the file now, on any network, unless it's under way */
    fun download(context: Context) {
        val app = context.applicationContext
        synchronized(this) {
            if (working) return
            working = true
            progress = 0f
            error = null
        }
        notifyListeners(app)
        Thread({
            Process.setThreadPriority(Process.THREAD_PRIORITY_BACKGROUND)
            val dir = File(app.cacheDir, "examples").apply { mkdirs() }
            try {
                val examples = File(dir, "examples.utf.gz")
                val furigana = File(dir, "jpn_transcriptions.tsv.bz2")
                val audio = File(dir, "jpn_sentences_with_audio.tsv.bz2")
                val (examplesUrl, furiganaUrl, audioUrl) = RustSetup.exampleDownloads()
                fetch(examplesUrl, examples) { step(app, it * 0.45f) }
                fetch(furiganaUrl, furigana) { step(app, 0.45f + it * 0.2f) }
                fetch(audioUrl, audio) {}
                val out = file(app).apply { parentFile?.mkdirs() }
                val built = File(out.path + ".new")
                val count = RustSetup.buildExamples(app, examples, furigana, audio, built) { step(app, 0.65f + it * 0.35f) }
                synchronized(this) {
                    if (!built.renameTo(out)) throw IOException("Couldn't move ${out.name} into place")
                    // The core opens the new file by its time
                    opened = if (enabled(app)) out else null
                    if (!enabled(app)) out.delete()
                }
                prefs(app).edit().putInt("sentences", count).putLong("updated", System.currentTimeMillis()).apply()
                Log.i(TAG, "Made $count example sentences, ${out.length()} bytes")
            } catch (e: Exception) {
                Log.w(TAG, "Downloading the example sentences failed", e)
                error = e.message ?: e.javaClass.simpleName
                failedAt = System.currentTimeMillis()
            } catch (e: OutOfMemoryError) {
                Log.w(TAG, "Making the example sentences ran out of memory", e)
                error = "out of memory"
                failedAt = System.currentTimeMillis()
            } finally {
                dir.deleteRecursively()
                working = false
                notifyListeners(app)
            }
        }, "HiroiExamples").start()
    }

    fun status(context: Context): Status {
        val prefs = prefs(context)
        return Status(working, progress, prefs.getInt("sentences", 0), prefs.getLong("updated", 0), file(context).length(), error)
    }

    /** Calls [listener] on the main thread whenever the status changes, until [removeListener] */
    fun addListener(listener: (Status) -> Unit) = listeners.add(listener)

    fun removeListener(listener: (Status) -> Unit) = listeners.remove(listener)

    private var lastStep = 0f

    private fun step(context: Context, done: Float) {
        progress = done
        if (done - lastStep < 0.02f && done < 1f) return
        lastStep = done
        notifyListeners(context)
    }

    private fun notifyListeners(context: Context) {
        val status = status(context)
        main.post { listeners.forEach { it(status) } }
    }

    private fun metered(context: Context) =
        context.getSystemService(ConnectivityManager::class.java)?.isActiveNetworkMetered != false

    /** Downloads [url] to [file], telling [progress] how far it is (0–1) if the size is known */
    private fun fetch(url: String, file: File, progress: (Float) -> Unit) {
        val connection = URL(url).openConnection() as HttpURLConnection
        connection.connectTimeout = 15_000
        connection.readTimeout = 30_000
        connection.setRequestProperty("User-Agent", "Hiroi (https://github.com/kvth/hiroi)")
        try {
            if (connection.responseCode !in 200..299) throw IOException("${URL(url).host} answered ${connection.responseCode}")
            val length = connection.contentLengthLong
            connection.inputStream.use { input ->
                file.outputStream().use { out ->
                    val buffer = ByteArray(64 * 1024)
                    var total = 0L
                    while (true) {
                        val n = input.read(buffer)
                        if (n < 0) break
                        out.write(buffer, 0, n)
                        total += n
                        if (length > 0) progress(total.toFloat() / length)
                    }
                }
            }
        } finally {
            connection.disconnect()
        }
    }
}
