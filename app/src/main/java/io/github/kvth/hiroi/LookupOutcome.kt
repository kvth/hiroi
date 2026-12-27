package io.github.kvth.hiroi

import io.github.kvth.hiroi.anki.Furigana
import org.json.JSONArray
import org.json.JSONObject

/**
 * What a lookup through the Rust core's session ([DictionaryLookup]) came to: a message, or
 * results found, which stay in the Rust (the app hands them back by [Found.handle] to show
 * them). As rust/crates/hiroi-android/src/outcome.rs writes them; positions are in the text
 * looked up, as Kotlin's String indices.
 */
sealed interface LookupOutcome {
    data class Message(val text: String) : LookupOutcome

    /**
     * Results found: the word at [start] to [end] of the text, the first result's word [term]
     * (null if only kanji were found), its kanji that have a card ([cardKanji]), the rule of its
     * mark ([rule]), and the word in short ([brief], for the overlay's sheet; null when the
     * results didn't ask for it or have nothing to show)
     */
    class Found(
        val handle: Long,
        val start: Int,
        val end: Int,
        val term: Term?,
        val cardKanji: List<String>,
        val rule: Rule?,
        val brief: ResultBrief?,
    ) : LookupOutcome

    /** A result's word: as it's written, read, as it was in the text ([source]) and how it's conjugated ([inflections]) */
    data class Term(val expression: String, val reading: String, val source: String, val inflections: List<String>)

    /** The mark rule a word's note in Anki matches first: its colour and short name (WordRule.shortName) */
    data class Rule(val color: Int, val shortName: String?)

    companion object {
        fun of(json: String): LookupOutcome {
            val o = JSONObject(json)
            if (o.optString("type") == "message") return Message(o.optString("text"))
            val term = o.optJSONObject("term")?.let { t ->
                Term(t.optString("expression"), t.optString("reading"), t.optString("source"), t.optJSONArray("inflections").strings())
            }
            val rule = o.optJSONObject("rule")?.let { r -> Rule(r.optInt("color"), r.optString("shortName").takeIf { !r.isNull("shortName") }) }
            val brief = o.optJSONObject("brief")?.let { b ->
                val meanings = b.optJSONArray("meanings") ?: JSONArray()
                ResultBrief(
                    b.optString("headword"),
                    b.optString("reading"),
                    List(meanings.length()) { i -> meanings.getJSONArray(i).let { m -> ResultBrief.Meaning(m.optString(0), m.optString(1).takeIf { !m.isNull(1) }) } },
                    b.optInt("rank").takeIf { !b.isNull("rank") },
                    b.optInt("kanaRank").takeIf { !b.isNull("kanaRank") },
                )
            }
            return Found(o.getLong("handle"), o.optInt("start"), o.optInt("end"), term, o.optJSONArray("cardKanji").strings(), rule, brief)
        }

        /** Lines of words with their readings, as the Rust's parse gives them */
        fun segments(json: String): List<List<Furigana.Segment>> {
            val lines = JSONArray(json)
            return List(lines.length()) { i ->
                val line = lines.getJSONArray(i)
                List(line.length()) { j -> line.getJSONArray(j).let { s -> Furigana.Segment(s.optString(0), s.optString(1).takeIf { !s.isNull(1) }) } }
            }
        }

        private fun JSONArray?.strings(): List<String> = if (this == null) emptyList() else List(length()) { optString(it) }
    }
}
