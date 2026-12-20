package io.github.kvth.hiroi.marks

import io.github.kvth.hiroi.anki.AnkiConnect
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class NoteMemoryTest {
    /** A card as Anki's searches see it: FSRS stability, recall and difficulty (null without FSRS), interval and state. */
    private data class Card(
        val s: Double? = null,
        val ivl: Int = 0,
        val new: Boolean = false,
        val due: Boolean = false,
        val learn: Boolean = false,
        val r: Double? = null,
        val d: Double? = null,
    )

    private var notes: Map<Long, List<Card>> = emptyMap()
    /** Anki without FSRS's searches (before 23.10): prop:s, prop:r and prop:d are invalid */
    private var oldAnki = false
    private val searches = mutableListOf<String>()

    /** Understands the memory searches: the base filter, then the search's terms, all of which one card must match. */
    private val client = AnkiConnect(null) { body ->
        val query = JSONObject(body).getJSONObject("params").getString("query")
        searches += query
        val terms = query.removePrefix("(\"deck:Japanese\") (").removeSuffix(")").split(' ')
        if (oldAnki && terms.any { Regex("prop:[srd][<>]").containsMatchIn(it) }) {
            return@AnkiConnect JSONObject().put("result", JSONObject.NULL).put("error", "invalid search").toString()
        }
        fun Card.matches(term: String): Boolean {
            val m = Regex("""prop:(\w+)(>=|<|>)([\d.]+)""").matchEntire(term)
            if (m != null) {
                val (prop, op, number) = m.destructured
                val value = when (prop) { "s" -> s; "r" -> r; "d" -> d; else -> ivl.toDouble() } ?: return false
                return when (op) { ">=" -> value >= number.toDouble(); "<" -> value < number.toDouble(); else -> value > number.toDouble() }
            }
            return when (term) { "-is:new" -> !new; "is:due" -> due; "is:learn" -> learn; else -> error("unknown search $term") }
        }
        val found = notes.filter { (_, cards) -> cards.any { card -> terms.all { card.matches(it) } } }.keys
        JSONObject().put("result", JSONArray(found.toList())).put("error", JSONObject.NULL).toString()
    }

    private fun search(ids: Set<Long> = notes.keys) = NoteMemory.search(client, "\"deck:Japanese\"", ids)

    @Test
    fun aNotesLevelIsItsLeastKnownStudiedCards() {
        notes = mapOf(
            1L to listOf(Card(s = 6.9)),
            2L to listOf(Card(s = 7.0)),
            3L to listOf(Card(s = 100.0), Card(s = 25.0)), // recognition and recall: the recall card counts
            4L to listOf(Card(s = 400.0), Card(new = true)), // a recall card not studied yet doesn't count
            5L to listOf(Card(new = true)),
        )
        val memory = search()
        assertEquals(0, memory.getValue(1).level)
        assertEquals(1, memory.getValue(2).level)
        assertEquals(2, memory.getValue(3).level)
        assertEquals(5, memory.getValue(4).level)
        assertFalse(memory.getValue(4).byInterval)
        assertNull("only new cards: nothing known", memory[5])
        // Only the notes asked about
        assertEquals(setOf(1L, 2L), search(setOf(1L, 2L, 9L)).keys)
    }

    @Test
    fun saysWhatElseTheSearchesFound() {
        notes = mapOf(
            1L to listOf(Card(s = 30.0, due = true, r = 0.82, d = 0.8)),
            2L to listOf(Card(s = 2.0, learn = true, r = 0.6)),
            3L to listOf(Card(s = 200.0, r = 0.97, d = 0.3)),
        )
        val memory = search()
        assertEquals(NoteMemory(2, due = true, recallLow = true, hard = true), memory.getValue(1))
        assertEquals(NoteMemory(0, learning = true, recallLow = true, recallVeryLow = true), memory.getValue(2))
        assertEquals(NoteMemory(4), memory.getValue(3))
        assertEquals(11, searches.size)
    }

    @Test
    fun withoutFsrsItsByIntervalWithoutRecallOrDifficulty() {
        notes = mapOf(
            1L to listOf(Card(ivl = 3, due = true)),
            2L to listOf(Card(ivl = 90)),
            3L to listOf(Card(new = true)), // interval 0, but new
        )
        val memory = search()
        assertEquals(NoteMemory(0, byInterval = true, due = true), memory.getValue(1))
        assertEquals(NoteMemory(3, byInterval = true), memory.getValue(2))
        assertNull(memory[3])
        assertTrue(searches.none { "prop:r" in it || "prop:d" in it })
        assertEquals(14, searches.size)
        // Anki without FSRS's searches: theirs fail, so by interval too
        oldAnki = true
        searches.clear()
        assertEquals(memory, search())
        assertEquals(14, searches.size)
    }

    @Test
    fun keepsAsJson() {
        for (memory in listOf(NoteMemory(3, due = true, hard = true), NoteMemory(null, byInterval = true, learning = true), NoteMemory(5, recallLow = true, recallVeryLow = true))) {
            assertEquals(memory, NoteMemory.fromJson(JSONArray(memory.toJson().toString())))
        }
    }

    @Test
    fun levelSearchesCoverEveryDayOnce() {
        assertEquals(
            listOf("prop:s<7", "prop:s>=7 prop:s<21", "prop:s>=21 prop:s<60", "prop:s>=60 prop:s<180", "prop:s>=180 prop:s<365", "prop:s>=365"),
            NoteMemory.levelSearches(byInterval = false),
        )
        assertEquals("-is:new prop:ivl>=7 prop:ivl<21", NoteMemory.levelSearches(byInterval = true)[1])
    }
}
