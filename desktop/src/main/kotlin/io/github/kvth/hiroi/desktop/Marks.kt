package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.anki.AnkiBackend
import io.github.kvth.hiroi.anki.AnkiException
import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.marks.DeckKanji
import io.github.kvth.hiroi.marks.FieldScriptRunner
import io.github.kvth.hiroi.marks.KnownWordsFile
import io.github.kvth.hiroi.marks.MarkSettings
import io.github.kvth.hiroi.marks.MarkSync
import io.github.kvth.hiroi.marks.RuleMatch
import io.github.kvth.hiroi.marks.RuleNote
import io.github.kvth.hiroi.marks.ScriptResult
import io.github.kvth.hiroi.marks.SyncInfo
import io.github.kvth.hiroi.marks.WordMatcher
import io.github.kvth.hiroi.settings.Profiles
import javafx.application.Platform
import javafx.scene.web.WebView
import java.io.File
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

/**
 * The words you have in Anki, marked over the screen in their rules' colours as on the phone
 * (the app's KnownWords): each profile's in a [KnownWordsFile] in [Paths.data], synced from desktop
 * Anki through AnkiConnect when due ([MarkSettings.syncMinutes]) or asked, the field script run
 * in a hidden web view.
 */
object Marks {
    private const val SYNC_TIMEOUT_MS = 60_000
    private val executor = Executors.newSingleThreadExecutor { Thread(it, "hiroi-marks").apply { isDaemon = true } }
    private val files = HashMap<Int, KnownWordsFile>()
    @Volatile private var syncing = false

    /** Called on the JavaFX thread when a sync changed the words */
    val listeners = CopyOnWriteArrayList<() -> Unit>()

    fun settings(profile: Int = Desktop.activeProfile()) = MarkSettings(Desktop.preferences("marks", profile), AnkiSettings(Desktop.preferences("anki", profile)))

    @Synchronized
    private fun file(profile: Int = Desktop.activeProfile()): KnownWordsFile = files.getOrPut(profile) {
        KnownWordsFile(File(Paths.data, Profiles.file("marks", profile) + ".json"), File(Paths.data, Profiles.file("marks-notes", profile) + ".json"))
    }

    fun syncInfo(): SyncInfo? = file().syncInfo()

    /** The matcher for marking ([KnownWordsFile.matcher]); null if marking is off or there's nothing to mark. Off the JavaFX thread. */
    fun matcher(settings: MarkSettings = settings()): WordMatcher<RuleNote>? {
        if (!settings.enabled) return null
        val lookedUp = if (!settings.lookedUp) emptySet() else Desktop.history.lookedUpAtLeast(settings.lookedUpMin).keys
        return file().matcher(settings, lookedUp)
    }

    fun rule(settings: MarkSettings, word: String): RuleMatch? = file().rule(settings, word)

    fun deckKanji(settings: MarkSettings): DeckKanji? = file().deckKanji(settings)

    /** Syncs now, unless a sync is running; [onDone] on the JavaFX thread */
    fun sync(onDone: (Result<SyncInfo>) -> Unit = {}) {
        if (syncing) return
        syncing = true
        val profile = Desktop.activeProfile()
        executor.execute {
            val result = runCatching {
                val settings = settings(profile)
                val anki = AnkiSettings(Desktop.preferences("anki", profile))
                val config = MarkSync.Config(settings.baseQuery, settings.rules, settings.fields, settings.fieldScript, anki.source, settings.notesBatch, settings.memoryLevels)
                val synced = file(profile).sync(MarkSync(anki.client(SYNC_TIMEOUT_MS), ::runFieldScript), config)
                log("Synced ${synced.info.words} words from ${synced.info.notes} notes (${synced.info.read} read)")
                if (synced.changed) Platform.runLater { listeners.forEach { it() } }
                synced.info
            }
            syncing = false
            result.exceptionOrNull()?.let { log("Marks' sync failed: ${it.message}") }
            Platform.runLater { onDone(result) }
        }
    }

    /** Syncs when the last sync is older than the setting, if marking is on; checked every minute while Hiroi runs */
    fun syncWhenDue() {
        val timer = Executors.newSingleThreadScheduledExecutor { Thread(it, "hiroi-marks-timer").apply { isDaemon = true } }
        timer.scheduleWithFixedDelay({
            runCatching {
                val settings = settings()
                if (!settings.enabled || settings.syncMinutes <= 0 || settings.baseQuery.isBlank() && settings.fields.isEmpty()) return@runCatching
                val last = syncInfo()?.time ?: 0
                if (System.currentTimeMillis() - last > settings.syncMinutes * 60_000L) sync()
            }
        }, 5, 60, TimeUnit.SECONDS)
    }

    // ---- The field script, in a web view of its own, as on the phone ---------------------------

    private var web: WebView? = null

    private fun runFieldScript(code: String, notes: List<AnkiBackend.Note>): List<ScriptResult> {
        val script = "JSON.stringify(${FieldScriptRunner.script(code, notes)})"
        val answer = AtomicReference<String?>()
        val failure = AtomicReference<Throwable?>()
        val done = CountDownLatch(1)
        Platform.runLater {
            try {
                val view = web ?: WebView().also { web = it }
                answer.set(view.engine.executeScript(script) as? String)
            } catch (e: Throwable) {
                failure.set(e)
            }
            done.countDown()
        }
        if (!done.await(60, TimeUnit.SECONDS)) throw AnkiException("The field script didn't finish within 60 s.")
        failure.get()?.let { throw AnkiException("The field script failed: ${it.message}") }
        return FieldScriptRunner.results(answer.get())
    }
}
