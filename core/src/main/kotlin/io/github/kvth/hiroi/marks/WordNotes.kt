package io.github.kvth.hiroi.marks

/**
 * A word's note for its Anki tag in the results, from the marks' sync: [dict], every word of the
 * notes, and [fieldDict], those in their chosen fields ([MarkSync.Result]). A note with the word
 * in its fields comes first; else a note that has it only as one of the spellings the field script
 * adds (ほぐす of 解す), which isn't a note of the word as written, so the tag says whose it is.
 */
class WordNotes(private val dict: Map<String, List<RuleNote>>, private val fieldDict: Map<String, List<RuleNote>>) {
    /** The note's [rule] and [note]; [spelling], the word as the note has it; [formOf], the note's own word when [spelling] is only a form of it */
    data class Found(val rule: String, val note: Long, val spelling: String, val formOf: String? = null)

    /** Each note's own word: the first of its fields' words */
    private val noteWord: Map<Long, String> by lazy {
        HashMap<Long, String>().apply { for ((word, notes) in fieldDict) for (note in notes) putIfAbsent(note.noteId, word) }
    }

    /**
     * The first of [rules] (the one that counts most first) that a note of one of [spellings] (the
     * word, then the same in the other kana) matches, its fields' words before the field script's.
     */
    fun find(spellings: List<String>, rules: List<String>): Found? {
        for (fields in listOf(true, false)) {
            for (spelling in spellings) {
                val notes = (if (fields) fieldDict else dict)[spelling] ?: continue
                val rule = rules.firstOrNull { rule -> notes.any { it.ruleId == rule } } ?: continue
                val note = notes.first { it.ruleId == rule }.noteId
                // A form with no note to name (synced before the fields' words were kept apart) is as good as the note's word
                return Found(rule, note, spelling, if (fields) null else noteWord[note]?.takeIf { it != spelling })
            }
        }
        return null
    }
}
