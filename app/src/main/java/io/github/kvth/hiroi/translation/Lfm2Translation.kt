package io.github.kvth.hiroi.translation

import android.content.Context
import android.os.Build
import android.util.Log
import io.github.kvth.hiroi.BuildConfig
import io.github.kvth.hiroi.R
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * Translation on the phone with LFM2 ([Lfm2Model]), run by llama.cpp ([Llm]): better than Firefox's
 * models with casual speech, slang and names, but a second or two a sentence, so for single
 * sentences only. The model is in the APK, read from it as it is, unless the APK is built without
 * it (-Phiroi.lfm2=false).
 *
 * Everything LFM2 translates goes through one thread, up to four texts at once ([Llm.generateEach]):
 * those someone waits for ([translate], [translateAll]) as soon as there's room, beside whatever
 * else is being translated, and when no one waits, the [Background]'s. A text joins those being
 * translated at their next token, so it doesn't wait for them to be done. Everything here but
 * [background] blocks; call it off the main thread.
 */
object Lfm2Translation {
    private const val TAG = "HiroiLfm2"

    /** The model loaded (on [worker] only), kept for the next sentence: loading it takes a moment. */
    private var loaded = 0L

    /**
     * Whether this phone's processor runs Hiroi's llama.cpp: on phones an ARMv8.2 one with dot
     * products and half floats (2018's Cortex-A55/A75 on), on the emulator one with AVX and F16C.
     */
    val supported: Boolean by lazy {
        val features = runCatching { File("/proc/cpuinfo").readLines() }.getOrDefault(emptyList())
            .filter { it.startsWith("Features") || it.startsWith("flags") }
            .flatMap { it.substringAfter(':').trim().split(' ') }
            .toSet()
        when (Build.SUPPORTED_ABIS.firstOrNull()) {
            "arm64-v8a" -> features.containsAll(listOf("asimddp", "fphp", "asimdhp"))
            "x86_64" -> features.containsAll(listOf("avx", "f16c"))
            else -> false
        }
    }

    /** Whether this APK has LFM2 in it. */
    val inApk get() = BuildConfig.LFM2

    /** Why LFM2 can't translate here, to tell when it's asked for: not in this APK, or the processor too old; null if it can. */
    fun unavailable(context: Context): String? = when {
        !inApk -> context.getString(R.string.translation_lfm2_not_in_apk)
        !supported -> context.getString(R.string.translation_lfm2_unsupported)
        else -> null
    }

    /**
     * [text] from [source] in [target]: by LFM2 between Japanese and English, and on with
     * Firefox's models into or from another language.
     */
    fun translate(context: Context, text: String, target: String, source: String = TargetLanguage.JAPANESE): String =
        translateAll(context, listOf(text), target, source).getValue(text).getOrThrow()

    /** Each of [texts] as [translate] has it, LFM2's step of them all together: each one's translation, or why it has none */
    fun translateAll(context: Context, texts: List<String>, target: String, source: String = TargetLanguage.JAPANESE): Map<String, Result<String>> {
        if (!inApk) throw TranslationException("LFM2 isn't in this build of Hiroi")
        if (!supported) throw TranslationException("This phone's processor is too old for LFM2")
        val steps = RustTranslation.lfm2Steps(source, target) ?: throw TranslationException("LFM2 only translates from or into Japanese")
        val results = texts.distinct().associateWithTo(LinkedHashMap()) { Result.success(it) }
        for (step in steps) {
            val now = results.filterValues { it.isSuccess }.mapValues { it.value.getOrThrow() }
            if (now.isEmpty()) break
            val inputs = now.values.distinct()
            val translated: Map<String, Result<String>> = if (step.lfm2) {
                generate(context, inputs, step.to)
            } else {
                val outputs = runCatching { OnDeviceTranslation.translateAll(context, inputs, step.to, source = step.from) }
                inputs.withIndex().associate { (i, input) -> input to outputs.map { it[i] } }
            }
            for ((text, current) in now) results[text] = translated.getValue(current)
        }
        return results
    }

    /**
     * Texts from Japanese that LFM2 translates into [target] whenever no one waits for a
     * translation: [next] gives the next one (null for none now), asked on LFM2's thread as there's
     * room for a text, and [done] gets each one's translation, on a thread of LFM2's.
     */
    class Background(val target: String, val next: () -> String?, val done: (String, Result<String>) -> Unit)

    /**
     * [feed]'s texts translated from now on, instead of another feed's, and looked for at once:
     * called again when it has new ones. Null stops [stopping], if it's the one translated.
     */
    fun background(context: Context, feed: Background?, stopping: Background? = null) {
        synchronized(lock) {
            if (feed == null) {
                if (background?.original == stopping) background = null
                return
            }
            if (background?.original != feed) background = stepsOf(context, feed)
            woken = true
        }
        start(context)
    }

    /** A text waiting for LFM2's step into [target] (English or Japanese), and where its translation goes */
    private class Job(val text: String, val target: String, val done: (Result<String>) -> Unit)

    /** A [Background] as LFM2 takes it: its step into [target] (English or Japanese), the steps after it in [done] */
    private class Feed(val original: Background, val target: String, val next: () -> String?, val done: (String, Result<String>) -> Unit)

    private val lock = Object()
    private val waiting = ArrayDeque<Job>()
    private var background: Feed? = null
    private var running = false
    private var woken = false
    private var appContext: Context? = null
    private val worker: ExecutorService = Executors.newSingleThreadExecutor { Thread(it, "LFM2") }

