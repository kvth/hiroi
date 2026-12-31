package io.github.kvth.hiroi

import android.content.Context
import android.os.BatteryManager
import android.os.Debug
import android.os.PowerManager
import android.os.SystemClock
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import io.github.kvth.hiroi.translation.Lfm2Translation
import io.github.kvth.hiroi.translation.Llm
import io.github.kvth.hiroi.translation.OnDeviceTranslation
import io.github.kvth.hiroi.translation.RustTranslation
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

/**
 * How long LFM2 and Firefox's models take on the phone, without the overlay's UI. Only logs (tag
 * HiroiTranslationBenchmark), each translation too, to compare them between builds, and the
 * phone's heat and the memory around each test. Run one test in a process, as each starts with
 * nothing loaded (rust/SPEED.md): am instrument -w [-e runs 3] [-e threads 2] [-e atOnce 4]
 * -e class io.github.kvth.hiroi.TranslationBenchmarkTest#lfm2Alone
 * io.github.kvth.hiroi.test/androidx.test.runner.AndroidJUnitRunner
 *
 * It asks the shell for nothing (UiAutomation), which would turn the phone's accessibility
 * services off while it runs.
 */
@RunWith(AndroidJUnit4::class)
class TranslationBenchmarkTest {
    private val arguments = InstrumentationRegistry.getArguments()
    private val app: Context = InstrumentationRegistry.getInstrumentation().targetContext
    private val runs = arguments.getString("runs")?.toInt() ?: 3
    private val threads = arguments.getString("threads")?.toInt() ?: 2
    private val atOnce = arguments.getString("atOnce")?.toInt() ?: 4

    /** LFM2 loaded with `threads` and `atOnce`, a first sentence, then each sentence alone and all of them as a screen's */
    @Test
    fun lfm2Alone() = measured("lfm2 threads=$threads atOnce=$atOnce") {
        val lfm2 = RustTranslation.lfm2("en")
        var started = now()
        val model = app.assets.openFd(lfm2.asset).use { Llm.load(it.parcelFileDescriptor.fd, it.startOffset, threads, atOnce) }
        Log.i(TAG, "loaded: ${now() - started} ms")
        started = now()
        Llm.generate(model, lfm2.prompt.toByteArray(), SENTENCES[0].toByteArray(), lfm2.maxTokens)
        Log.i(TAG, "first sentence: ${now() - started} ms")
        var sum = 0L
        for ((i, text) in SENTENCES.withIndex()) {
            var translation = ""
            val times = List(runs) {
                started = now()
                translation = String(Llm.generate(model, lfm2.prompt.toByteArray(), text.toByteArray(), lfm2.maxTokens))
                now() - started
            }
            sum += median(times)
            Log.i(TAG, "alone $i: ${median(times)} ms of $times")
            Log.i(TAG, "text $i| $translation")
        }
        Log.i(TAG, "alone, all ${SENTENCES.size}: $sum ms (medians summed)")
        val translations = arrayOfNulls<String>(SENTENCES.size)
        val times = List(runs) {
            started = now()
            Llm.generateEach(model, lfm2.prompt.toByteArray(), lfm2.maxTokens, object : Llm.Feed {
                private var given = 0
                override fun next(onlyWaited: Boolean): ByteArray? = SENTENCES.getOrNull(given)?.toByteArray()?.also { given++ }
                override fun waited(index: Int) = true
                override fun grown(index: Int, answer: ByteArray) = Unit
                override fun done(index: Int, answer: ByteArray?, error: String?): Boolean {
                    translations[index] = answer?.let(::String) ?: error
                    return true
                }
            })
            now() - started
        }
        Log.i(TAG, "screen of ${SENTENCES.size}: ${median(times)} ms of $times")
        translations.forEachIndexed { i, it -> Log.i(TAG, "text $i| $it") }
    }

