package io.github.kvth.hiroi.marks

import io.github.kvth.hiroi.japanese.Japanese
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/**
 * A word's rule ([KnownWordsFile.rule]): the note's [spelling], how well the note is known as of the last sync, if it was searched,
 * and [formOf], the note's own word when it has [spelling] only as one of the field script's spellings (ほぐす of 解す)
 */
data class RuleMatch(val rule: MarkRule, val spelling: String, val memory: NoteMemory?, val formOf: String? = null)

/**
 * A settings profile's words from Anki to mark, kept in [dictFile] between syncs (and the notes
 * read, in [cacheFile]), and what's made from them: the matcher, the rules of words, the deck's
 * kanji. Each profile has its own rules and Anki settings, so its own words. The platform runs
 * the syncs ([sync]) and tells its screens when the words changed. Reads the files the first
 * time it's asked, so call it off the main thread.
 */
class KnownWordsFile(private val dictFile: File, private val cacheFile: File) {
    private var loaded = false
    private var dict: Map<String, List<RuleNote>> = emptyMap()
    /** The words of [dict] in the notes' chosen fields, without the field script's ([MarkSync.Result.fieldDict]) */
    private var fieldDict: Map<String, List<RuleNote>> = emptyMap()
    private var dictVersion = 0
    /** How well each note is known ([NoteMemory]), by note id */
    private var memory: Map<Long, NoteMemory> = emptyMap()
    private var info: SyncInfo? = null
    private var matcherKey: Any? = null
    private var matcher: WordMatcher<RuleNote>? = null
    private var deckKey: Any? = null
    private var deck: DeckKanji? = null
    private var wordNotesVersion = -1
    private var wordNotes: WordNotes? = null

    @Synchronized
    private fun load() {
        if (loaded) return
        loaded = true
        if (!dictFile.exists()) return
        // A file that can't be read is as none: the next sync writes it anew
        runCatching {
            val json = JSONObject(dictFile.readText())
            info = json.optJSONObject("syncInfo")?.let(SyncInfo::fromJson)
            dict = parseDict(json.getJSONObject("dict"))
            // Synced before they were kept apart: all of them, until the next sync
            fieldDict = json.optJSONObject("fieldDict")?.let(::parseDict) ?: dict
            memory = json.optJSONObject("memory")?.let(::parseMemory).orEmpty()
        }
    }

    /** The last sync, null if it never synced */
    @Synchronized
    fun syncInfo(): SyncInfo? = load().let { info }

    /** Whether [word] is among the words from Anki, in either kana for a kana word */
    @Synchronized
    fun inAnki(word: String): Boolean = load().let { inAnki(dict, word) }

    /**
     * The first enabled rule (top to bottom) that one of [word]'s notes matches, and the note's
     * spelling: [word], or with [MarkSettings.kanaVariants] a kana word in the other kana, as the
     * marks match it. A note with the word in its fields before one with it as a form ([WordNotes]).
     * Null if none.
     */
    @Synchronized
    fun rule(settings: MarkSettings, word: String): RuleMatch? {
        load()
        val rules = settings.rules.filter { it.enabled }
        val variants = if (settings.kanaVariants && Japanese.isKanaOnly(word)) listOf(Japanese.toHiragana(word), Japanese.toKatakana(word)) else emptyList()
        if (wordNotesVersion != dictVersion || wordNotes == null) {
            wordNotes = WordNotes(dict, fieldDict)
            wordNotesVersion = dictVersion
        }
        val found = wordNotes!!.find((listOf(word) + variants).distinct(), rules.map { it.id }) ?: return null
        return RuleMatch(rules.first { it.id == found.rule }, found.spelling, memory[found.note], found.formOf)
    }