    // The background's steps after LFM2's (Firefox's models, into German), so LFM2 goes on meanwhile
    private val after: ExecutorService = Executors.newSingleThreadExecutor { Thread(it, "LFM2 after") }

    private fun stepsOf(context: Context, feed: Background): Feed? {
        val steps = RustTranslation.lfm2Steps(TargetLanguage.JAPANESE, feed.target) ?: return null
        val rest = steps.drop(1)
        if (rest.isEmpty()) return Feed(feed, steps[0].to, feed.next, feed.done)
        val app = context.applicationContext
        return Feed(feed, steps[0].to, feed.next) { text, english ->
            if (english.isFailure) return@Feed feed.done(text, english)
            after.execute {
                val translated = runCatching { rest.fold(english.getOrThrow()) { current, step -> OnDeviceTranslation.translate(app, current, step.to, source = step.from) } }
                feed.done(text, translated)
            }
        }
    }

    /** [texts] by LFM2 into [target] (English or Japanese), waited for */
    private fun generate(context: Context, texts: List<String>, target: String): Map<String, Result<String>> {
        val results = HashMap<String, Result<String>>()
        val left = CountDownLatch(texts.size)
        synchronized(lock) {
            for (text in texts) {
                waiting.addLast(Job(text, target) { result ->
                    synchronized(results) { results[text] = result }
                    left.countDown()
                })
            }
            woken = true
        }
        start(context)
        left.await()
        return synchronized(results) { HashMap(results) }
    }

    private fun start(context: Context) {
        synchronized(lock) {
            if (appContext == null) appContext = context.applicationContext
            if (running) return
            running = true
        }
        worker.execute(::work)
    }

    /** On [worker]: a run of texts in one direction after another, as long as there are texts */
    private fun work() {
        while (true) {
            val target = synchronized(lock) {
                val target = waiting.firstOrNull()?.target ?: background?.target?.takeIf { woken }
                if (target == null) running = false
                woken = false
                target
            } ?: return
            run(target)
        }
    }

    /**
     * Texts into [target] as long as there are any: those waited for first, the background's when
     * no one waits for a translation the other way
     */
    private fun run(target: String) {
        val taken = ArrayList<(Result<String>) -> Unit>()
        val finished = HashSet<Int>()
        try {
            val lfm2 = RustTranslation.lfm2(target)
            if (loaded == 0L) load(lfm2.asset)
            Llm.generateEach(loaded, lfm2.prompt.toByteArray(), lfm2.maxTokens, object : Llm.Feed {
                override fun next(): ByteArray? {
                    var feed: Feed? = null
                    val job = synchronized(lock) {
                        val job = waiting.firstOrNull { it.target == target }
                        if (job != null) waiting.remove(job) else if (waiting.isEmpty()) feed = background?.takeIf { it.target == target }
                        job
                    }
                    if (job != null) {
                        taken += job.done
                        return job.text.toByteArray()
                    }
                    val from = feed ?: return null
                    val text = runCatching { from.next() }.onFailure { Log.w(TAG, "The background's next text", it) }.getOrNull() ?: return null
                    taken += { result -> from.done(text, result) }
                    return text.toByteArray()
                }

                override fun done(index: Int, answer: ByteArray?, error: String?): Boolean {
                    finished += index
                    val result = if (answer != null) runCatching { RustTranslation.lfm2Clean(String(answer)) } else Result.failure(TranslationException(error ?: "Couldn't translate"))
                    runCatching { taken[index](result) }.onFailure { Log.w(TAG, "Where a translation went", it) }
                    return true
                }
            })
        } catch (e: Exception) {
            Log.w(TAG, "LFM2 couldn't translate", e)
            val failure = Result.failure<String>(e as? TranslationException ?: TranslationException(e.message ?: e.javaClass.simpleName, e))
            for ((i, done) in taken.withIndex()) if (i !in finished) runCatching { done(failure) }
            // Without the model nothing is translated: the texts waited for get why, and the
            // background's are given up
            if (loaded == 0L) {
                val jobs = synchronized(lock) { ArrayList(waiting).also { waiting.clear() } }
                for (job in jobs) runCatching { job.done(failure) }
                val feed = synchronized(lock) { background }
                if (feed != null) while (true) {
                    val text = runCatching { feed.next() }.getOrNull() ?: break
                    runCatching { feed.done(text, failure) }
                }
            }
        }
    }

    private fun load(asset: String) {
        val context = synchronized(lock) { appContext } ?: throw TranslationException("LFM2 isn't started")
        context.assets.openFd(asset).use { model ->
            loaded = Llm.load(model.parcelFileDescriptor.fd, model.startOffset, threads())
        }
    }

    /**
     * llama.cpp's threads: one per fast core, at most 4 ([RustTranslation.lfm2Threads]), from what
     * Linux says of each core: its capacity, the scheduler's measure, and its highest clock rate
     */
    private fun threads(): Int {
        val cores = Runtime.getRuntime().availableProcessors()
        val cpus = File("/sys/devices/system/cpu").listFiles { file: File -> file.name.matches(Regex("cpu[0-9]+")) }.orEmpty()
        fun read(name: String) = cpus.mapNotNull { runCatching { File(it, name).readText().trim().toLong() }.getOrNull() }
        return runCatching { RustTranslation.lfm2Threads(read("cpu_capacity"), read("cpufreq/cpuinfo_max_freq"), cores) }
            .getOrDefault(cores.coerceIn(1, 4))
    }
}
