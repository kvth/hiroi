package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.Lookup
import io.github.kvth.hiroi.anki.CardFormat
import javafx.application.Platform
import javafx.scene.Scene
import javafx.scene.layout.StackPane
import javafx.stage.Stage
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.net.HttpURLConnection
import java.net.URI
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * ＋ Anki as a click on it in the results makes it, to a real Anki with AnkiConnect: the lookup,
 * the page's button, Yomitan's templates in a hidden web view and AnkiConnect. Only with
 * HIROI_ANKI_TEST=1, an Anki listening on 127.0.0.1:8765 (best one with a profile of its own:
 * anki -b <folder>), and XDG_DATA_HOME / XDG_CONFIG_HOME where Hiroi has a dictionary with 喫茶店.
 * It makes the deck and note type "Hiroi test" and leaves its note there, deleting the one of a run before.
 */
class AnkiIntegrationTest {
    private fun anki(action: String, params: JSONObject = JSONObject()): Any? {
        val connection = URI("http://127.0.0.1:8765").toURL().openConnection() as HttpURLConnection
        connection.requestMethod = "POST"
        connection.doOutput = true
        connection.outputStream.use { it.write(JSONObject().put("action", action).put("version", 6).put("params", params).toString().toByteArray()) }
        val answer = JSONObject(connection.inputStream.use { it.readBytes().decodeToString() })
        check(answer.isNull("error")) { "$action: ${answer.get("error")}" }
        return answer.opt("result")
    }

    @Test
    fun aCardIsAddedFromTheResults() {
        assumeTrue(System.getenv("HIROI_ANKI_TEST") == "1")
        val fields = listOf("Word", "Reading", "Meaning", "Sentence", "Picture")
        anki("createDeck", JSONObject().put("deck", DECK))
        if (MODEL !in (anki("modelNames") as JSONArray).toList()) {
            anki(
                "createModel",
                JSONObject().put("modelName", MODEL).put("inOrderFields", JSONArray(fields))
                    .put("cardTemplates", JSONArray().put(JSONObject().put("Name", "Card 1").put("Front", "{{Word}}").put("Back", "{{Reading}}<br>{{Meaning}}"))),
            )
        }
        // Its card from a run before goes, so this one isn't a duplicate
        val earlier = anki("findNotes", JSONObject().put("query", "\"deck:$DECK\" tag:hiroi-test Word:喫茶店")) as JSONArray
        if (earlier.length() > 0) anki("deleteNotes", JSONObject().put("notes", earlier))
        val before = (anki("findNotes", JSONObject().put("query", "\"deck:$DECK\"")) as JSONArray).length()
        Desktop.anki().apply {
            url = "http://127.0.0.1:8765"
            backend = "ankiconnect"
            cardFormat = CardFormat(
                deck = DECK, model = MODEL, tags = listOf("hiroi-test"), duplicateBehavior = "new",
                fields = mapOf(
                    "Word" to "{expression}", "Reading" to "{furigana-plain}", "Meaning" to "{glossary-first}",
                    "Sentence" to "{cloze-prefix}<b>{cloze-body}</b>{cloze-suffix}", "Picture" to "",
                ),
            )
        }

        runCatching { Platform.startup {} }
        val found = CountDownLatch(1)
        lateinit var view: ResultsView
        Platform.runLater {
            view = ResultsView({ null }, toast = { println("toast: $it") })
            Stage().apply { scene = Scene(StackPane(view.web), 600.0, 800.0) }
            view.lookUp("駅前の喫茶店で", 3) { outcome ->
                if (outcome is Lookup.Found) {
                    view.show(outcome)
                    found.countDown()
                }
            }
        }
        assertTrue("no results", found.await(30, TimeUnit.SECONDS))
        // The page's own ＋ Anki, once it shows (it waits for Anki's answer whether it's there already)
        val deadline = System.currentTimeMillis() + 30_000
        var clicked = false
        while (!clicked && System.currentTimeMillis() < deadline) {
            val done = CountDownLatch(1)
            Platform.runLater {
                clicked = view.web.engine.executeScript("(function () { var b = document.getElementById('card0'); if (!b) return false; b.click(); return true; })()") == true
                done.countDown()
            }
            done.await()
            if (!clicked) Thread.sleep(200)
        }
        assertTrue("no ＋ Anki", clicked)
        var notes = JSONArray()
        while (System.currentTimeMillis() < deadline + 30_000) {
            notes = anki("findNotes", JSONObject().put("query", "\"deck:$DECK\"")) as JSONArray
            if (notes.length() > before) break
            Thread.sleep(300)
        }
        assertEquals(before + 1, notes.length())
        val newest = (0 until notes.length()).maxOf { notes.getLong(it) }
        val note = (anki("notesInfo", JSONObject().put("notes", JSONArray().put(newest))) as JSONArray).getJSONObject(0)
        val values = note.getJSONObject("fields").let { f -> fields.associateWith { f.getJSONObject(it).getString("value") } }
        println("Added: $values, tags ${note.getJSONArray("tags")}")
        assertEquals("喫茶店", values["Word"])
        assertEquals("喫茶店[きっさてん]", values["Reading"])
        assertTrue(values["Meaning"], "coffee shop" in values.getValue("Meaning"))
        assertEquals("駅前の<b>喫茶店</b>で", values["Sentence"])
        assertTrue(note.getJSONArray("tags").toList().contains("hiroi-test"))
        Platform.runLater { view.close() }
    }

    private companion object {
        const val DECK = "Hiroi test"
        const val MODEL = "Hiroi test"
    }
}
