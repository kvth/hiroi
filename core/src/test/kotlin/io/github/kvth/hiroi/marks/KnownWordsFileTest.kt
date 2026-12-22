package io.github.kvth.hiroi.marks

import io.github.kvth.hiroi.anki.AnkiConnect
import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.settings.MemoryStore
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.file.Files

class KnownWordsFileTest {
    private val folder = Files.createTempDirectory("hiroi-marks").toFile()
    private fun file() = KnownWordsFile(folder.resolve("marks.json"), folder.resolve("marks-notes.json"))

    /** 食べる learning (not new), 使う new */
    private val client = AnkiConnect(null) { body ->
        val request = JSONObject(body)
        val params = request.getJSONObject("params")
        val words = mapOf(1L to ("食べる" to false), 2L to ("使う" to true))
        val result: Any = when (request.getString("action")) {
            "findNotes" -> {
                val query = params.getString("query")
                JSONArray(words.filter { (_, w) -> if ("-is:new" in query) !w.second else if ("is:new" in query) w.second else true }.keys.toList())
            }
            "notesModTime" -> JSONArray(words.keys.map { JSONObject().put("noteId", it).put("mod", 10) })
            "notesInfo" -> {
                val ids = params.getJSONArray("notes")
                JSONArray((0 until ids.length()).map { i ->
                    val id = ids.getLong(i)
                    JSONObject().put("noteId", id).put("modelName", "Vocab").put("tags", JSONArray()).put("mod", 10)
                        .put("fields", JSONObject().put("Word", JSONObject().put("value", words.getValue(id).first).put("order", 0)))
                })
            }
            else -> JSONArray()
        }
        JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
    }

    private val rules = listOf(MarkRule("learning", "Learning", "-is:new", "#ffa600"), MarkRule("new", "New", "is:new", "#408cff"))
    private val settings = MarkSettings(MemoryStore(), AnkiSettings(MemoryStore())).apply {
        rules = this@KnownWordsFileTest.rules
        memoryLevels = false
    }
    private val config = MarkSync.Config("\"deck:Japanese\"", rules, listOf("Word"), "", "http://127.0.0.1:8765")

    @Test
    fun aSyncsWordsAreMarkedAndKept() {
        val known = file()
        assertNull(known.syncInfo())
        assertNull(known.matcher(settings))
        val synced = known.sync(MarkSync(client) { _, _ -> emptyList() }, config)
        assertTrue(synced.changed)
        assertEquals(2, synced.info.words)
        val marks = known.matcher(settings)!!.find("ご飯を食べた。箸を使う。").map { it.entry.ruleId to it.start }
        assertEquals(listOf("learning" to 3, "new" to 9), marks)
        assertEquals("Learning", known.rule(settings, "食べる")?.rule?.name)
        assertTrue(known.inAnki("使う"))
        assertFalse(known.inAnki("飲む"))

        // Read again from its file, as after a restart; the same words again aren't a change
        val again = file()
        assertEquals(2, again.syncInfo()?.words)
        assertTrue(again.inAnki("食べる"))
        assertFalse(again.sync(MarkSync(client) { _, _ -> emptyList() }, config).changed)
    }

    @Test
    fun wordsLookedUpOftenAreMarkedUnlessTheyreInAnki() {
        val known = file()
        known.sync(MarkSync(client) { _, _ -> emptyList() }, config)
        settings.lookedUp = true
        val marks = known.matcher(settings, setOf("猫", "食べる"))!!.find("猫が食べる").map { it.entry.ruleId }
        assertEquals(listOf(MarkSettings.LOOKED_UP, "learning"), marks)
    }
}
