package io.github.kvth.hiroi.marks

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.japanese.Japanese
import io.github.kvth.hiroi.settings.Profiles
import io.github.kvth.hiroi.settings.activeProfile
import io.github.kvth.hiroi.stats.LookupHistory
import io.github.kvth.hiroi.stats.get
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.Executors

/**
 * The words from Anki to mark, kept in a file between syncs, and the matcher made from them; each
 * settings profile has its own. Syncs run one at a time on their own thread and outlive the
 * screen that started them.
 */
object KnownWords {
    private const val TAG = "HiroiMarks"
    private const val SYNC_TIMEOUT_MS = 60_000

    private val executor = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())

    /** What's known about a profile's words: each profile has its own rules and Anki settings, so its own words. */
    private class State {
        var loaded = false
        var dict: Map<String, List<RuleNote>> = emptyMap()
        /** The words of [dict] in the notes' chosen fields, without the field script's ([MarkSync.Result.fieldDict]) */
        var fieldDict: Map<String, List<RuleNote>> = emptyMap()
        var dictVersion = 0
        /** How well each note is known ([NoteMemory]), by note id */
        var memory: Map<Long, NoteMemory> = emptyMap()
        var info: SyncInfo? = null
        var matcherKey: Any? = null
        var matcher: WordMatcher<RuleNote>? = null
        var deckKey: Any? = null
        var deck: DeckKanji? = null
        var wordNotesVersion = -1
        var wordNotes: WordNotes? = null
        var syncing = false
        val waiting = mutableListOf<(kotlin.Result<SyncInfo>) -> Unit>()
    }

    private val states = HashMap<Int, State>()

    @Synchronized
    private fun state(profile: Int) = states.getOrPut(profile, ::State)

    /** Called on the main thread when a sync changed the word list. */
    val listeners = CopyOnWriteArrayList<() -> Unit>()

    private fun dictFile(context: Context, profile: Int) = File(context.filesDir, Profiles.file("marks", profile) + ".json")
    private fun cacheFile(context: Context, profile: Int) = File(context.filesDir, Profiles.file("marks-notes", profile) + ".json")

    @Synchronized
    private fun load(context: Context, profile: Int): State {
        val state = state(profile)
        if (state.loaded) return state
        state.loaded = true
        val file = dictFile(context, profile)
        if (!file.exists()) return state
        runCatching {
            val json = JSONObject(file.readText())
            state.info = json.optJSONObject("syncInfo")?.let(SyncInfo::fromJson)
            state.dict = parseDict(json.getJSONObject("dict"))
            // Synced before they were kept apart: all of them, until the next sync
            state.fieldDict = json.optJSONObject("fieldDict")?.let(::parseDict) ?: state.dict
            state.memory = json.optJSONObject("memory")?.let(::parseMemory).orEmpty()
        }.onFailure { Log.w(TAG, "Couldn't read the marked words", it) }
        return state
    }

    @Synchronized
    fun syncInfo(context: Context, profile: Int = context.activeProfile()): SyncInfo? = load(context, profile).info

    /** Whether [word] is among [profile]'s words from Anki, in either kana for a kana word. Call it off the main thread. */
    @Synchronized
    fun inAnki(context: Context, word: String, profile: Int = context.activeProfile()): Boolean = inAnki(load(context, profile).dict, word)

    private fun inAnki(dict: Map<String, *>, word: String) =
        word in dict || Japanese.isKanaOnly(word) && (Japanese.toHiragana(word) in dict || Japanese.toKatakana(word) in dict)

    /**
     * A word's rule ([rule]): the note's [spelling], how well the note is known as of the last sync, if it was searched,
     * and [formOf], the note's own word when it has [spelling] only as one of the field script's spellings (ほぐす of 解す)
     */
    data class RuleMatch(val rule: MarkRule, val spelling: String, val memory: NoteMemory?, val formOf: String? = null)

    /**
     * The first enabled rule (top to bottom) that one of [word]'s notes matches, and the note's
     * spelling: [word], or with [MarkSettings.kanaVariants] a kana word in the other kana, as the
     * marks match it. A note with the word in its fields before one with it as a form ([WordNotes]).
     * Null if none. Call it off the main thread.
     */
    @Synchronized
    fun rule(context: Context, settings: MarkSettings, word: String, profile: Int = context.activeProfile()): RuleMatch? {
        val state = load(context, profile)
        val rules = settings.rules.filter { it.enabled }
        val variants = if (settings.kanaVariants && Japanese.isKanaOnly(word)) listOf(Japanese.toHiragana(word), Japanese.toKatakana(word)) else emptyList()
        if (state.wordNotesVersion != state.dictVersion || state.wordNotes == null) {
            state.wordNotes = WordNotes(state.dict, state.fieldDict)
            state.wordNotesVersion = state.dictVersion
        }
        val found = state.wordNotes!!.find((listOf(word) + variants).distinct(), rules.map { it.id }) ?: return null
        return RuleMatch(rules.first { it.id == found.rule }, found.spelling, state.memory[found.note], found.formOf)
    }

    /** The words for the looked-up mark ([MarkSettings.lookedUp]): looked up often enough, no card added and not in [dict] */
    private fun lookedUpWords(context: Context, settings: MarkSettings, dict: Map<String, *>): Set<String> {
        if (!settings.lookedUp) return emptySet()
        return LookupHistory.get(context).lookedUpAtLeast(settings.lookedUpMin).keys.filterTo(HashSet()) { !inAnki(dict, it) }
    }

    /**
     * The matcher for the enabled rules, each word with the first of them (top to bottom) that
     * one of its notes matched, and for the looked-up mark (rule [MarkSettings.LOOKED_UP], note
     * -1); null if there's nothing to mark. Reads the files the first time, so call it off the
     * main thread.
     */
    @Synchronized
    fun matcher(context: Context, settings: MarkSettings, profile: Int = context.activeProfile()): WordMatcher<RuleNote>? {
        val state = load(context, profile)
        val rules = settings.rules.filter { it.enabled }.map { it.id }
        val options = settings.matcherOptions
        val lookedUp = lookedUpWords(context, settings, state.dict)
        val key = listOf(state.dictVersion, rules, options, lookedUp)
        if (key != state.matcherKey) {
            val rank = rules.withIndex().associate { (i, id) -> id to i }
            val entries = HashMap<String, RuleNote>()
            for ((word, matches) in state.dict) {
                matches.filter { it.ruleId in rank }.minByOrNull { rank.getValue(it.ruleId) }?.let { entries[word] = it }
            }
            for (word in lookedUp) entries[word] = RuleNote(MarkSettings.LOOKED_UP, -1)
            state.matcher = if (entries.isEmpty()) null else WordMatcher(entries, options)
            state.matcherKey = key
        }
        return state.matcher
    }

    /** The words from Anki in [text], in their rules' colours, and the looked-up ones; none where marking is off for [app]. Call it off the main thread. */
    /**
     * The words you have in Anki by their kanji ([DeckKanji]), by the enabled rules, for the
     * kanji page and the kanji cards' "In your deck"; null if the marks never synced.
     */
    fun deckKanji(context: Context, settings: MarkSettings, profile: Int = context.activeProfile()): DeckKanji? {
        val state = load(context, profile)
        if (state.info == null) return null
        val rules = settings.rules.filter { it.enabled }.map { it.id }
        synchronized(state) {
            val key = listOf(state.dictVersion, rules)
            if (key != state.deckKey) {
                state.deck = DeckKanji(state.fieldDict, rules)
                state.deckKey = key
            }
            return state.deck
        }
    }

    fun marksIn(context: Context, text: String, app: String? = null): List<MarkedTextView.Mark> {
        val profile = context.activeProfile()
        val settings = MarkSettings(context, profile)
        if (settings.isOffFor(app)) return emptyList()
        val matcher = matcher(context, settings, profile) ?: return emptyList()
        val colors = settings.markColors
        return matcher.find(text).mapNotNull { m -> colors[m.entry.ruleId]?.let { MarkedTextView.Mark(m.start, m.end, it, m.entry.ruleId) } }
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
        val state = state(profile)
        synchronized(this) {
            state.waiting += onDone
            if (state.syncing) return
            state.syncing = true
        }
        executor.execute {
            val result = runCatching { runSync(app, profile) }
            val callbacks = synchronized(this) {
                state.syncing = false
                state.waiting.toList().also { state.waiting.clear() }
            }
            main.post { callbacks.forEach { it(result) } }
        }
    }

    /** Gives profile [to] the words of profile [from] (a copy of it, with the same rules and Anki settings) */
    fun copy(context: Context, from: Int, to: Int) {
        for (file in listOf(::dictFile, ::cacheFile)) {
            file(context, from).takeIf { it.exists() }?.copyTo(file(context, to), overwrite = true)
        }
        synchronized(this) { states.remove(to) }
    }

    /** Forgets [profile]'s words (it was removed). */
    fun remove(context: Context, profile: Int) {
        synchronized(this) { states.remove(profile) }
        dictFile(context, profile).delete()
        cacheFile(context, profile).delete()
    }

    private fun runSync(context: Context, profile: Int): SyncInfo {
        val state = load(context, profile)
        val settings = MarkSettings(context, profile)
        val anki = AnkiSettings(context, profile)
        val config = MarkSync.Config(settings.baseQuery, settings.rules, settings.fields, settings.fieldScript, anki.source, settings.notesBatch, settings.memoryLevels)
        val cache = runCatching { cacheFile(context, profile).takeIf { it.exists() }?.readText()?.let { MarkSync.NoteCache.fromJson(JSONObject(it)) } }.getOrNull()
        val result = FieldScript(context).use { script ->
            MarkSync(anki.client(SYNC_TIMEOUT_MS), script::run).run(config, cache)
        }
        cacheFile(context, profile).writeText(result.cache.toJson().toString())
        val changed = synchronized(this) {
            val changed = result.dict != state.dict || result.fieldDict != state.fieldDict
            if (changed) {
                state.dict = result.dict
                state.fieldDict = result.fieldDict
                state.dictVersion++
            }
            state.info = result.info
            state.memory = result.memory
            changed
        }
        val memory = JSONObject().apply { for ((id, m) in result.memory) put(id.toString(), m.toJson()) }
        dictFile(context, profile).writeText(
            JSONObject().put("syncInfo", result.info.toJson()).put("dict", dictJson(result.dict)).put("fieldDict", dictJson(result.fieldDict)).put("memory", memory).toString(),
        )
        val searched = if (config.memory) ", memory of ${result.memory.size} notes in ${result.memoryMs} ms" else ""
        Log.i(TAG, "Synced ${result.info.words} words from ${result.info.notes} notes (${result.info.read} read$searched)")
        if (changed) main.post { listeners.forEach { it() } }
        return result.info
    }

    private fun dictJson(dict: Map<String, List<RuleNote>>): JSONObject {
        val out = JSONObject()
        for ((word, matches) in dict) out.put(word, JSONArray(matches.map { JSONArray().put(it.ruleId).put(it.noteId) }))
        return out
    }

    private fun parseMemory(json: JSONObject): Map<Long, NoteMemory> {
        val out = HashMap<Long, NoteMemory>()
        for (id in json.keys()) runCatching { out[id.toLong()] = NoteMemory.fromJson(json.getJSONArray(id)) }
        return out
    }

    private fun parseDict(json: JSONObject): Map<String, List<RuleNote>> {
        val out = HashMap<String, List<RuleNote>>()
        for (word in json.keys()) {
            val matches = json.getJSONArray(word)
            out[word] = List(matches.length()) { i -> matches.getJSONArray(i).let { RuleNote(it.getString(0), it.getLong(1)) } }
        }
        return out
    }
}
