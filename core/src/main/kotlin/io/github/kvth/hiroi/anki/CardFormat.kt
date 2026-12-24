package io.github.kvth.hiroi.anki

import org.json.JSONArray
import org.json.JSONObject

/**
 * How Hiroi makes Anki cards, modelled on a Yomitan card format: which deck and note type, a
 * template with markers for each field, tags, and what to do about duplicates, with Yomitan's
 * options: [checkForDuplicates]; [duplicateBehavior] "prevent" (don't add), "overwrite" (update the
 * existing note, each field by its [overwriteModes] entry) or "new" (add another); [duplicateScope]
 * "collection", "deck" or "deck-root" (the top deck and its subdecks); [checkAllModels] to count
 * notes of other note types too. A duplicate is a note with the same first field, as in Anki.
 * Hiroi's own [replaceNew]: a card replaces a duplicate none of whose cards is studied yet,
 * whatever [duplicateBehavior] says (but overwrite, which overwrites it anyway). And its
 * [contextField]: a note's context, typed in the long-pressed ＋ Anki's dialog, so a word can have
 * a note per sense; a duplicate then also has the same context.
 * A long-pressed ＋ Anki's dialog offers [longPressEdits] under More ([edits]), with [tagChoices]
 * as buttons.
 */
data class CardFormat(
    val deck: String = "",
    val model: String = "",
    val fields: Map<String, String> = emptyMap(),
    val tags: List<String> = listOf("hiroi"),
    val checkForDuplicates: Boolean = true,
    val duplicateBehavior: String = "new",
    val duplicateScope: String = "collection",
    val checkAllModels: Boolean = false,
    val overwriteModes: Map<String, String> = emptyMap(),
    /** A card replaces the note it duplicates, each field with its own unless that's empty, while that note's cards are all new */
    val replaceNew: Boolean = true,
    /**
     * A field that holds the note's context ("hang", "multiply"), typed in a long-pressed ＋ Anki's
     * dialog: a note with the same first field but another context isn't a duplicate. "" for none.
     */
    val contextField: String = "",
    /** What More offers ([EDITS], and [FIELD_EDIT] + a field's name), in this order; null for [defaultEdits] */
    val longPressEdits: List<String>? = null,
    /** The tags More offers as buttons */
    val tagChoices: List<String> = DEFAULT_TAG_CHOICES,
) {
    val complete get() = deck.isNotEmpty() && model.isNotEmpty() && fields.values.any { it.isNotBlank() }

    val preventDuplicates get() = checkForDuplicates && duplicateBehavior == "prevent"

    /** Whether a card overwrites the note it duplicates */
    val overwrites get() = checkForDuplicates && duplicateBehavior == "overwrite"

    /** Whether a card replaces the note it duplicates when that's not studied yet ([replaceNew]), unless it overwrites it anyway */
    val replacesNew get() = checkForDuplicates && replaceNew && duplicateBehavior != "overwrite"

    /**
     * What a card does to the notes it duplicates, as the format says: overwrites them, replaces
     * them if none is [studied] yet, adds another, or (null) isn't added.
     */
    fun duplicateChoice(studied: () -> Boolean): CardEdits.Duplicate? = when {
        overwrites -> CardEdits.Duplicate.OVERWRITE
        replacesNew && !studied() -> CardEdits.Duplicate.REPLACE
        preventDuplicates -> null
        else -> CardEdits.Duplicate.NEW
    }

    /** [contextField] if the note type has it, and it's not the first field, which a context sets apart */
    val context: String? get() = contextField.takeIf { it in fields && it != fields.keys.firstOrNull() }

    /** Whether a field has [marker] ("{hint}") */
    fun uses(marker: String) = fields.values.any { marker in it }

    /** What More offers: [longPressEdits], without fields the note type no longer has, or [defaultEdits] */
    fun edits(): List<String> = (longPressEdits?.filter { !it.startsWith(FIELD_EDIT) || it.removePrefix(FIELD_EDIT) in fields } ?: defaultEdits())
        // The context has a box of its own, above the sentence
        .filter { context == null || it != FIELD_EDIT + context }

    /**
     * What More offers until it's chosen: the translation, the hint and the picture if a field
     * has them, the tags, and the fields nothing fills (but the word's, flags such as Lapis's
     * IsSentenceCard and fields for audio or pictures, where text makes no sense).
     */
    fun defaultEdits(): List<String> = buildList {
        if (uses(AnkiMarkers.SENTENCE_TRANSLATION)) add(EDIT_TRANSLATION)
        if (uses(HINT)) add(EDIT_HINT)
        if (SCREENSHOT_MARKERS.any(::uses)) add(EDIT_PICTURE)
        add(EDIT_TAGS)
        fields.entries.drop(1).filter { (name, template) -> template.isBlank() && !isFlagField(name) && !isMediaField(name) }
            .forEach { add(FIELD_EDIT + it.key) }
    }

    /** How overwriting a duplicate treats [field]; Yomitan's default only fills it if it's empty. */
    fun overwriteMode(field: String) = overwriteModes[field]?.takeIf { it in OVERWRITE_MODES } ?: "coalesce"

    fun toJson(): String = JSONObject()
        .put("deck", deck)
        .put("model", model)
        .put("fields", JSONObject().also { json -> fields.forEach { (name, template) -> json.put(name, template) } })
        .put("fieldOrder", JSONArray(fields.keys.toList()))
        .put("tags", JSONArray(tags))
        .put("checkForDuplicates", checkForDuplicates)
        .put("duplicateBehavior", duplicateBehavior)
        .put("duplicateScope", duplicateScope)
        .put("checkAllModels", checkAllModels)
        .put("overwriteModes", JSONObject(overwriteModes as Map<*, *>))
        .put("replaceNew", replaceNew)
        .put("contextField", contextField)
        // Null too, which says the format was saved since there's a {hint}
        .put("longPressEdits", longPressEdits?.let(::JSONArray) ?: JSONObject.NULL)
        .put("tagChoices", JSONArray(tagChoices))
        .toString()

    companion object {
        fun fromJson(json: String): CardFormat {
            val o = JSONObject(json)
            val fields = o.getJSONObject("fields")
            val order = o.optJSONArray("fieldOrder")?.let { a -> List(a.length()) { a.getString(it) } } ?: fields.keys().asSequence().toList()
            val templates = order.filter { fields.has(it) }.associateWithTo(LinkedHashMap()) { fields.getString(it) }
            return CardFormat(
                deck = o.optString("deck"),
                model = o.optString("model"),
                // A format saved before {hint} gets it in its empty Hint field, which nothing filled
                fields = if (o.has("longPressEdits")) templates else withHint(templates),
                tags = o.optJSONArray("tags")?.let { a -> List(a.length()) { a.getString(it) } } ?: emptyList(),
                checkForDuplicates = o.optBoolean("checkForDuplicates", true),
                // Formats saved before Hiroi had Yomitan's options only knew "prevent" or not.
                duplicateBehavior = o.optString("duplicateBehavior").takeIf { it in DUPLICATE_BEHAVIORS }
                    ?: if (o.optBoolean("preventDuplicates")) "prevent" else "new",
                duplicateScope = o.optString("duplicateScope").takeIf { it in DUPLICATE_SCOPES } ?: "collection",
                checkAllModels = o.optBoolean("checkAllModels"),
                overwriteModes = o.optJSONObject("overwriteModes")?.let { m -> m.keys().asSequence().associateWith { m.getString(it) } }.orEmpty(),
                replaceNew = o.optBoolean("replaceNew", true),
                contextField = o.optString("contextField"),
                longPressEdits = o.optJSONArray("longPressEdits")?.let { a -> List(a.length()) { a.getString(it) } },
                tagChoices = o.optJSONArray("tagChoices")?.let { a -> List(a.length()) { a.getString(it) } } ?: DEFAULT_TAG_CHOICES,
            )
        }

        /** {hint}: Hiroi's own marker, the hint written for the card in the long-pressed ＋ Anki's dialog */
        const val HINT = "{hint}"

        const val EDIT_TRANSLATION = "translation"
        const val EDIT_HINT = "hint"
        const val EDIT_PICTURE = "picture"
        const val EDIT_TAGS = "tags"
        const val EDIT_DECK = "deck"

        /** What More can offer besides fields, in the order it offers them */
        val EDITS = listOf(EDIT_TRANSLATION, EDIT_HINT, EDIT_PICTURE, EDIT_TAGS, EDIT_DECK)

        /** Before a field's name: More offers that field */
        const val FIELD_EDIT = "field:"

        /**
         * The tag buttons a format starts with: jp-mining-note blurs the picture of a card tagged
         * nsfw, and a note type of your own can do so with blur; a spoiler, a grammar point rather
         * than a word, something to check later (the OCR, the reading), a name.
         */
        val DEFAULT_TAG_CHOICES = listOf("nsfw", "blur", "spoiler", "grammar", "check", "name")

        private val SCREENSHOT_MARKERS = listOf("{screenshot}", AnkiMarkers.SCREENSHOT_REGION, AnkiMarkers.SCREENSHOT_PICTURE)

        /** A field that's on or off, as Lapis's IsSentenceCard or ShowFurigana: any text turns it on */
        fun isFlagField(name: String) = Regex("^(Is|Show)[A-Z]").containsMatchIn(name)

        /** A field for audio or a picture, where typed text makes no sense */
        fun isMediaField(name: String) = name.lowercase().let { n -> listOf("audio", "picture", "image", "screenshot", "photo").any { it in n } }

        /** [fields] with {hint} in a field called Hint that's empty */
        fun withHint(fields: Map<String, String>): Map<String, String> =
            fields.mapValuesTo(LinkedHashMap()) { (name, template) -> if (isHintField(name) && template.isBlank()) HINT else template }

        private fun isHintField(name: String) = name.lowercase().replace(Regex("[^a-z]"), "") == "hint"

        val DUPLICATE_BEHAVIORS = listOf("new", "prevent", "overwrite")
        val DUPLICATE_SCOPES = listOf("collection", "deck", "deck-root")

        /**
         * Yomitan's overwrite modes (display-anki.js, _getOverwrittenField), in the order of its
         * settings: keep the old value, new + old, old + new, the new value only if the field is
         * empty (Yomitan's default), the new value unless it's empty, the new value always.
         */
        val OVERWRITE_MODES = listOf("skip", "prepend", "append", "coalesce", "coalesce-new", "overwrite")

        /** A field's value after overwriting [old] with [new] in [mode]. */
        fun overwrite(mode: String, old: String, new: String): String = when (mode) {
            "overwrite" -> new
            "skip" -> old
            "append" -> old + new
            "prepend" -> new + old
            "coalesce-new" -> new.ifEmpty { old }
            else -> old.ifEmpty { new } // coalesce
        }

        /** Templates for a note type's fields, guessed from their names like Yomitan suggests them. */
        fun guessTemplates(fieldNames: List<String>): Map<String, String> = fieldNames.associateWithTo(LinkedHashMap()) { name ->
            val n = name.lowercase().replace(Regex("[^a-z]"), "")
            when {
                // Hiroi's: several example sentences in one field
                "example" in n && "sentences" in n -> "{example-sentences}"
                // Hiroi's: the word's conjugation table
                "conjugations" in n || "conjugationtable" in n -> "{conjugations}"
                "sentence" in n && "audio" in n -> ""
                "sentence" in n && "furigana" in n -> "{sentence-furigana}"
                "sentence" in n -> "{sentence}"
                "audio" in n -> "{audio}"
                "furigana" in n -> "{furigana-plain}"
                "reading" in n -> "{reading}"
                "pitch" in n && "categor" in n -> "{pitch-accent-categories}"
                "pitch" in n -> "{pitch-accent-positions}"
                "freq" in n -> "{frequency-harmonic-rank}"
                // Hiroi's: where the box is in the screenshot
                "screenshot" in n && "box" in n -> "{screenshot-box}"
                "picture" in n || "image" in n || "screenshot" in n -> "{screenshot}"
                n in setOf("expression", "word", "vocab", "vocabulary", "term", "front", "key") -> "{expression}"
                // Hiroi's: the definitions marked in the results (Lapis's SelectionText shows it in place of the main one)
                "marked" in n || "selection" in n || "selected" in n -> "{marked-glossary}"
                // Hiroi's: the hint written for the card when adding it (jp-mining-note's and Lapis's Hint)
                isHintField(name) -> HINT
                // Hiroi's: the comment written on the word in the results
                "comment" in n || n in setOf("note", "notes", "mynotes", "personalnotes", "memo") -> "{comment}"
                // Hiroi's: the meanings in short, a line for each language
                "summary" in n || "short" in n -> "{glossary-summary}"
                "glossary" in n || "meaning" in n || "definition" in n || n == "back" -> "{glossary}"
                else -> ""
            }
        }
    }
}

