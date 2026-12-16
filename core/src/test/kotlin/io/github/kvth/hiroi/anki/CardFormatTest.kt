package io.github.kvth.hiroi.anki

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CardFormatTest {
    // Shape of a Yomitan settings export, trimmed down
    private val export = """{"version": 0, "options": {"profiles": [
        {"name": "Default", "options": {"anki": {"tags": ["yomitan"], "checkForDuplicates": true, "duplicateBehavior": "new",
            "duplicateScope": "collection", "cardFormats": [
            {"name": "Expression", "type": "term", "deck": "Lapis", "model": "Lapis", "fields": {
                "Expression": {"value": "{expression}", "overwriteMode": "coalesce"},
                "Sentence": {"value": "{cloze-prefix}<b>{cloze-body}</b>{cloze-suffix}", "overwriteMode": "coalesce"},
                "PAGraphs": {"value": "{jpmn-pitch-accent-graphs}", "overwriteMode": "coalesce"}}},
            {"name": "Reading", "type": "term", "deck": "", "model": "", "fields": {}},
            {"name": "Kanji", "type": "kanji", "deck": "K", "model": "Kanji", "fields": {"Kanji": {"value": "{character}"}}}]}}},
        {"name": "strict", "options": {"anki": {"tags": [], "checkForDuplicates": true, "duplicateBehavior": "prevent",
            "duplicateScope": "deck", "cardFormats": [
            {"name": "Expression", "type": "term", "deck": "Mining", "model": "Basic", "fields": {"Front": {"value": "{expression}"}}}]}}}
    ]}}"""

    @Test
    fun importsTermCardFormatsFromYomitanSettings() {
        val formats = YomitanSettings.cardFormats(export)
        assertEquals(listOf("Default: Expression", "strict: Expression"), formats.map { it.name })

        val lapis = formats[0].format
        assertEquals("Lapis", lapis.deck)
        // Android keeps the export's field order; the JSON library in unit tests doesn't, hence a set
        assertEquals(setOf("Expression", "Sentence", "PAGraphs"), lapis.fields.keys)
        assertEquals("{cloze-prefix}<b>{cloze-body}</b>{cloze-suffix}", lapis.fields["Sentence"])
        assertEquals(listOf("yomitan"), lapis.tags)
        assertFalse(lapis.preventDuplicates)
        // Markers the templates don't define (here: JP Mining Note's, without its templates)
        val templates = listOf("expression", "cloze-prefix", "cloze-body", "cloze-suffix").joinToString("") { "{{#*inline \"$it\"}}{{/inline}}" }
        assertEquals(listOf("jpmn-pitch-accent-graphs"), AnkiMarkers.unknownMarkers(lapis, templates, emptyList()))

        val strict = formats[1].format
        assertTrue(strict.preventDuplicates)
        assertEquals("deck", strict.duplicateScope)
    }

    @Test
    fun importsYomitansDuplicateOptions() {
        val formats = YomitanSettings.cardFormats(export)
        val lapis = formats[0].format
        assertTrue(lapis.checkForDuplicates)
        assertEquals("new", lapis.duplicateBehavior)
        assertEquals("coalesce", lapis.overwriteMode("Sentence"))
        assertEquals("prevent", formats[1].format.duplicateBehavior)
        val overwrite = YomitanSettings.cardFormats(
            export.replace("\"duplicateBehavior\": \"new\"", "\"duplicateBehavior\": \"overwrite\", \"duplicateScopeCheckAllModels\": true")
                .replace("\"overwriteMode\": \"coalesce\"}", "\"overwriteMode\": \"append\"}"),
        ).first().format
        assertEquals("overwrite", overwrite.duplicateBehavior)
        assertTrue(overwrite.checkAllModels)
        assertTrue(overwrite.overwriteModes.values.all { it == "append" })
    }

    @Test
    fun importsTheProfilesTemplatesAndLayout() {
        val custom = YomitanSettings.cardFormats(
            export.replace("\"tags\": [\"yomitan\"],", "\"tags\": [\"yomitan\"], \"fieldTemplates\": \"{{#*inline \\\"mine\\\"}}x{{/inline}}\",")
                .replace("{\"name\": \"Default\", \"options\": {", "{\"name\": \"Default\", \"options\": {\"general\": {\"glossaryLayoutMode\": \"compact-popup-anki\", \"compactTags\": true}, "),
        ).first()
        assertEquals("{{#*inline \"mine\"}}x{{/inline}}", custom.templates)
        assertTrue(custom.compactGlossaries)
        assertTrue(custom.compactTags)
        val plain = YomitanSettings.cardFormats(export).first()
        assertEquals(null, plain.templates)
        assertFalse(plain.compactGlossaries)
    }

    @Test
    fun importsTheScreenshotFormat() {
        val jpeg = YomitanSettings.cardFormats(
            export.replace("\"tags\": [\"yomitan\"],", "\"tags\": [\"yomitan\"], \"screenshot\": {\"format\": \"jpeg\", \"quality\": 70},"),
        ).first()
        assertEquals("jpeg", jpeg.screenshotFormat)
        assertEquals(70, jpeg.screenshotQuality)
        val plain = YomitanSettings.cardFormats(export).first()
        assertEquals("webp", plain.screenshotFormat)
        assertEquals(92, plain.screenshotQuality)
        val png = YomitanSettings.cardFormats(
            export.replace("\"tags\": [\"yomitan\"],", "\"tags\": [\"yomitan\"], \"screenshot\": {\"format\": \"png\", \"quality\": 92},"),
        ).first()
        assertEquals("webp", png.screenshotFormat)
    }

    @Test
    fun readsFormatsSavedBeforeTheDuplicateOptions() {
        val old = CardFormat.fromJson("""{"deck":"D","model":"M","fields":{"Front":"{expression}"},"tags":[],"preventDuplicates":true,"duplicateScope":"deck"}""")
        assertEquals("prevent", old.duplicateBehavior)
        assertTrue(old.checkForDuplicates)
        assertEquals("deck", old.duplicateScope)
        assertEquals("new", CardFormat.fromJson("""{"deck":"D","model":"M","fields":{},"preventDuplicates":false}""").duplicateBehavior)
    }

    @Test
    fun overwritesLikeYomitan() {
        assertEquals("new", CardFormat.overwrite("overwrite", "old", "new"))
        assertEquals("", CardFormat.overwrite("overwrite", "old", ""))
        // coalesce ("Fill if empty", Yomitan's default) keeps what's there; coalesce-new ("Overwrite if available") prefers the new value
        assertEquals("old", CardFormat.overwrite("coalesce", "old", "new"))
        assertEquals("new", CardFormat.overwrite("coalesce", "", "new"))
        assertEquals("new", CardFormat.overwrite("coalesce-new", "old", "new"))
        assertEquals("old", CardFormat.overwrite("coalesce-new", "old", ""))
        assertEquals("oldnew", CardFormat.overwrite("append", "old", "new"))
        assertEquals("newold", CardFormat.overwrite("prepend", "old", "new"))
        assertEquals("old", CardFormat.overwrite("skip", "old", "new"))
    }

    @Test
    fun survivesStorage() {
        val format = YomitanSettings.cardFormats(export).first().format
        assertEquals(format, CardFormat.fromJson(format.toJson()))
    }

    @Test
    fun guessesTemplatesFromFieldNames() {
        val lapis = listOf("Expression", "ExpressionFurigana", "ExpressionReading", "ExpressionAudio", "Sentence",
            "SentenceFurigana", "SentenceAudio", "Picture", "Glossary", "PitchPosition", "PitchCategories", "FreqSort", "MiscInfo", "SelectionText")
        assertEquals(
            listOf("{expression}", "{furigana-plain}", "{reading}", "{audio}", "{sentence}", "{sentence-furigana}", "", "{screenshot}",
                "{glossary}", "{pitch-accent-positions}", "{pitch-accent-categories}", "{frequency-harmonic-rank}", "", "{marked-glossary}"),
            CardFormat.guessTemplates(lapis).values.toList(),
        )
        // Hiroi's comment on the word
        assertEquals(listOf("{comment}", "{comment}", "{comment}", ""), CardFormat.guessTemplates(listOf("Comment", "My Comments", "Notes", "Footnote")).values.toList())
        // The hint written for the card (jp-mining-note's Hint, not its HintNotHidden)
        assertEquals(listOf("{hint}", ""), CardFormat.guessTemplates(listOf("Hint", "HintNotHidden")).values.toList())
    }

    @Test
    fun keepsWhatTheLongPressOffersAndItsTags() {
        val format = CardFormat(
            deck = "D", model = "M", fields = linkedMapOf("Word" to "{expression}", "Hint" to "{hint}"),
            longPressEdits = listOf("hint", "field:Hint"), tagChoices = listOf("blur", "nsfw"),
        )
        assertEquals(format, CardFormat.fromJson(format.toJson()))
        // Left to the defaults: still so once stored
        val defaults = format.copy(longPressEdits = null)
        assertEquals(defaults, CardFormat.fromJson(defaults.toJson()))
        assertEquals(CardFormat.DEFAULT_TAG_CHOICES, CardFormat.fromJson("""{"deck":"D","model":"M","fields":{}}""").tagChoices)
        // A field the note type no longer has isn't offered
        assertEquals(listOf("hint"), format.copy(fields = linkedMapOf("Word" to "{expression}")).edits())
    }

    @Test
    fun aDuplicateIsDealtWithAsTheFormatSays() {
        val format = CardFormat(deck = "D", model = "M", fields = linkedMapOf("Word" to "{expression}"))
        // Added again, or replaced while it's not studied
        assertEquals(CardEdits.Duplicate.REPLACE, format.duplicateChoice { false })
        assertEquals(CardEdits.Duplicate.NEW, format.duplicateChoice { true })
        assertEquals(CardEdits.Duplicate.NEW, format.copy(replaceNew = false).duplicateChoice { false })
        // Prevented: not added, but replaced all the same
        assertEquals(null, format.copy(duplicateBehavior = "prevent").duplicateChoice { true })
        assertEquals(CardEdits.Duplicate.REPLACE, format.copy(duplicateBehavior = "prevent").duplicateChoice { false })
        // Overwritten, studied or not, without asking
        assertEquals(CardEdits.Duplicate.OVERWRITE, format.copy(duplicateBehavior = "overwrite").duplicateChoice { error("not asked") })
    }

    @Test
    fun aContextFieldIsKeptAndHasABoxOfItsOwn() {
        val fields = linkedMapOf("Expression" to "{expression}", "MiscInfo" to "", "MainDefinition" to "")
        val format = CardFormat(deck = "D", model = "Lapis", fields = fields, contextField = "MiscInfo")
        assertEquals(format, CardFormat.fromJson(format.toJson()))
        assertEquals("MiscInfo", format.context)
        // Not under More as a field: it's above the sentence
        assertEquals(listOf("tags", "field:MainDefinition"), format.edits())
        assertEquals(listOf("tags", "field:MainDefinition"), format.copy(longPressEdits = listOf("tags", "field:MiscInfo", "field:MainDefinition")).edits())
        // None by default, and none for the first field or one the note type doesn't have
        assertEquals("", CardFormat.fromJson("""{"deck":"D","model":"M","fields":{}}""").contextField)
        assertNull(CardFormat(deck = "D", model = "Lapis", fields = fields).context)
        assertNull(format.copy(contextField = "Expression").context)
        assertNull(format.copy(contextField = "Sense").context)
    }

    @Test
    fun aHintFieldGetsTheHintOnceButStaysAsSetAfter() {
        // Saved before {hint}: the empty Hint gets it, a Hint with something in it keeps that
        val old = CardFormat.fromJson("""{"deck":"D","model":"M","fields":{"Word":"{expression}","Hint":""},"fieldOrder":["Word","Hint"]}""")
        assertEquals(mapOf("Word" to "{expression}", "Hint" to "{hint}"), old.fields)
        assertEquals("{comment}", CardFormat.fromJson("""{"deck":"D","model":"M","fields":{"Hint":"{comment}"}}""").fields["Hint"])
        // Emptied since: stays empty
        val emptied = old.copy(fields = linkedMapOf("Word" to "{expression}", "Hint" to ""))
        assertEquals("", CardFormat.fromJson(emptied.toJson()).fields["Hint"])
        // Imported from Yomitan, where there's no {hint}
        val imported = YomitanSettings.cardFormats(export.replace("\"PAGraphs\"", "\"Hint\": {\"value\": \"\"}, \"PAGraphs\"")).first().format
        assertEquals("{hint}", imported.fields["Hint"])
    }

    @Test
    fun offersWhatTheFormatHasAndTheFieldsNothingFillsByDefault() {
        // Lapis as modified for Hiroi, in short
        val fields = linkedMapOf(
            "Expression" to "{expression}", "Sentence" to "{sentence}", "SentenceAudio" to "", "Picture" to "", "screenshot" to "{screenshot-picture}",
            "MiscInfo" to "", "Hint" to "{hint}", "MainDefinition" to "", "DefinitionPicture" to "", "IsSentenceCard" to "", "ShowFurigana" to "",
            "sentence-translation" to "{sentence-translation}", "sentence-context" to "",
        )
        assertEquals(
            listOf("translation", "hint", "picture", "tags", "field:MiscInfo", "field:MainDefinition", "field:sentence-context"),
            CardFormat(deck = "D", model = "Lapis", fields = fields).edits(),
        )
        // Nothing but the tags for a format without those markers; never the word's field
        assertEquals(listOf("tags"), CardFormat(deck = "D", model = "Basic", fields = linkedMapOf("Front" to "", "Back" to "{glossary}")).edits())
        assertTrue(CardFormat.isFlagField("IsClickCard"))
        assertFalse(CardFormat.isFlagField("Island"))
    }
}
