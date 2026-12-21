package io.github.kvth.hiroi.marks

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class WordNotesTest {
    // 解す's note lists ほぐす among its forms (the field script's); ゴミ and 虜 are notes of their own
    private val fieldDict = mapOf(
        "解す" to listOf(RuleNote("learning", 1)),
        "ゴミ" to listOf(RuleNote("new", 2)),
        "虜" to listOf(RuleNote("mature", 3)),
    )
    private val dict = fieldDict + mapOf(
        "ほぐす" to listOf(RuleNote("learning", 1)),
        "擒" to listOf(RuleNote("mature", 3)),
        "とりこ" to listOf(RuleNote("mature", 3)),
    )
    private val notes = WordNotes(dict, fieldDict)
    private val rules = listOf("mature", "learning", "new")

    @Test
    fun aWordOnlyInANotesFormsSaysWhoseNoteItIs() {
        assertEquals(WordNotes.Found("learning", 1, "ほぐす", formOf = "解す"), notes.find(listOf("ほぐす"), rules))
        assertEquals(WordNotes.Found("mature", 3, "擒", formOf = "虜"), notes.find(listOf("擒"), rules))
        // The note's own word, and one in the other kana
        assertEquals(WordNotes.Found("learning", 1, "解す"), notes.find(listOf("解す"), rules))
        assertEquals(WordNotes.Found("new", 2, "ゴミ"), notes.find(listOf("ごみ", "ゴミ"), rules))
        // A rule that's off, a word with no note
        assertNull(notes.find(listOf("ほぐす"), listOf("mature", "new")))
        assertNull(notes.find(listOf("猫"), rules))
    }

    @Test
    fun aNoteOfTheWordComesBeforeOneWithItAsAForm() {
        // とりこ is a form of 虜 (Mature) and a note of its own (New): its own note
        val own = WordNotes(dict + ("とりこ" to listOf(RuleNote("mature", 3), RuleNote("new", 4))), fieldDict + ("とりこ" to listOf(RuleNote("new", 4))))
        assertEquals(WordNotes.Found("new", 4, "とりこ"), own.find(listOf("とりこ", "トリコ"), rules))
        // In the other kana, before a form as written
        val kana = WordNotes(dict + ("トリコ" to listOf(RuleNote("new", 5))), fieldDict + ("トリコ" to listOf(RuleNote("new", 5))))
        assertEquals(WordNotes.Found("new", 5, "トリコ"), kana.find(listOf("とりこ", "トリコ"), rules))
    }

    @Test
    fun withoutTheFieldsWordsAFormIsAsGoodAsTheNotesWord() {
        // Synced before they were kept apart: fieldDict is all of them
        assertEquals(WordNotes.Found("learning", 1, "ほぐす"), WordNotes(dict, dict).find(listOf("ほぐす"), rules))
        // A note whose fields have no word left (all cleaned away): nothing to name
        assertEquals(WordNotes.Found("mature", 9, "鬱"), WordNotes(mapOf("鬱" to listOf(RuleNote("mature", 9))), emptyMap()).find(listOf("鬱"), rules))
    }
}
