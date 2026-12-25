package io.github.kvth.hiroi.marks

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import io.github.kvth.hiroi.HiroiNative
import io.github.kvth.hiroi.RustCore
import io.github.kvth.hiroi.StoreBridge
import io.github.kvth.hiroi.anki.AnkiBridge
import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.settings.activeProfile
import io.github.kvth.hiroi.settings.preferences
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.Executors

/**
 * The words from Anki to mark, each settings profile's, which the Rust core keeps between syncs
 * and finds in text (rust/crates/hiroi-android/src/marks.rs). Syncs run one at a time on their own
 * thread and outlive the screen that started them; Anki is asked through [AnkiBridge], the field
 * script runs in a WebView ([FieldScript]). The results' rules of words and kanji the Rust's
 * lookups find themselves.
 */
object KnownWords {
    private const val TAG = "HiroiMarks"
    private const val SYNC_TIMEOUT_MS = 60_000

    private val executor = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())

    /** The profiles syncing now, and who waits for each one's sync */
    private val waiting = HashMap<Int, MutableList<(kotlin.Result<SyncInfo>) -> Unit>>()

    /** Called on the main thread when a sync changed the word list. */
    val listeners = CopyOnWriteArrayList<() -> Unit>()

    /** A word from Anki (or looked up often) found in a text: where, which, its rule and its note (-1 for none) */
    class Match(val start: Int, val end: Int, val word: String, val ruleId: String, val noteId: Long)

    /** [value] as JSON */
    private fun json(value: Any): String = JSONArray().put(value).toString().removeSurrounding("[", "]")

    private fun run(context: Context, profile: Int, kind: String, args: Any = JSONObject.NULL): String? {
        RustCore.start(context)
        return HiroiNative.marksRun(kind, profile, marks(context, profile), anki(context, profile), json(args))
    }

    internal fun marks(context: Context, profile: Int) = StoreBridge(context.preferences("marks", profile))

    internal fun anki(context: Context, profile: Int) = StoreBridge(context.preferences("anki", profile))

    /** The last sync's; null if [profile]'s words never synced */
    fun syncInfo(context: Context, profile: Int = context.activeProfile()): SyncInfo? =
        run(context, profile, "syncInfo")?.let { SyncInfo.fromJson(JSONObject(it)) }

    /** What [profile]'s settings a sync reads come to now: a sync whose [SyncInfo.signature] differs was of other settings */
    fun signature(context: Context, profile: Int = context.activeProfile()): String = JSONArray("[" + run(context, profile, "signature") + "]").getString(0)

    /** Whether each of [words] is among [profile]'s words from Anki, in either kana for a kana word. Call it off the main thread. */
    fun inAnki(context: Context, words: List<String>, profile: Int = context.activeProfile()): List<Boolean> {
        val answer = JSONArray(run(context, profile, "inAnki", JSONArray(words)))
        return List(answer.length()) { answer.getBoolean(it) }
    }

    /**
     * The words from Anki (in the enabled rules) and those looked up often in each of [texts];
     * null if there's nothing to mark. Reads the files the first time, so call it off the main thread.
     */
    fun find(context: Context, texts: List<String>, profile: Int = context.activeProfile()): List<List<Match>>? {
        val answer = run(context, profile, "find", JSONArray(texts)) ?: return null
        val all = JSONArray(answer)
        return List(all.length()) { i ->
            val found = all.getJSONArray(i)
            List(found.length()) { j -> found.getJSONArray(j).let { m -> Match(m.getInt(0), m.getInt(1), m.getString(2), m.getString(3), m.getLong(4)) } }
        }
    }

    /** The words from Anki in [text], in their rules' colours, and the looked-up ones; none where marking is off for [app]. Call it off the main thread. */
    fun marksIn(context: Context, text: String, app: String? = null): List<MarkedTextView.Mark> {
        val profile = context.activeProfile()
        val settings = MarkSettings(context, profile)
        if (settings.isOffFor(app)) return emptyList()
        val found = find(context, listOf(text), profile)?.single() ?: return emptyList()
        val colors = settings.markColors
        return found.mapNotNull { m -> colors[m.ruleId]?.let { MarkedTextView.Mark(m.start, m.end, it, m.ruleId) } }
    }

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
        run(context, from, "copy", JSONArray().put(from).put(to))
    }

    /** Forgets [profile]'s words (it was removed). */
    fun remove(context: Context, profile: Int) {
        run(context, profile, "remove", profile)
    }

    /**
     * What [kind] asks of [profile]'s Anki (marks.rs's ask: sync, checkRules, testNotes), Anki
     * reached as [AnkiSettings.client] does, the field script in a WebView; its JSON. Blocks.
     */
    private fun ask(context: Context, profile: Int, kind: String, args: Any = JSONObject.NULL): String {
        RustCore.start(context)
        val client = AnkiSettings(context, profile).client(SYNC_TIMEOUT_MS)
        val bridge = AnkiBridge { client }
        return FieldScript(context).use { script ->
            val kotlin = HiroiNative.Bridge { method, a ->
                when {
                    method == "fieldScript" -> script.evaluate(a)
                    method.startsWith("anki.") -> bridge.call(method.removePrefix("anki."), a)
                    else -> throw IllegalArgumentException("no such method: $method")
                }
            }
            HiroiNative.marksAsk(kind, profile, marks(context, profile), anki(context, profile), kotlin, json(args))
        }
    }

    private fun runSync(context: Context, profile: Int): SyncInfo {
        val synced = JSONObject(ask(context, profile, "sync"))
        val info = SyncInfo.fromJson(synced.getJSONObject("info"))
        val memory = if (MarkSettings(context, profile).memoryLevels) ", memory in ${synced.optLong("memoryMs")} ms" else ""
        Log.i(TAG, "Synced ${info.words} words from ${info.notes} notes (${info.read} read$memory)")
        if (synced.optBoolean("changed")) main.post { listeners.forEach { it() } }
        return info
    }

    /** How many notes each rule's search finds, or why it can't, by the rule's id. Blocks. */
    fun checkRules(context: Context, profile: Int = context.activeProfile()): Map<String, Result<Int>> {
        val o = JSONObject(ask(context, profile, "checkRules"))
        return o.keys().asSequence().associateWith { id ->
            o.optJSONObject(id)?.let { Result.failure<Int>(IllegalStateException(it.getString("error"))) } ?: Result.success(o.getInt(id))
        }
    }

    /** A note tried: its words from the fields, and the field script's (null without one) or why it failed */
    class TestedNote(val id: Long, val fields: List<String>, val script: List<String>?, val scriptError: String?)

    /** Up to 5 notes of [query], their words as a sync takes them. Blocks. */
    fun testNotes(context: Context, query: String, profile: Int = context.activeProfile()): List<TestedNote> {
        val a = JSONArray(ask(context, profile, "testNotes", query))
        fun strings(s: JSONArray) = List(s.length()) { s.getString(it) }
        return List(a.length()) { i ->
            val o = a.getJSONObject(i)
            val script = o.optJSONObject("script")
            TestedNote(o.getLong("id"), strings(o.getJSONArray("fields")), script?.optJSONArray("words")?.let(::strings), script?.takeIf { it.has("error") }?.getString("error"))
        }
    }
}
