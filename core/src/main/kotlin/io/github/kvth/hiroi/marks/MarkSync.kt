package io.github.kvth.hiroi.marks

import io.github.kvth.hiroi.anki.AnkiBackend
import io.github.kvth.hiroi.anki.AnkiException
import org.json.JSONArray
import org.json.JSONObject

/** What a field script gave for one note: [words], or the [error] it threw. */
data class ScriptResult(val words: List<String>? = null, val error: String? = null)

/** The note id that a word got its colour from, by rule. */
data class RuleNote(val ruleId: String, val noteId: Long)

data class SyncInfo(val notes: Int, val words: Int, val read: Int, val time: Long, val signature: String) {
    fun toJson(): JSONObject = JSONObject().put("notes", notes).put("words", words).put("read", read).put("time", time).put("signature", signature)

    companion object {
        fun fromJson(o: JSONObject) = SyncInfo(o.getInt("notes"), o.getInt("words"), o.optInt("read"), o.getLong("time"), o.getString("signature"))
    }
}

/**
 * Reads the words to mark from Anki, as AnkiMark's sync does: every rule's search runs each time
 * (cards change state with every review), while note words are cached, so only notes that are new
 * or edited since the last sync are read. Without notesModTime (AnkiConnect Android) only new
 * notes are read, plus everything once a day.
 */
