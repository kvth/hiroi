package io.github.kvth.hiroi.anki

import io.github.kvth.hiroi.anki.DeckDuplicates.Duplicate
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

class DeckDuplicatesTest {
    private val format = CardFormat(
        deck = "Mining", model = "Vocab",
        fields = linkedMapOf("Word" to "{expression}", "Meaning" to "{glossary}", "Context" to ""),
    )

    private fun note(id: Long, word: String, context: String = "", model: String = "Vocab") =
        AnkiBackend.Note(id, linkedMapOf("Word" to word, "Meaning" to "", "Context" to context), model)

    @Test
    fun notesWithTheSameWordAreDuplicates() {
        val notes = listOf(note(1, "友達"), note(2, "食べる"), note(3, "友達"), note(4, "いつ"))
        assertEquals(listOf(Duplicate("友達", "", listOf(1, 3))), DeckDuplicates.of(notes, format))
    }

    @Test
    fun theWordIsComparedWithoutHtmlOrFurigana() {
        val notes = listOf(note(1, "<b>友達</b>"), note(2, "友達[ともだち]"), note(3, "友達&nbsp;"))
        assertEquals(listOf(Duplicate("友達", "", listOf(1, 2, 3))), DeckDuplicates.of(notes, format))
    }

    @Test
    fun emptyFirstFieldsAreNoDuplicates() {
        assertEquals(emptyList<Duplicate>(), DeckDuplicates.of(listOf(note(1, ""), note(2, "<br>")), format))
    }

    @Test
    fun withAContextFieldOnlyTheSameContextDuplicates() {
        val notes = listOf(note(1, "掛ける", "hang"), note(2, "掛ける", "multiply"), note(3, "掛ける", " hang "), note(4, "掛ける", "multiply"))
        // The context field unset: all four are one word's
        assertEquals(listOf(Duplicate("掛ける", "", listOf(1, 2, 3, 4))), DeckDuplicates.of(notes, format))
        assertEquals(
            listOf(Duplicate("掛ける", "hang", listOf(1, 3)), Duplicate("掛ける", "multiply", listOf(2, 4))),
            DeckDuplicates.of(notes, format.copy(contextField = "Context")),
        )
    }

    @Test
    fun unseenAreThoseWithANoteNotHidden() {
        val friend = Duplicate("友達", "", listOf(1, 3))
        val when_ = Duplicate("いつ", "", listOf(4, 5))
        assertEquals(listOf(when_), DeckDuplicates.unseen(listOf(friend, when_), setOf(1, 3)))
        // A third note for a word hidden before
        assertEquals(listOf(friend.copy(ids = listOf(1, 3, 6))), DeckDuplicates.unseen(listOf(friend.copy(ids = listOf(1, 3, 6))), setOf(1, 3)))
    }

    @Test
    fun findSearchesTheDeckAndNoteType() {
        val queries = mutableListOf<String>()
        val anki = AnkiConnect(null) { body ->
            val request = JSONObject(body)
            val params = request.getJSONObject("params")
            val result: Any = when (request.getString("action")) {
                "findNotes" -> JSONArray(listOf(1L, 2L)).also { queries += params.getString("query") }
                "notesInfo" -> JSONArray((0 until params.getJSONArray("notes").length()).map { i ->
                    JSONObject().put("noteId", params.getJSONArray("notes").getLong(i)).put("modelName", "Vocab")
                        .put("fields", JSONObject().put("Word", JSONObject().put("value", "友達").put("order", 0)))
                })
                else -> error("unexpected action")
            }
            JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
        }
        assertEquals(listOf(Duplicate("友達", "", listOf(1, 2))), DeckDuplicates.find(anki, format))
        DeckDuplicates.find(anki, format.copy(checkAllModels = true))
        assertEquals(listOf("\"deck:Mining\" \"note:Vocab\"", "\"deck:Mining\""), queries)
        // Nothing to ask without a deck
        assertEquals(emptyList<Duplicate>(), DeckDuplicates.find(anki, format.copy(deck = "")))
        assertEquals(2, queries.size)
    }
}