    /**
     * The matcher for the enabled rules, each word with the first of them (top to bottom) that
     * one of its notes matched, and for the looked-up mark (rule [MarkSettings.LOOKED_UP], note
     * -1): those of [lookedUp] (looked up often enough, as [MarkSettings.lookedUpMin] says) not in
     * Anki. Null if there's nothing to mark.
     */
    @Synchronized
    fun matcher(settings: MarkSettings, lookedUp: Set<String> = emptySet()): WordMatcher<RuleNote>? {
        load()
        val rules = settings.rules.filter { it.enabled }.map { it.id }
        val options = settings.matcherOptions
        val notInAnki = if (settings.lookedUp) lookedUp.filterTo(HashSet()) { !inAnki(dict, it) } else emptySet()
        val key = listOf(dictVersion, rules, options, notInAnki)
        if (key != matcherKey) {
            val rank = rules.withIndex().associate { (i, id) -> id to i }
            val entries = HashMap<String, RuleNote>()
            for ((word, matches) in dict) {
                matches.filter { it.ruleId in rank }.minByOrNull { rank.getValue(it.ruleId) }?.let { entries[word] = it }
            }
            for (word in notInAnki) entries[word] = RuleNote(MarkSettings.LOOKED_UP, -1)
            matcher = if (entries.isEmpty()) null else WordMatcher(entries, options)
            matcherKey = key
        }
        return matcher
    }

    /**
     * The words you have in Anki by their kanji ([DeckKanji]), by the enabled rules, for the
     * kanji page and the kanji cards' "In your deck"; null if the marks never synced.
     */
    @Synchronized
    fun deckKanji(settings: MarkSettings): DeckKanji? {
        load()
        if (info == null) return null
        val rules = settings.rules.filter { it.enabled }.map { it.id }
        val key = listOf(dictVersion, rules)
        if (key != deckKey) {
            deck = DeckKanji(fieldDict, rules)
            deckKey = key
        }
        return deck
    }

    /** A sync's outcome: its [info], whether the words [changed], and [memoryMs], how long asking how well the notes are known took */
    class Synced(val info: SyncInfo, val changed: Boolean, val memoryMs: Long)

    /** Reads the words from Anki again with [sync] by [config], and keeps them. Asks Anki, so it takes a while. */
    fun sync(sync: MarkSync, config: MarkSync.Config): Synced {
        load()
        val cache = runCatching { cacheFile.takeIf { it.exists() }?.readText()?.let { MarkSync.NoteCache.fromJson(JSONObject(it)) } }.getOrNull()
        val result = sync.run(config, cache)
        cacheFile.parentFile?.mkdirs()
        cacheFile.writeText(result.cache.toJson().toString())
        val changed = synchronized(this) {
            val changed = result.dict != dict || result.fieldDict != fieldDict
            if (changed) {
                dict = result.dict
                fieldDict = result.fieldDict
                dictVersion++
            }
            info = result.info
            memory = result.memory
            changed
        }
        val memoryJson = JSONObject().apply { for ((id, m) in result.memory) put(id.toString(), m.toJson()) }
        dictFile.writeText(
            JSONObject().put("syncInfo", result.info.toJson()).put("dict", dictJson(result.dict)).put("fieldDict", dictJson(result.fieldDict)).put("memory", memoryJson).toString(),
        )
        return Synced(result.info, changed, result.memoryMs)
    }

    private companion object {
        fun inAnki(dict: Map<String, *>, word: String) =
            word in dict || Japanese.isKanaOnly(word) && (Japanese.toHiragana(word) in dict || Japanese.toKatakana(word) in dict)

        fun dictJson(dict: Map<String, List<RuleNote>>): JSONObject {
            val out = JSONObject()
            for ((word, matches) in dict) out.put(word, JSONArray(matches.map { JSONArray().put(it.ruleId).put(it.noteId) }))
            return out
        }

        fun parseMemory(json: JSONObject): Map<Long, NoteMemory> {
            val out = HashMap<Long, NoteMemory>()
            for (id in json.keys()) runCatching { out[id.toLong()] = NoteMemory.fromJson(json.getJSONArray(id)) }
            return out
        }

        fun parseDict(json: JSONObject): Map<String, List<RuleNote>> {
            val out = HashMap<String, List<RuleNote>>()
            for (word in json.keys()) {
                val matches = json.getJSONArray(word)
                out[word] = List(matches.length()) { i -> matches.getJSONArray(i).let { RuleNote(it.getString(0), it.getLong(1)) } }
            }
            return out
        }
    }
}
