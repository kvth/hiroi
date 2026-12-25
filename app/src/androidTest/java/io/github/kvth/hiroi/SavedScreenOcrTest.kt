package io.github.kvth.hiroi

import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import io.github.kvth.hiroi.ocr.ScreenOcr
import io.github.kvth.hiroi.saved.SavedScreens
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * OCR still reads the saved screens in core's test resources (captures/, as SavedScreenFixturesTest
 * reads their views) as it did when they were saved: the same lines in the same places, put
 * together into blocks as they are now ([RustScreen.group]). Only screens with a screenshot whose OCR
 * was done when they were saved, with PaddleOCR (not ML Kit, which Hiroi had before). Runs on a
 * phone or the emulator: scripts/emulator.sh ocr-test.
 */
@RunWith(AndroidJUnit4::class)
class SavedScreenOcrTest {

    @Test
    fun readsTheSavedScreensAsWhenTheyWereSaved() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val assets = instrumentation.context.assets
        val app = instrumentation.targetContext
        val names = assets.list("captures").orEmpty().filter { it.endsWith(SavedScreens.EXTENSION) }.sorted()
        val failures = mutableListOf<String>()
        var checked = 0
        for (name in names) {
            val file = File(app.cacheDir, name)
            assets.open("captures/$name").use { input -> file.outputStream().use { input.copyTo(it) } }
            try {
                val snapshot = SavedScreens(app).load(file)
                val screenshot = snapshot.screenshot ?: continue
                if (!snapshot.ocrDone || snapshot.ocr != SavedScreens.OCR_PADDLE) continue
                val appText = snapshot.blocks.filterNot { it.ocr }
                // As the overlay reads it: the app's boxes checked by OCR, if read with the accessibility
                // service
                val check = snapshot.via == CaptureStore.VIA_ACCESSIBILITY
                val now = ScreenOcr.scan(app, screenshot, appText, snapshot.ignored, check).newLines
                // Saved before OCR's lines were put together into blocks, they're put together as now
                val saved = RustScreen.group(snapshot.blocks.filter { it.ocr })
                val comparison = RustScreen.compare(saved, now)
                checked++
                if (comparison.changed.isNotEmpty() || comparison.gone.isNotEmpty() || comparison.added.isNotEmpty()) {
                    failures += listOf("$name:") +
                        comparison.changed.map { (saved, read) -> "  read differently: ${saved.text} → ${read.text}" } +
                        comparison.gone.map { "  not read now: ${it.text} at ${it.bounds}" } +
                        comparison.added.map { "  read now: ${it.text} at ${it.bounds}" }
                }
            } finally {
                file.delete()
            }
        }
        Log.i(TAG, "OCR checked on $checked of ${names.size} saved screens")
        assertTrue(failures.joinToString("\n"), failures.isEmpty())
    }

    private companion object {
        const val TAG = "HiroiOcrTest"
    }
}
