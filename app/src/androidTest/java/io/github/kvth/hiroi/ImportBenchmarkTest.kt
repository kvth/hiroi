package io.github.kvth.hiroi

import android.content.Intent
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import io.github.kvth.hiroi.dictionary.RustDictionaries
import io.github.kvth.hiroi.saved.SavedScreensActivity
import org.json.JSONObject
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.zip.ZipEntry
import java.util.zip.ZipInputStream
import java.util.zip.ZipOutputStream

/**
 * How long the app's own import (MainActivity's, without the copy of the picked file) takes for
 * Yomitan dictionaries pushed to the phone. Each zip given (-e zips /data/local/tmp/a.zip,…) is
 * read through the shell into the app's cache with " (benchmark)" added to its title, so it can be
 * imported beside the same dictionary already there, then imported -e runs times (default 3),
 * deleted after each unless -e keep true (the last one kept). Logs (tag HiroiImportBenchmark) each
 * import's time and counts. [checksDictionary] lists the dictionaries and looks a word up in the
 * one titled -e title (only), deleting it with -e delete true: whether another build's import
 * reads here. Same in main's Kotlin app (6.5.0), measured against in rust/MEASUREMENTS.md.
 */
@RunWith(AndroidJUnit4::class)
class ImportBenchmarkTest {

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()

    @Test
    fun timesImports() {
        val app = instrumentation.targetContext
        val db = RustDictionaries.get(app)
        val runs = arguments.getString("runs")?.toInt() ?: 3
        val keep = arguments.getString("keep") == "true"
        for (path in arguments.getString("zips").orEmpty().split(',').filter { it.isNotBlank() }) {
            val zip = File(app.cacheDir, "benchmark-import.zip")
            val copied = SystemClock.elapsedRealtime()
            renamed(path, zip)
            Log.i(TAG, "$path: ${zip.length()} bytes, copied and renamed in ${SystemClock.elapsedRealtime() - copied} ms (not timed)")
            val times = mutableListOf<Long>()
            repeat(runs) { run ->
                val started = SystemClock.elapsedRealtime()
                val info = db.import(zip) {}
                val took = SystemClock.elapsedRealtime() - started
                times += took
                Log.i(TAG, "$path run ${run + 1}: imported ${info.title} in $took ms: ${info.terms} terms, ${info.meta} meta, ${info.kanji} kanji")
                if (!keep || run < runs - 1) {
                    val deleting = SystemClock.elapsedRealtime()
                    db.delete(info.id)
                    Log.i(TAG, "$path run ${run + 1}: deleted in ${SystemClock.elapsedRealtime() - deleting} ms")
                }
            }
            Log.i(TAG, "$path: median ${times.sorted()[times.size / 2]} ms of $times")
            zip.delete()
        }
        memory("after")
    }

    @Test
    fun checksDictionary() {
        val app = instrumentation.targetContext
        val db = RustDictionaries.get(app)
        db.dictionaries().forEach { Log.i(TAG, "dictionary: ${it.title} rev ${it.revision}: ${it.terms} terms, ${it.meta} meta, ${it.kanji} kanji, enabled ${it.enabled}") }
        val title = arguments.getString("title") ?: return
        val activity = instrumentation.startActivitySync(
            Intent(app, SavedScreensActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
        lateinit var lookup: DictionaryLookup
        instrumentation.runOnMainSync { lookup = DictionaryLookup(activity, { "" }, { null }).also { it.scope = setOf(title) } }
        for (word in listOf("食べさせられた", "日本語", "勉強しています")) {
            val done = CountDownLatch(1)
            var found = ""
            instrumentation.runOnMainSync {
                lookup.lookUp(word, 0) { result ->
                    if (done.count == 0L) return@lookUp
                    found = when (result) {
                        is LookupOutcome.Found -> result.term?.let { "${it.expression}【${it.reading}】" } ?: "kanji"
                        is LookupOutcome.Message -> "message: ${result.text}"
                    }
                    done.countDown()
                }
            }
            check(done.await(60, TimeUnit.SECONDS))
            Log.i(TAG, "in $title only: $word → $found")
        }
        instrumentation.runOnMainSync { lookup.close() }
        activity.finish()
        if (arguments.getString("delete") == "true") {
            db.dictionaries().filter { it.title == title }.forEach { db.delete(it.id); Log.i(TAG, "deleted ${it.title}") }
        }
    }

    /** The zip at [path] (read by the shell, which may) into [to], its index.json's title marked */
    private fun renamed(path: String, to: File) {
        val input = ParcelFileDescriptor.AutoCloseInputStream(instrumentation.uiAutomation.executeShellCommand("cat $path"))
        ZipInputStream(input.buffered(1 shl 16)).use { zip ->
            ZipOutputStream(to.outputStream().buffered(1 shl 16)).use { out ->
                while (true) {
                    val entry = zip.nextEntry ?: break
                    out.putNextEntry(ZipEntry(entry.name))
                    if (entry.name == "index.json") {
                        val index = JSONObject(zip.readBytes().decodeToString())
                        index.put("title", index.getString("title") + " (benchmark)")
                        out.write(index.toString().encodeToByteArray())
                    } else {
                        zip.copyTo(out)
                    }
                    out.closeEntry()
                }
            }
        }
    }

    private fun memory(label: String) {
        val output = instrumentation.uiAutomation.executeShellCommand("dumpsys meminfo ${android.os.Process.myPid()}")
        val text = ParcelFileDescriptor.AutoCloseInputStream(output).use { it.readBytes().decodeToString() }
        text.lines().filter { line -> listOf("Native Heap", "Dalvik Heap", "TOTAL PSS", "TOTAL RSS", "TOTAL:").any { it in line } }
            .forEach { Log.i(TAG, "meminfo $label| ${it.trim()}") }
    }

    private companion object {
        const val TAG = "HiroiImportBenchmark"
    }
}