/**
 * A card format from Yomitan settings with what else shapes its fields there: the profile's
 * Anki card templates (null: Yomitan's default ones), its glossary and tag layout and its
 * screenshot format.
 */
class YomitanCardFormat(
    val name: String,
    val format: CardFormat,
    val templates: String?,
    val compactGlossaries: Boolean,
    val compactTags: Boolean,
    /** Yomitan's screenshot format and JPEG quality: "jpeg", or "webp" for its "png" (its default, which Hiroi stores smaller) */
    val screenshotFormat: String = "webp",
    val screenshotQuality: Int = 92,
)

/** Reads the Anki card formats out of a Yomitan settings export (Settings > Backup > Export settings). */
object YomitanSettings {
    /** One entry per profile and term card format that has a note type set, named "profile: format". */
    fun cardFormats(json: String): List<YomitanCardFormat> {
        val options = JSONObject(json).let { it.optJSONObject("options") ?: it }
        val profiles = options.optJSONArray("profiles") ?: return emptyList()
        val out = mutableListOf<YomitanCardFormat>()
        for (i in 0 until profiles.length()) {
            val profile = profiles.getJSONObject(i)
            val anki = profile.optJSONObject("options")?.optJSONObject("anki") ?: continue
            val general = profile.optJSONObject("options")?.optJSONObject("general")
            val templates = anki.opt("fieldTemplates") as? String
            val tags = anki.optJSONArray("tags")?.let { a -> List(a.length()) { a.getString(it) } } ?: emptyList()
            val formats = anki.optJSONArray("cardFormats") ?: legacyFormats(anki)
            for (j in 0 until formats.length()) {
                val format = formats.getJSONObject(j)
                if (format.optString("type", "term") != "term" || format.optString("model").isEmpty()) continue
                val fields = format.optJSONObject("fields") ?: continue
                val names = fields.keys().asSequence().toList()
                val cardFormat = CardFormat(
                    deck = format.optString("deck"),
                    model = format.optString("model"),
                    fields = CardFormat.withHint(
                        names.associateWithTo(LinkedHashMap()) { name ->
                            when (val field = fields.get(name)) {
                                is JSONObject -> field.optString("value")
                                else -> field.toString()
                            }
                        },
                    ),
                    tags = tags,
                    checkForDuplicates = anki.optBoolean("checkForDuplicates", true),
                    duplicateBehavior = anki.optString("duplicateBehavior").takeIf { it in CardFormat.DUPLICATE_BEHAVIORS } ?: "new",
                    duplicateScope = anki.optString("duplicateScope").takeIf { it in CardFormat.DUPLICATE_SCOPES } ?: "collection",
                    checkAllModels = anki.optBoolean("duplicateScopeCheckAllModels"),
                    overwriteModes = names.mapNotNull { name ->
                        (fields.get(name) as? JSONObject)?.optString("overwriteMode")?.takeIf { it in CardFormat.OVERWRITE_MODES }?.let { name to it }
                    }.toMap(),
                )
                out += YomitanCardFormat(
                    "${profile.optString("name")}: ${format.optString("name", "Expression")}", cardFormat, templates,
                    compactGlossaries = general?.optString("glossaryLayoutMode") == "compact-popup-anki",
                    compactTags = general?.optBoolean("compactTags") == true,
                    screenshotFormat = if (anki.optJSONObject("screenshot")?.optString("format") == "jpeg") "jpeg" else "webp",
                    screenshotQuality = anki.optJSONObject("screenshot")?.optInt("quality", 92)?.coerceIn(0, 100) ?: 92,
                )
            }
        }
        return out
    }

    /** Older Yomitan versions had a single "terms" format instead of cardFormats. */
    private fun legacyFormats(anki: JSONObject): JSONArray =
        JSONArray().also { array -> anki.optJSONObject("terms")?.let { array.put(it.put("type", "term").put("name", "Expression")) } }
}
