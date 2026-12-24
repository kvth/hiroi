package io.github.kvth.hiroi.anki

import io.github.kvth.hiroi.ResultBrief
import io.github.kvth.hiroi.dictionary.DictionaryDb
import io.github.kvth.hiroi.dictionary.DictionarySettings
import io.github.kvth.hiroi.dictionary.TermGroup
import org.json.JSONArray
import org.json.JSONObject

/**
 * Renders with Yomitan's own note builder and the user's templates (or Yomitan's default ones);
 * [format] and [templates] can be others, to try them out. [call] runs a method of Yomitan's
 * hiroi-anki.js (the platform's AnkiTemplates.call) with its arguments and returns its result.
 */
class YomitanRenderer(
    private val db: DictionaryDb,
    private val dictionarySettings: () -> DictionarySettings,
    private val settings: AnkiSettings,
    private val format: CardFormat = settings.cardFormat,
    private val templates: String? = settings.fieldTemplates,
    private val call: (method: String, args: JSONObject) -> Any?,
) : NoteRenderer {
    private val noteData by lazy {
        val dictionaries = db.enabledDictionaries()
        val settings = dictionarySettings()
        YomitanNoteData(db, dictionaries, settings.aliases, settings.headwordMarks(dictionaries.map { it.title }))
    }
    private val dictionaries by lazy { noteData.dictionariesJson(db.styles()) }
    private val languages by lazy { ResultBrief.languages(db, dictionarySettings()) }

    override fun render(data: CardData, requirements: JSONArray?, media: JSONObject?): RenderedNote {
        val (filled, translationError) = hiroiMarkers(format.fields, data, languages)
        val marked = markedGlossaries(filled, data, requirements, media)
        // {marked-glossary} goes in after Yomitan's markers are filled, so that its HTML (its styles' {) isn't read for markers
        val placeholders = marked.values.keys.associateWith { "\uE000${it.trim('{', '}')}\uE000" }
        val result = createNote(data.term, filled.mapValues { (_, value) -> replace(value, placeholders) }, data, requirements, media)
        val out = result.getJSONObject("fields")
        val errors = result.getJSONArray("errors")
        val needed = result.getJSONArray("requirements")
        // Those of {marked-glossary} too (its images), once
        val known = List(needed.length()) { needed.get(it).toString() }.toMutableSet()
        for (i in 0 until marked.requirements.length()) if (known.add(marked.requirements.get(i).toString())) needed.put(marked.requirements.get(i))
        val values = marked.values.mapKeys { (marker, _) -> placeholders.getValue(marker) }
        return RenderedNote(
            format.fields.keys.associateWith { replace(out.optString(it), values) },
            List(errors.length()) { errors.getString(it) } + listOfNotNull(translationError),
            needed,
        )
    }

    /** {marked-glossary} and its kinds that [fields] have, filled ([values], by "{marker}"), and the media they need */
    private class Marked(val values: Map<String, String>, val requirements: JSONArray)

    /**
     * {marked-glossary} and its kinds: Yomitan's {glossary}… of the result with only what's
     * marked ([CardData.marked]), empty if nothing is.
     */
    private fun markedGlossaries(fields: Map<String, String>, data: CardData, requirements: JSONArray?, media: JSONObject?): Marked {
        val used = MarkedGlossary.MARKERS.filter { marker -> fields.values.any { "{$marker}" in it } }
        val marked = data.marked
        if (used.isEmpty() || marked == null) return Marked(used.associate { "{$it}" to "" }, JSONArray())
        val result = createNote(marked, used.associateWith(MarkedGlossary::glossaryMarker), data, requirements, media)
        val out = result.getJSONObject("fields")
        return Marked(used.associate { "{$it}" to out.optString(it) }, result.getJSONArray("requirements"))
    }

    private fun replace(text: String, values: Map<String, String>) = values.entries.fold(text) { t, (from, to) -> t.replace(from, to) }

    /** Yomitan's note builder's note for [term] with [fields] (names to values with markers) */
    private fun createNote(term: TermGroup, fields: Map<String, String>, data: CardData, requirements: JSONArray?, media: JSONObject?): JSONObject {
        val json = JSONObject()
        for ((name, value) in fields) json.put(name, JSONObject().put("value", value).put("overwriteMode", format.overwriteMode(name)))
        val request = JSONObject()
            .put("dictionaryEntry", noteData.dictionaryEntry(term))
            .put("cardFormat", JSONObject().put("type", "term").put("name", "Hiroi").put("deck", format.deck).put("model", format.model).put("fields", json).put("icon", "big-circle"))
            .put("context", YomitanNoteData.context(data))
            .put("templates", templates ?: JSONObject.NULL)
            .put("tags", JSONArray(format.tags))
            .put("duplicateScope", format.duplicateScope)
            .put("checkAllModels", format.checkAllModels)
            .put("glossaryLayoutMode", if (settings.compactGlossaries) "compact-popup-anki" else "default")
            .put("compactTags", settings.compactTags)
            .put("resultOutputMode", dictionarySettings().resultGrouping)
            .put("requirements", requirements ?: JSONArray())
            .put("media", media ?: JSONObject.NULL)
            .put("dictionaries", dictionaries)
        return call("createNote", request) as JSONObject
    }
}
