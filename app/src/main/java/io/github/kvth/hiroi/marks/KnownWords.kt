package io.github.kvth.hiroi.marks

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.settings.Profiles
import io.github.kvth.hiroi.settings.activeProfile
import io.github.kvth.hiroi.stats.LookupHistory
import io.github.kvth.hiroi.stats.get
import java.io.File
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.Executors

/**
 * The words from Anki to mark, each settings profile's in a [KnownWordsFile] between syncs, and
 * the matcher made from them. Syncs run one at a time on their own thread and outlive the
 * screen that started them.
 */
object KnownWords {
    private const val TAG = "HiroiMarks"
    private const val SYNC_TIMEOUT_MS = 60_000

    private val executor = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())

    private val files = HashMap<Int, KnownWordsFile>()

    /** The profiles syncing now, and who waits for each one's sync */
    private val waiting = HashMap<Int, MutableList<(kotlin.Result<SyncInfo>) -> Unit>>()

    /** Called on the main thread when a sync changed the word list. */
    val listeners = CopyOnWriteArrayList<() -> Unit>()

    private fun dictFile(context: Context, profile: Int) = File(context.filesDir, Profiles.file("marks", profile) + ".json")
    private fun cacheFile(context: Context, profile: Int) = File(context.filesDir, Profiles.file("marks-notes", profile) + ".json")

    @Synchronized
    private fun file(context: Context, profile: Int): KnownWordsFile =
        files.getOrPut(profile) { KnownWordsFile(dictFile(context, profile), cacheFile(context, profile)) }

    fun syncInfo(context: Context, profile: Int = context.activeProfile()): SyncInfo? = file(context, profile).syncInfo()

    /** Whether [word] is among [profile]'s words from Anki, in either kana for a kana word. Call it off the main thread. */
    fun inAnki(context: Context, word: String, profile: Int = context.activeProfile()): Boolean = file(context, profile).inAnki(word)

    /** [word]'s rule ([KnownWordsFile.rule]). Call it off the main thread. */
    fun rule(context: Context, settings: MarkSettings, word: String, profile: Int = context.activeProfile()): RuleMatch? =
        file(context, profile).rule(settings, word)

    /**
     * The matcher for the enabled rules and the looked-up mark ([KnownWordsFile.matcher]); null if
     * there's nothing to mark. Reads the files the first time, so call it off the main thread.
     */
    fun matcher(context: Context, settings: MarkSettings, profile: Int = context.activeProfile()): WordMatcher<RuleNote>? {
        val lookedUp = if (!settings.lookedUp) emptySet() else LookupHistory.get(context).lookedUpAtLeast(settings.lookedUpMin).keys
        return file(context, profile).matcher(settings, lookedUp)
    }

    /** The words from Anki in [text], in their rules' colours, and the looked-up ones; none where marking is off for [app]. Call it off the main thread. */
    fun marksIn(context: Context, text: String, app: String? = null): List<MarkedTextView.Mark> {
        val profile = context.activeProfile()
        val settings = MarkSettings(context, profile)
        if (settings.isOffFor(app)) return emptyList()
        val matcher = matcher(context, settings, profile) ?: return emptyList()
        val colors = settings.markColors
        return matcher.find(text).mapNotNull { m -> colors[m.entry.ruleId]?.let { MarkedTextView.Mark(m.start, m.end, it, m.entry.ruleId) } }
    }

    /** The words you have in Anki by their kanji ([KnownWordsFile.deckKanji]); null if the marks never synced. */
    fun deckKanji(context: Context, settings: MarkSettings, profile: Int = context.activeProfile()): DeckKanji? =
        file(context, profile).deckKanji(settings)

    /** Syncs when the last sync is older than the setting (if marking is on at all). */
    fun syncIfDue(context: Context) {
        val profile = context.activeProfile()
        val settings = MarkSettings(context, profile)
        if (!settings.enabled || settings.syncMinutes <= 0) return
        executor.execute {
            val last = syncInfo(context, profile)?.time ?: 0
            if (System.currentTimeMillis() - last > settings.syncMinutes * 60_000L) sync(context, profile) { result ->
                result.exceptionOrNull()?.let { Log.w(TAG, "Sync failed: ${it.message}") }
            }
        }
    }

    /** Syncs [profile]'s words now, or joins its sync already running; [onDone] runs on the main thread. */
    fun sync(context: Context, profile: Int = context.activeProfile(), onDone: (kotlin.Result<SyncInfo>) -> Unit = {}) {
        val app = context.applicationContext
        synchronized(this) {
            val running = waiting[profile]
            if (running != null) {
                running += onDone
                return
            }
            waiting[profile] = mutableListOf(onDone)
        }
        executor.execute {
            val result = runCatching { runSync(app, profile) }
            val callbacks = synchronized(this) { waiting.remove(profile).orEmpty() }
            main.post { callbacks.forEach { it(result) } }
        }
    }

    /** Gives profile [to] the words of profile [from] (a copy of it, with the same rules and Anki settings) */
    fun copy(context: Context, from: Int, to: Int) {
        for (file in listOf(::dictFile, ::cacheFile)) {
            file(context, from).takeIf { it.exists() }?.copyTo(file(context, to), overwrite = true)
        }
        synchronized(this) { files.remove(to) }
    }

    /** Forgets [profile]'s words (it was removed). */
    fun remove(context: Context, profile: Int) {
        synchronized(this) { files.remove(profile) }
        dictFile(context, profile).delete()
        cacheFile(context, profile).delete()
    }

    private fun runSync(context: Context, profile: Int): SyncInfo {
        val settings = MarkSettings(context, profile)
        val anki = AnkiSettings(context, profile)
        val config = MarkSync.Config(settings.baseQuery, settings.rules, settings.fields, settings.fieldScript, anki.source, settings.notesBatch, settings.memoryLevels)
        val synced = FieldScript(context).use { script ->
            file(context, profile).sync(MarkSync(anki.client(SYNC_TIMEOUT_MS), script::run), config)
        }
        val searched = if (config.memory) ", memory in ${synced.memoryMs} ms" else ""
        Log.i(TAG, "Synced ${synced.info.words} words from ${synced.info.notes} notes (${synced.info.read} read$searched)")
        if (synced.changed) main.post { listeners.forEach { it() } }
        return synced.info
    }
}
