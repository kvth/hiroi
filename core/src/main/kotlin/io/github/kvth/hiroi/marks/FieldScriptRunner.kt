package io.github.kvth.hiroi.marks

import io.github.kvth.hiroi.anki.AnkiBackend
import io.github.kvth.hiroi.anki.AnkiException
import org.json.JSONArray
import org.json.JSONObject

/**
 * The user's field script (the body of a JavaScript function taking `note` and returning words)
 * as AnkiMark's sandbox runs it, for the platform's page with no network, file access or bridge
 * (a WebView on the phone, JavaFX's web view on the desktop).
 */
object FieldScriptRunner {
    /** A script running [code] on each of [notes] that ends in its answer, for [results] */
    fun script(code: String, notes: List<AnkiBackend.Note>): String =
        "(function () {\n\"use strict\";\n$RUNNER\nreturn run(${JSONObject.quote(code)}, ${notesJson(notes)});\n})()"

    /** One result per note from [script]'s answer as JSON; throws if the code didn't compile or there's no answer */
    fun results(answer: String?): List<ScriptResult> {
        val reply = answer?.takeIf { it != "null" }?.let(::JSONObject) ?: throw AnkiException("No answer from the field script.")
        if (reply.has("error")) throw AnkiException(reply.getString("error"))
        val results = reply.getJSONArray("results")
        return List(results.length()) { i ->
            val r = results.getJSONObject(i)
            if (r.has("error")) ScriptResult(error = r.getString("error"))
            else ScriptResult(words = r.getJSONArray("words").let { w -> List(w.length()) { w.getString(it) } })
        }
    }

    // As ankimark/sandbox.js: one { words } or { error } per note, or { error } if the code doesn't compile.
    private const val RUNNER = """
function wordList(value) {
  if (value == null) return [];
  if (typeof value === "string") return [value];
  if (Array.isArray(value) && value.every((v) => typeof v === "string")) return value;
  throw new TypeError("must return an array of strings");
}
function run(code, notes) {
  let fn;
  try {
    fn = new Function("note", code);
  } catch (err) {
    return { error: (err && err.name || "Error") + ": " + (err && err.message || err) };
  }
  return {
    results: notes.map((note) => {
      try {
        return { words: wordList(fn(note)) };
      } catch (err) {
        return { error: String(err && err.message !== undefined ? err.message : err) };
      }
    }),
  };
}"""

    /** The notes as the script sees them: { noteId, modelName, tags, fields: { name: html } }. */
    fun notesJson(notes: List<AnkiBackend.Note>) = JSONArray(notes.map { note ->
        JSONObject()
            .put("noteId", note.id)
            .put("modelName", note.modelName)
            .put("tags", JSONArray(note.tags))
            .put("fields", JSONObject(note.fields as Map<*, *>))
    }).toString()
}
