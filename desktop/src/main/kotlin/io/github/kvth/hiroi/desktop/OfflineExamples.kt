package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.anki.Bzip2InputStream
import io.github.kvth.hiroi.anki.ExampleCorpus
import javafx.application.Platform
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URI
import java.util.concurrent.CopyOnWriteArraySet
import java.util.zip.GZIPInputStream

/**
 * Tatoeba's sentences on this computer ([ExampleCorpus]), as the phone keeps them (its
 * OfflineExamples), so a result's examples and a card's come without asking Tatoeba's website:
 * the Tanaka Corpus from the EDRDG, Tatoeba's furigana and its list of recordings (about 14 MB),
 * made into one file in [Paths.data]. On unless turned off; downloaded when it's missing, and
 * again when it's older than [UPDATE_DAYS] days.
 */
object OfflineExamples {
    private const val UPDATE_DAYS = 30L
    private const val RETRY_MS = 60 * 60 * 1000L

    /** What the Settings page says: downloading (with how far, 0–1), or what there is, or why it failed */
    data class Status(val working: Boolean, val progress: Float, val sentences: Int, val updated: Long, val size: Long, val error: String?)

    private val listeners = CopyOnWriteArraySet<(Status) -> Unit>()
    @Volatile private var working = false
    @Volatile private var progress = 0f
    @Volatile private var error: String? = null
    @Volatile private var failedAt = 0L

    private val store get() = Desktop.store("offline_examples")
    private val file get() = File(Paths.data, "examples/tatoeba.bin")

    var enabled: Boolean
        get() = store.getBoolean("enabled", true)
        set(on) {
            store.edit().putBoolean("enabled", on).apply()
            if (on) start() else synchronized(this) {
                ExampleCorpus.installed?.close()
                ExampleCorpus.installed = null
                file.delete()
                store.edit().remove("sentences").remove("updated").apply()
                error = null
            }
            notifyListeners()
        }

    /** Opens the file there is, if it's on, and downloads it if it's missing or old */
    fun start() {
        if (!enabled) return
        installed()
        val stale = System.currentTimeMillis() - store.getInt("updated_days", 0) * 86_400_000L > UPDATE_DAYS * 86_400_000L
        if ((ExampleCorpus.installed == null || stale) && System.currentTimeMillis() - failedAt > RETRY_MS) download()
    }

    private fun installed(): ExampleCorpus? = synchronized(this) {
        ExampleCorpus.installed ?: file.takeIf { enabled && it.exists() }?.let { f ->
            runCatching { ExampleCorpus.open(f) }.onFailure { log("Can't open ${f.name}", it) }.getOrNull()?.also { ExampleCorpus.installed = it }
        }
    }

    /** Downloads and makes the file now, unless that's under way */
    fun download() {
        synchronized(this) {
            if (working) return
            working = true
            progress = 0f
            error = null
        }
        notifyListeners()
        Thread({
            val dir = File(Paths.cache, "examples").apply { mkdirs() }
            try {
                val examples = File(dir, "examples.utf.gz")
                val furigana = File(dir, "jpn_transcriptions.tsv.bz2")
                val audio = File(dir, "jpn_sentences_with_audio.tsv.bz2")
                fetch(ExampleCorpus.EXAMPLES_URL, examples) { step(it * 0.45f) }
                fetch(ExampleCorpus.FURIGANA_URL, furigana) { step(0.45f + it * 0.2f) }
                fetch(ExampleCorpus.AUDIO_URL, audio) {}
                val out = file.apply { parentFile?.mkdirs() }
                val built = File(out.path + ".new")
                val count = ExampleCorpus.build(
                    { GZIPInputStream(examples.inputStream().buffered(1 shl 16)) },
                    Bzip2InputStream(furigana.inputStream()),
                    Bzip2InputStream(audio.inputStream()),
                    built,
                ) { step(0.65f + it * 0.35f) }
                synchronized(this) {
                    val old = ExampleCorpus.installed
                    if (!built.renameTo(out)) throw IOException("Can't move ${out.name} into place")
                    ExampleCorpus.installed = if (enabled) ExampleCorpus.open(out) else null
                    old?.close()
                    if (!enabled) out.delete()
                }
                store.edit().putInt("sentences", count).putInt("updated_days", (System.currentTimeMillis() / 86_400_000L).toInt()).apply()
                log("Made $count example sentences, ${out.length()} bytes")
            } catch (e: Exception) {
                log("Downloading the example sentences failed: ${e.message}")
                error = e.message ?: e.javaClass.simpleName
                failedAt = System.currentTimeMillis()
            } finally {
                dir.deleteRecursively()
                working = false
                notifyListeners()
            }
        }, "hiroi-examples").apply { isDaemon = true; priority = Thread.MIN_PRIORITY }.start()
    }

    fun status() = Status(working, progress, store.getInt("sentences", 0), store.getInt("updated_days", 0) * 86_400_000L, file.length(), error)

    /** Calls [listener] on the JavaFX thread whenever the status changes, until [removeListener] */
    fun addListener(listener: (Status) -> Unit) = listeners.add(listener)

    fun removeListener(listener: (Status) -> Unit) = listeners.remove(listener)

    private var lastStep = 0f

    private fun step(done: Float) {
        progress = done
        if (done - lastStep < 0.02f && done < 1f) return
        lastStep = done
        notifyListeners()
    }

    private fun notifyListeners() {
        val status = status()
        Platform.runLater { listeners.forEach { it(status) } }
    }

    /** Downloads [url] to [file], telling [progress] how far it is (0–1) if the size is known */
    private fun fetch(url: String, file: File, progress: (Float) -> Unit) {
        val connection = URI(url).toURL().openConnection() as HttpURLConnection
        connection.connectTimeout = 15_000
        connection.readTimeout = 30_000
        connection.setRequestProperty("User-Agent", "Hiroi (https://github.com/kvth/hiroi)")
        try {
            if (connection.responseCode !in 200..299) throw IOException("${connection.url.host} answered ${connection.responseCode}")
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