class MarkSync(
    private val client: AnkiBackend,
    /** Runs the field script on a batch of notes; one result per note. */
    private val runScript: (code: String, notes: List<AnkiBackend.Note>) -> List<ScriptResult>,
) {
    data class Config(
        val baseQuery: String,
        val rules: List<MarkRule>,
        val fields: List<String>,
        val fieldScript: String,
        /** Which Anki the notes come from ([io.github.kvth.hiroi.anki.AnkiSettings.source]) */
        val ankiSource: String,
        val notesBatch: Int = 100,
        /** Search how well each note is known too ([NoteMemory]) */
        val memory: Boolean = false,
    )

    /** A note's [words]: the first [fields] of them from its chosen fields, the rest the field script's; -1 when not known (cached before it was kept) */
    data class CachedNote(val mod: Long, val words: List<String>, val fields: Int = words.size)

    data class NoteCache(val source: String, val fullAt: Long, val notes: Map<Long, CachedNote>) {
        fun toJson(): JSONObject {
            val notes = JSONObject()
            for ((id, note) in this.notes) notes.put(id.toString(), JSONObject().put("mod", note.mod).put("words", JSONArray(note.words)).put("fields", note.fields))
            return JSONObject().put("source", source).put("fullAt", fullAt).put("notes", notes)
        }

        companion object {
            fun fromJson(o: JSONObject): NoteCache {
                val notes = o.getJSONObject("notes")
                val map = HashMap<Long, CachedNote>()
                for (id in notes.keys()) {
                    val n = notes.getJSONObject(id)
                    val words = n.getJSONArray("words")
                    map[id.toLong()] = CachedNote(n.getLong("mod"), List(words.length()) { words.getString(it) }, n.optInt("fields", -1))
                }
                return NoteCache(o.getString("source"), o.getLong("fullAt"), map)
            }
        }
    }

    /**
     * [dict]: every word with one entry per rule it matched; all rules, so toggling and reordering
     * needs no sync. [fieldDict]: the same for the words in the notes' chosen fields only, without
     * the field script's (a word's other spellings). [memory]: how well each note is known, with
     * [Config.memory], and how long its searches took.
     */
    data class Result(
        val dict: Map<String, List<RuleNote>>,
        val info: SyncInfo,
        val cache: NoteCache,
        val fieldDict: Map<String, List<RuleNote>>,
        val memory: Map<Long, NoteMemory> = emptyMap(),
        val memoryMs: Long = 0,
    )

    fun run(config: Config, cache: NoteCache?, now: Long = System.currentTimeMillis()): Result {
        val rulesByNote = LinkedHashMap<Long, MutableList<String>>()
        for (rule in config.rules) {
            for (id in findRuleNotes(config.baseQuery, rule)) rulesByNote.getOrPut(id) { mutableListOf() } += rule.id
        }
        val ids = rulesByNote.keys.toList()
        val memoryStart = System.nanoTime()
        val memory = if (config.memory) NoteMemory.search(client, config.baseQuery, ids.toSet()) else emptyMap()
        val memoryMs = (System.nanoTime() - memoryStart) / 1_000_000

        // A changed field list, field script or Anki invalidates every cached note.
        val script = config.fieldScript.trim()
        val source = JSONArray().put(config.ankiSource.trim()).put(JSONArray(config.fields.sorted())).apply { if (script.isNotEmpty()) put(script) }.toString()
        val mods = client.notesModTime(ids)
        val fresh = cache != null && cache.source == source && (mods != null || now - cache.fullAt < FULL_REREAD_MS)
        val cached = if (fresh) cache!!.notes else emptyMap()
        val fullAt = if (fresh) cache!!.fullAt else now
        val notes = HashMap<Long, CachedNote>()
        val stale = mutableListOf<Long>()
        for (id in ids) {
            val hit = cached[id]
            if (hit != null && hit.fields >= 0 && (mods == null || hit.mod == mods[id])) notes[id] = hit else stale += id
        }
        val batch = config.notesBatch.coerceIn(10, 1000)
        for (chunk in stale.chunked(batch)) {
            val read = client.notesInfo(chunk, batch)
            val scripted = if (script.isNotEmpty()) runScript(script, read) else emptyList()
            read.forEachIndexed { i, note ->
                val r = scripted.getOrNull(i)
                if (r?.error != null) throw AnkiException("Field script failed on note ${note.id}: ${r.error}")
                // The fields' words come first in a note's words
                notes[note.id] = CachedNote(mods?.get(note.id) ?: note.mod, noteWords(note, config.fields, r?.words.orEmpty()), noteWords(note, config.fields).size)
            }
        }

        val dict = LinkedHashMap<String, MutableList<RuleNote>>()
        val fieldDict = LinkedHashMap<String, MutableList<RuleNote>>()
        for (id in ids) {
            val note = notes[id] ?: continue
            for ((i, word) in note.words.withIndex()) {
                for (into in if (i < note.fields) listOf(dict, fieldDict) else listOf(dict)) {
                    val entry = into.getOrPut(word) { mutableListOf() }
                    for (rule in rulesByNote.getValue(id)) if (entry.none { it.ruleId == rule }) entry += RuleNote(rule, id)
                }
            }
        }
        val info = SyncInfo(
            ids.size, dict.size, stale.size, now,
            MarkSettings.syncSignature(config.baseQuery, config.rules, config.fields, config.fieldScript, config.memory),
        )
        return Result(dict, info, NoteCache(source, fullAt, notes), fieldDict, memory, memoryMs)
    }

    /** Note count per rule id, or the search's error, for the settings screen. */
    fun checkRules(base: String, rules: List<MarkRule>): Map<String, kotlin.Result<Int>> =
        rules.associate { rule -> rule.id to runCatching { findRuleNotes(base, rule).size } }

    private fun findRuleNotes(base: String, rule: MarkRule): List<Long> {
        val query = MarkSettings.ruleQuery(base, rule.query)
            ?: throw AnkiException("Rule \"${rule.name}\" has no search and there is no base filter.")
        return try {
            client.findNotes(query)
        } catch (e: AnkiException) {
            // Anki wraps parts of its messages in invisible bidi isolate marks.
            throw AnkiException("Rule \"${rule.name}\": ${e.message.orEmpty().replace(Regex("[⁦-⁩]"), "")}")
        }
    }

    companion object {
        private const val FULL_REREAD_MS = 24 * 60 * 60 * 1000L

        /** A note's words: its chosen fields (or, having none of them, its first field) plus the field script's. */
        fun noteWords(note: AnkiBackend.Note, fields: List<String>, scriptWords: List<String> = emptyList()): List<String> {
            var values = fields.mapNotNull { note.fields[it] }
            if (values.isEmpty()) values = listOfNotNull(note.fields.values.firstOrNull())
            return (values + scriptWords).flatMap(NoteWords::extractWords).distinct()
        }
    }
}
