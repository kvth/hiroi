package io.github.kvth.hiroi

import android.graphics.BitmapFactory
import android.graphics.Rect
import android.os.SystemClock
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import io.github.kvth.hiroi.ocr.PaddleScreenOcr
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * How long OCR takes on the test pages in core's test resources (ocr/p1.png to p8.png, Android's
 * WebView on a phone's screen), without the overlay's UI, and the memory it leaves the app
 * using. Only logs (tag HiroiOcrBenchmark): the first page's first read (the models loaded and
 * the detector's first plan made), then each page read [RUNS] times, the median and the text
 * read, and dumpsys meminfo before the models are loaded and after. Calls only
 * [PaddleScreenOcr.recognize], so this test APK runs against builds whose OCR is another engine
 * (rust/MEASUREMENTS.md): am instrument -w -e class io.github.kvth.hiroi.OcrBenchmarkTest
 * io.github.kvth.hiroi.test/androidx.test.runner.AndroidJUnitRunner
 */
@RunWith(AndroidJUnit4::class)
class OcrBenchmarkTest {

    @Test
    fun timesOcrOnTheTestPages() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val assets = instrumentation.context.assets
        val app = instrumentation.targetContext
        val pages = assets.list("ocr").orEmpty().filter { it.matches(Regex("""p\d+\.png""")) }.sorted()
        val pictures = pages.map { name -> name to assets.open("ocr/$name").use { BitmapFactory.decodeStream(it) } }
        memory("before")
        var total = 0L
        for ((i, page) in pictures.withIndex()) {
            val (name, picture) = page
            if (i == 0) {
                val started = SystemClock.elapsedRealtime()
                PaddleScreenOcr.recognize(app, picture)
                Log.i(TAG, "first read of $name, models loaded: ${SystemClock.elapsedRealtime() - started} ms")
            }
            val times = mutableListOf<Long>()
            var text = emptyList<String>()
            repeat(RUNS) {
                val started = SystemClock.elapsedRealtime()
                text = PaddleScreenOcr.recognize(app, picture).map { it.text }
                times += SystemClock.elapsedRealtime() - started
            }
            val median = times.sorted()[RUNS / 2]
            total += median
            Log.i(TAG, "$name ${picture.width}x${picture.height}: median $median ms of $times, ${text.size} lines")
            text.forEach { Log.i(TAG, "$name| $it") }
            assertTrue(name, text.isNotEmpty())
        }
        Log.i(TAG, "all ${pictures.size} pages: $total ms (medians summed)")
        // An area read by itself, made bigger (the area marked by hand): p1's line of opening hours
        val (name, picture) = pictures.first()
        val area = Rect(0, picture.height * 33 / 100, picture.width * 70 / 100, picture.height * 38 / 100)
        val times = mutableListOf<Long>()
        var text = emptyList<String>()
        repeat(RUNS) {
            val started = SystemClock.elapsedRealtime()
            text = PaddleScreenOcr.recognizeArea(app, picture, area).map { it.text }
            times += SystemClock.elapsedRealtime() - started
        }
        Log.i(TAG, "area $area of $name: median ${times.sorted()[RUNS / 2]} ms of $times")
        text.forEach { Log.i(TAG, "area| $it") }
        memory("after")
    }

    private fun memory(label: String) {
        val automation = InstrumentationRegistry.getInstrumentation().uiAutomation
        val output = automation.executeShellCommand("dumpsys meminfo ${android.os.Process.myPid()}")
        val text = android.os.ParcelFileDescriptor.AutoCloseInputStream(output).use { it.readBytes().decodeToString() }
        text.lines().filter { line -> listOf("Native Heap", "Dalvik Heap", "TOTAL PSS", "TOTAL RSS", "TOTAL:", "Code:", "Graphics:", "Private Other:").any { it in line } }
            .forEach { Log.i(TAG, "meminfo $label| ${it.trim()}") }
    }

    private companion object {
        const val TAG = "HiroiOcrBenchmark"
        const val RUNS = 5
    }
}
