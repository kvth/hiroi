package io.github.kvth.hiroi.anki

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CardFormatTest {
    @Test
    fun readsFormatsSavedBeforeTheDuplicateOptions() {
        val old = CardFormat.fromJson("""{"deck":"D","model":"M","fields":{"Front":"{expression}"},"tags":[],"preventDuplicates":true,"duplicateScope":"deck"}""")
        assertEquals("prevent", old.duplicateBehavior)
        assertTrue(old.checkForDuplicates)
        assertEquals("deck", old.duplicateScope)
        assertEquals("new", CardFormat.fromJson("""{"deck":"D","model":"M","fields":{},"preventDuplicates":false}""").duplicateBehavior)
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