    /** A sentence someone waits for, as the app translates it ([Lfm2Translation]), while the background's fill LFM2 */
    @Test
    fun lfm2TappedWhileBusy() = measured("tapped") {
        TAPPED.forEach { Lfm2Translation.translate(app, it, "en") }
        val quiet = TAPPED.map { text -> median(List(runs) { timed { Lfm2Translation.translate(app, text, "en") } }) }
        Log.i(TAG, "tapped, nothing else translated: $quiet, median ${median(quiet)} ms")
        val given = AtomicInteger()
        val done = AtomicInteger()
        val warm = CountDownLatch(SENTENCES.size / 2)
        val feed = Lfm2Translation.Background(
            "en",
            next = { SENTENCES[given.getAndIncrement() % SENTENCES.size] },
            done = { _, _ ->
                done.incrementAndGet()
                warm.countDown()
            },
        )
        Lfm2Translation.background(app, feed)
        warm.await()
        val before = done.get()
        val started = now()
        val times = ArrayList<Long>()
        val firstWords = ArrayList<Long>()
        repeat(runs) {
            for (text in TAPPED) {
                val tapped = now()
                val firstWord = AtomicLong()
                times += timed {
                    val translation = Lfm2Translation.translate(app, text, "en") { firstWord.compareAndSet(0, now() - tapped) }
                    Log.i(TAG, "tapped| $translation")
                }
                firstWords += firstWord.get()
                // At another point of the background's sentences each time
                SystemClock.sleep(700L + 130L * times.size)
            }
        }
        Log.i(TAG, "tapped, the background busy: median ${median(times)} ms, longest ${times.max()} ms of $times")
        Log.i(TAG, "the first of its words: median ${median(firstWords)} ms, longest ${firstWords.max()} ms of $firstWords")
        Log.i(TAG, "the background meanwhile: ${done.get() - before} sentences in ${now() - started} ms")
        Lfm2Translation.background(app, null, stopping = feed)
    }

    /** Firefox's Japanese → English model (downloaded first if it isn't there), each sentence alone and all of them in one go */
    @Test
    fun firefox() {
        OnDeviceTranslation.download(app, "en")
        measured("firefox") {
            Log.i(TAG, "first sentence, loaded in it: ${timed { OnDeviceTranslation.translate(app, SENTENCES[0], "en") }} ms")
            var sum = 0L
            for ((i, text) in SENTENCES.withIndex()) {
                val times = List(runs) { timed { OnDeviceTranslation.translate(app, text, "en") } }
                sum += median(times)
                Log.i(TAG, "alone $i: ${median(times)} ms of $times")
            }
            Log.i(TAG, "alone, all ${SENTENCES.size}: $sum ms (medians summed)")
            var translations = emptyList<String>()
            val times = List(runs) { timed { translations = OnDeviceTranslation.translateAll(app, SENTENCES, "en") } }
            Log.i(TAG, "screen of ${SENTENCES.size}: ${median(times)} ms of $times")
            translations.forEachIndexed { i, it -> Log.i(TAG, "text $i| $it") }
            assertTrue(translations.size == SENTENCES.size)
        }
    }

    private fun measured(name: String, test: () -> Unit) {
        Log.i(TAG, "== $name, cpuset ${runCatching { File("/proc/self/cpuset").readText().trim() }.getOrNull()}, ${Runtime.getRuntime().availableProcessors()} cores")
        state("before")
        test()
        state("after")
        Log.i(TAG, "== done")
    }

    /** The phone's heat, and the memory of this process: the model's mapped pages count in its PSS */
    private fun state(label: String) {
        val memory = Debug.MemoryInfo().also(Debug::getMemoryInfo)
        val power = app.getSystemService(PowerManager::class.java)
        val battery = app.registerReceiver(null, android.content.IntentFilter(android.content.Intent.ACTION_BATTERY_CHANGED))
        val degrees = (battery?.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, 0) ?: 0) / 10.0
        Log.i(TAG, "$label: thermal status ${power.currentThermalStatus}, battery $degrees °C, PSS ${memory.totalPss / 1024} MB, private dirty ${memory.totalPrivateDirty / 1024} MB, native heap ${Debug.getNativeHeapAllocatedSize() shr 20} MB")
    }

    private fun now() = SystemClock.elapsedRealtime()

    private inline fun timed(work: () -> Unit): Long {
        val started = now()
        work()
        return now() - started
    }

    private fun median(times: List<Long>) = times.sorted()[times.size / 2]

    private companion object {
        const val TAG = "HiroiTranslationBenchmark"

        /** A screen's sentences: short and long, casual, with names, from the app's settings and from the news */
        val SENTENCES = listOf(
            "毎日、日本語を勉強しています。",
            "ちょっと待って、今行くから！",
            "桜が満開で、公園は花見客でいっぱいだった。",
            "設定を保存しますか？",
            "彼は何も言わずに部屋を出ていった。",
            "お前、昨日田中さんと一緒に帰ったって本当？",
            "台風の影響で、東海道新幹線は始発から運転を見合わせています。",
            "このアプリは、画面に表示されている文字を読み取り、辞書で単語を調べることができます。",
            "マジで腹減ったわ。ラーメンでも食いに行かない？",
            "政府は来年度の予算案について、野党との協議を続ける方針を明らかにした。",
            "雨が止んだら、犬の散歩に行こうと思っていたのに、結局一日中降り続いた。",
            "ご不明な点がございましたら、お気軽にお問い合わせください。",
        )

        /** Those tapped, none of them the background's */
        val TAPPED = listOf(
            "明日の会議は十時からに変更になりました。",
            "そんなこと言われても、俺にはどうしようもないよ。",
            "駅前に新しい喫茶店ができたらしい。",
        )
    }
}
