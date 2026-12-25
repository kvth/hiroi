package io.github.kvth.hiroi

import android.app.Activity
import android.content.Intent
import android.os.SystemClock
import android.util.Log
import android.view.ViewGroup
import android.webkit.WebView
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import io.github.kvth.hiroi.dictionary.RustDictionaries
import io.github.kvth.hiroi.saved.SavedScreensActivity
import org.junit.Test
import org.junit.runner.RunWith
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * How long lookups take through the app's own path (DictionaryLookup, as the overlay and the
 * search page use it) with the dictionaries on the phone, and how long their results page takes
 * to show in its WebView (put over an activity of the app, so it paints). Only logs (tag
 * HiroiLookupBenchmark): DictionaryLookup made, the first lookup in the process (cold), then
 * each query [runs] times (warm, median), each as: lookUp called → the outcome on the main
 * thread; → the first part in the page (showResults done); → painted (two animation frames
 * later); → the rest of the results in the page and painted, when there is a rest. Same in the
 * Kotlin app of main (6.5.0) it was measured against (rust/MEASUREMENTS.md):
 * am instrument -w [-e runs 5] -e class io.github.kvth.hiroi.LookupBenchmarkTest
 * io.github.kvth.hiroi.test/androidx.test.runner.AndroidJUnitRunner
 */
