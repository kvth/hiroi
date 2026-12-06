package io.github.kvth.hiroi.anki

import android.content.Context
import android.graphics.Bitmap
import io.github.kvth.hiroi.audio.AudioSettings
import io.github.kvth.hiroi.audio.wordAudio
import io.github.kvth.hiroi.dictionary.DictionaryDb
import io.github.kvth.hiroi.dictionary.DictionarySettings
import io.github.kvth.hiroi.dictionary.TermGroup
import io.github.kvth.hiroi.dictionary.get
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File

// Making cards on the phone: Yomitan's templates run in a WebView ([AnkiTemplates]), screenshots are Bitmaps.

/** The card creator with the user's settings */
fun CardCreator(context: Context, settings: AnkiSettings, clipboard: () -> String? = { null }) =
    CardCreator(
        settings.cardFormat, settings.client(), YomitanRenderer(context, settings), settings.wordAudio, clipboard,
        DictionaryDb.get(context)::findMedia, AudioSettings(context).sources, AudioSettings(context).wordAudio(context),
        screenshotFormat = settings.screenshotFormat, screenshotQuality = settings.screenshotQuality,
        styles = NoteTypeStyles(context).takeIf { settings.dedupStyles },
        updateNoteType = settings.updateNoteTypeCss,
    )

fun NoteTypeStyles(context: Context) = NoteTypeStyles(File(context.filesDir, "note-type-styles.json"))

fun Bitmap.asScreenshot() = Screenshot { format, quality ->
    val (compressFormat, level) = when (format) {
        "jpeg" -> Bitmap.CompressFormat.JPEG to quality
        "webp" -> Bitmap.CompressFormat.WEBP_LOSSY to quality
        "webp-lossless" -> Bitmap.CompressFormat.WEBP_LOSSLESS to LOSSLESS_EFFORT
        else -> Bitmap.CompressFormat.PNG to 100
    }
    ByteArrayOutputStream().also { compress(compressFormat, level, it) }.toByteArray()
}

/** Lossless WebP's effort, as for saved screens: lower is faster and a bit bigger */
private const val LOSSLESS_EFFORT = 30

/**
 * Renders with Yomitan's own note builder and the user's templates (or Yomitan's default ones);
 * [format] and [templates] can be others, to try them out.
 */
class YomitanRenderer(
    private val context: Context,
    private val settings: AnkiSettings,
    private val format: CardFormat = settings.cardFormat,
    private val templates: String? = settings.fieldTemplates,
) : NoteRenderer {
    private val db = DictionaryDb.get(context)
    private val noteData by lazy {
        val dictionaries = db.enabledDictionaries()
        val settings = DictionarySettings(context)
        YomitanNoteData(db, dictionaries, settings.aliases, settings.headwordMarks(dictionaries.map { it.title }))
    }
    private val dictionaries by lazy { noteData.dictionariesJson(db.styles()) }

    override fun render(data: CardData, requirements: JSONArray?, media: JSONObject?): RenderedNote {
        val (filled, translationError) = hiroiMarkers(format.fields, data)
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
            .put("resultOutputMode", DictionarySettings(context).resultGrouping)
            .put("requirements", requirements ?: JSONArray())
            .put("media", media ?: JSONObject.NULL)
            .put("dictionaries", dictionaries)
        return AnkiTemplates.call(context, "createNote", request) as JSONObject
    }
}
