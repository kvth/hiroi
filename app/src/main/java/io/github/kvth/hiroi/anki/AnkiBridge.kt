package io.github.kvth.hiroi.anki

import org.json.JSONArray
import org.json.JSONObject

/**
 * The app's Anki ([client]: AnkiDroid's API or AnkiConnect, as [AnkiSettings.client] gives it)
 * as the Rust core asks it (rust/crates/hiroi-android/src/cards.rs's KotlinAnki): each
 * [AnkiBackend] method by its name, its arguments a JSON array, its answer JSON. What it throws
 * goes back to the Rust as the error. Blocks, as Anki does: the Rust calls it off the main thread.
 */
class AnkiBridge(private val client: () -> AnkiBackend) {
    fun call(method: String, args: String): String {
        val a = JSONArray(args)
        val anki = client()
        val answer: Any? = when (method) {
            "deckNames" -> JSONArray(anki.deckNames())
            "modelNames" -> JSONArray(anki.modelNames())
            "modelFieldNames" -> JSONArray(anki.modelFieldNames(a.getString(0)))
            "canAddNotes" -> JSONArray(anki.canAddNotes(newNotes(a.getJSONArray(0))))
            "duplicateNotes" -> {
                val notes = newNotes(a.getJSONArray(0))
                val searches = a.getJSONArray(1)
                // Each note's search as the Rust worked it out, by its place
                val search = notes.withIndex().associate { (i, note) -> note to searches.getString(i) }
                JSONArray(anki.duplicateNotes(notes) { search.getValue(it) }.map { JSONArray(it) })
            }
            "addNote" -> anki.addNote(newNote(a.getJSONObject(0)))
            "updateNoteFields" -> null.also { anki.updateNoteFields(a.getLong(0), strings(a.getJSONObject(1))) }
            "replaceNoteTags" -> null.also { anki.replaceNoteTags(a.getLong(0), list(a.getJSONArray(1))) }
            "changeDeck" -> null.also { anki.changeDeck(a.getLong(0), a.getString(1)) }
            "findNotes" -> JSONArray(anki.findNotes(a.getString(0)))
            "notesInfo" -> JSONArray(anki.notesInfo(longs(a.getJSONArray(0)), a.getInt(1)).map { note ->
                JSONObject().put("id", note.id).put("fields", JSONObject(note.fields as Map<*, *>)).put("modelName", note.modelName).put("tags", JSONArray(note.tags)).put("mod", note.mod)
            })
            "notesModTime" -> anki.notesModTime(longs(a.getJSONArray(0)))?.let { times -> JSONArray(times.map { (id, mod) -> JSONArray().put(id).put(mod) }) }
            "guiBrowse" -> null.also { anki.guiBrowse(a.getString(0)) }
            "modelStyling" -> anki.modelStyling(a.getString(0))
            "updateModelStyling" -> null.also { anki.updateModelStyling(a.getString(0), a.getString(1)) }
            else -> throw IllegalArgumentException("no such Anki method: $method")
        }
        // As JSON: a text quoted, nothing as null
        return JSONArray().put(answer ?: JSONObject.NULL).toString().removeSurrounding("[", "]")
    }

    /** [AnkiBackend.storeMediaFile]: the name Anki gave it */
    fun storeMediaFile(name: String, data: ByteArray): String = client().storeMediaFile(name, data)

    private fun newNotes(a: JSONArray) = List(a.length()) { newNote(a.getJSONObject(it)) }

    private fun newNote(o: JSONObject) = AnkiBackend.NewNote(
        o.getString("deck"), o.getString("model"), strings(o.getJSONObject("fields")), list(o.getJSONArray("tags")),
        o.getBoolean("allowDuplicate"), o.getString("duplicateScope"), o.getString("scopeDeck"), o.getBoolean("checkChildren"), o.getBoolean("checkAllModels"),
    )

    private fun strings(o: JSONObject): Map<String, String> = o.keys().asSequence().associateWith { o.getString(it) }

    private fun list(a: JSONArray) = List(a.length()) { a.getString(it) }

    private fun longs(a: JSONArray) = List(a.length()) { a.getLong(it) }
}