@RunWith(AndroidJUnit4::class)
class LookupBenchmarkTest {

    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    @Test
    fun timesLookups() {
        val runs = InstrumentationRegistry.getArguments().getString("runs")?.toInt() ?: 5
        val activity = instrumentation.startActivitySync(
            Intent(instrumentation.targetContext, SavedScreensActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
        memory("activity", activity)
        lateinit var lookup: DictionaryLookup
        val made = onMain {
            val started = SystemClock.elapsedRealtime()
            lookup = DictionaryLookup(activity, { "" }, { null })
            activity.addContentView(lookup.web, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
            SystemClock.elapsedRealtime() - started
        }
        Log.i(TAG, "DictionaryLookup made in $made ms")
        waitForPage(lookup.web)
        val queries = queries()
        val (first, firstWord) = measure(lookup, queries.first())
        Log.i(TAG, "cold ${label(queries.first())}: $first → $firstWord")
        if (runs == 0) return
        val all = queries.associateWith { mutableListOf<Times>() }
        val words = HashMap<Pair<String, Int>, String>()
        repeat(runs) {
            for (query in queries) {
                val (times, word) = measure(lookup, query)
                all.getValue(query) += times
                words[query] = word
            }
        }
        var sums = LongArray(5)
        for ((query, times) in all) {
            val median = Times.median(times)
            Log.i(TAG, "warm ${label(query)}: median $median of ${times.map { it.result }} → ${words[query]}")
            sums = LongArray(5) { sums[it] + median.parts()[it].coerceAtLeast(0) }
        }
        Log.i(TAG, "warm, medians summed over ${queries.size} queries: result ${sums[0]}, shown ${sums[1]}, painted ${sums[2]}, rest ${sums[3]}, rest painted ${sums[4]} ms")
        memory("after", activity)
        onMain { lookup.close() }
        activity.finish()
    }

    /** Lookup → outcome; → first part in the page; → painted; → rest in the page; → rest painted (-1: no rest), in ms */
    private class Times(val result: Long, val shown: Long, val painted: Long, val rest: Long, val restPainted: Long) {
        fun parts() = longArrayOf(result, shown, painted, rest, restPainted)
        override fun toString() = "result $result, shown $shown, painted $painted" + if (rest < 0) ", no rest" else ", rest $rest, rest painted $restPainted"

        companion object {
            fun median(all: List<Times>): Times {
                fun m(f: (Times) -> Long) = all.map(f).sorted()[all.size / 2]
                return Times(m { it.result }, m { it.shown }, m { it.painted }, m { it.rest }, m { it.restPainted })
            }
        }
    }

    private fun measure(lookup: DictionaryLookup, query: Pair<String, Int>): Pair<Times, String> {
        val web = lookup.web
        evaluate(web, RESET)
        val outcome = CountDownLatch(1)
        var started = 0L
        var resulted = 0L
        var word = ""
        instrumentation.runOnMainSync {
            started = System.currentTimeMillis()
            lookup.lookUp(query.first, query.second) { result ->
                if (outcome.count == 0L) return@lookUp
                resulted = System.currentTimeMillis()
                word = when (result) {
                    is LookupOutcome.Found -> result.term?.let { "${it.expression}【${it.reading}】" } ?: "kanji"
                    is LookupOutcome.Message -> "message: ${result.text}"
                }
                if (result is LookupOutcome.Found) lookup.show(result)
                outcome.countDown()
            }
        }
        check(outcome.await(120, TimeUnit.SECONDS)) { "no outcome for ${label(query)}" }
        if (!word.startsWith("message")) {
            val deadline = SystemClock.elapsedRealtime() + 60_000
            var restDeadline = Long.MAX_VALUE
            while (SystemClock.elapsedRealtime() < deadline) {
                val b = evaluate(web, STATE).trim('"').split(',').map { it.toLong() }
                if (b[0] > 0 && b[1] > 0) {
                    if (b[2] > 0 && b[3] > 0) {
                        return Times(resulted - started, b[0] - started, b[1] - started, b[2] - started, b[3] - started) to word
                    }
                    if (restDeadline == Long.MAX_VALUE) restDeadline = SystemClock.elapsedRealtime() + REST_WAIT
                    if (SystemClock.elapsedRealtime() > restDeadline) {
                        return Times(resulted - started, b[0] - started, b[1] - started, -1, -1) to word
                    }
                }
                Thread.sleep(10)
            }
            error("the page didn't show ${label(query)}")
        }
        return Times(resulted - started, -1, -1, -1, -1) to word
    }

    private fun waitForPage(web: WebView) {
        val deadline = SystemClock.elapsedRealtime() + 30_000
        while (evaluate(web, "typeof showResults") != "\"function\"") {
            check(SystemClock.elapsedRealtime() < deadline) { "the results page didn't load" }
            Thread.sleep(50)
        }
        Log.i(TAG, "page: ${evaluate(web, INSTALL)}")
    }

    private fun evaluate(web: WebView, script: String): String {
        val done = CountDownLatch(1)
        var answer = ""
        instrumentation.runOnMainSync { web.evaluateJavascript(script) { answer = it; done.countDown() } }
        check(done.await(30, TimeUnit.SECONDS)) { "no answer to $script" }
        return answer
    }

    private fun <T> onMain(action: () -> T): T {
        var value: T? = null
        instrumentation.runOnMainSync { value = action() }
        @Suppress("UNCHECKED_CAST")
        return value as T
    }

    private fun memory(label: String, activity: Activity) {
        val output = instrumentation.uiAutomation.executeShellCommand("dumpsys meminfo ${android.os.Process.myPid()}")
        val text = android.os.ParcelFileDescriptor.AutoCloseInputStream(output).use { it.readBytes().decodeToString() }
        text.lines().filter { line -> listOf("Native Heap", "Dalvik Heap", "TOTAL PSS", "TOTAL RSS", "TOTAL:", "Java Heap:", "Code:", "Graphics:", "Private Other:", "WebViews:").any { it in line } }
            .forEach { Log.i(TAG, "meminfo $label| ${it.trim()}") }
        Log.i(TAG, "dictionaries: ${RustDictionaries.get(activity).enabledDictionaries().joinToString { "${it.title} (${it.terms})" }}")
    }

    private fun label(query: Pair<String, Int>) = query.first.drop(query.second).take(12) + " @${query.second} of ${query.first.length}"

    private companion object {
        const val TAG = "HiroiLookupBenchmark"
        /** How long to wait for the rest of the results after the first part showed, before taking it there is none */
        const val REST_WAIT = 2500L

        /**
         * The results page's functions wrapped to note when they ran (Date.now(), the clock
         * System.currentTimeMillis() reads): showResults (the first part), and the rest's
         * addStyles … applyTab, each then two animation frames for its paint.
         */
        const val INSTALL = """(function () {
            if (window.__bench) return 'installed already';
            var b = window.__bench = {shown: 0, painted: 0, rest: 0, restPainted: 0, inShow: false, restPending: false};
            function painted(key) { requestAnimationFrame(function () { requestAnimationFrame(function () { b[key] = Date.now(); }); }); }
            var show = window.showResults;
            window.showResults = function () { b.inShow = true; try { return show.apply(this, arguments); } finally { b.inShow = false; b.shown = Date.now(); painted('painted'); } };
            var add = window.addStyles;
            window.addStyles = function () { if (!b.inShow) b.restPending = true; return add.apply(this, arguments); };
            var apply = window.applyTab;
            window.applyTab = function () { var r = apply.apply(this, arguments); if (b.restPending) { b.restPending = false; b.rest = Date.now(); painted('restPainted'); } return r; };
            return 'installed';
        })()"""
        const val RESET = "(function () { var b = window.__bench; b.shown = 0; b.painted = 0; b.rest = 0; b.restPainted = 0; b.restPending = false; return 1; })()"
        const val STATE = "(function () { var b = window.__bench; return [b.shown, b.painted, b.rest, b.restPainted].join(','); })()"

        /** Help's example sentences at their words, conjugated forms, short words with many results, and a long paragraph */
        fun queries(): List<Pair<String, Int>> {
            val sentences = listOf(
                "昨日、友達に新しいアプリを教えてもらいました。" to listOf("昨日", "友達", "新しい", "教えてもらいました"),
                "早速使ってみたけど、設定を変えなかったので、通知が届かなかった。" to listOf("早速", "使ってみた", "設定", "変えなかった", "届かなかった"),
                "毎日、日本語を勉強しています。" to listOf("毎日", "日本語", "勉強しています"),
                "子供の頃は野菜を食べさせられた。" to listOf("子供", "頃", "野菜", "食べさせられた"),
                "吾輩は猫である。名前はまだ無い。どこで生れたかとんと見当がつかぬ。何でも薄暗いじめじめした所でニャーニャー泣いていた事だけは記憶している。" to
                    listOf("吾輩", "名前", "生れた", "見当", "薄暗い", "泣いていた", "記憶している"),
                "食べさせられた" to listOf("食べさせられた"),
                "する" to listOf("する"),
                "の" to listOf("の"),
                "日" to listOf("日"),
                "生" to listOf("生"),
            )
            return sentences.flatMap { (text, words) -> words.map { text to text.indexOf(it).also { i -> check(i >= 0) } } }
        }
    }
}
