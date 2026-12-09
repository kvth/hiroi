package io.github.kvth.hiroi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TextEditTest {
    private fun origins(edit: TextEdit) = edit.new.indices.map(edit::origin)

    @Test
    fun aCharacterReadWrongTakesItsPlace() {
        // OCR read 末 for 未
        val edit = TextEdit.of("末来の話", "未来の話")
        assertEquals(listOf(0, 1, 2, 3), origins(edit))
        assertFalse(edit.kept(0))
        assertTrue(edit.kept(1))
        assertEquals(1, edit.offset(1))
    }

    @Test
    fun typedCharactersGoWithTheOneBefore() {
        val edit = TextEdit.of("東京行く", "東京に行く")
        assertEquals(listOf(0, 1, 1, 2, 3), origins(edit))
        assertEquals(listOf(true, true, false, true, true), edit.new.indices.map(edit::kept))
        // The word after them starts where it did
        assertEquals(3, edit.offset(2))
        // At the start, with the first
        assertEquals(listOf(0, 0, 1), origins(TextEdit.of("猫だ", "「猫だ")))
    }

    @Test
    fun deletedCharactersLeaveTheRestInPlace() {
        val edit = TextEdit.of("今日日は晴れ", "今日は晴れ")
        assertEquals(listOf(0, 1, 3, 4, 5), origins(edit))
        assertEquals(2, edit.offset(3))
        assertEquals(2, edit.offset(2))
    }

    @Test
    fun moreOrFewerCharactersSpreadOverThoseTheyReplace() {
        // OCR read one character as two, and two as one
        assertEquals(listOf(0, 1, 3), origins(TextEdit.of("aイ匕b", "a化b")))
        assertEquals(listOf(0, 1, 1, 1, 2), origins(TextEdit.of("aXb", "aYZWb")))
    }

    @Test
    fun spansGoWithTheirCharacters() {
        val edit = TextEdit.of("私は東京に行く", "私は、東京へ行く")
        // 東京 moved one on, untouched
        assertEquals(3..4, edit.unchanged(2, 4))
        // に became へ: there, but not as it was
        assertEquals(5..5, edit.span(4, 5))
        assertNull(edit.unchanged(4, 5))
        // Typed inside: not as it was
        assertNull(TextEdit.of("東京", "東x京").unchanged(0, 2))
        // All gone
        assertNull(TextEdit.of("東京へ", "へ").span(0, 2))
    }

    @Test
    fun emptyTexts() {
        assertEquals(listOf(null, null), origins(TextEdit.of("", "猫だ")))
        assertEquals(0, TextEdit.of("猫", "").offset(1))
        assertEquals(listOf(0, 1), origins(TextEdit.of("同じ", "同じ")))
    }

    @Test
    fun charactersAreWhereThoseTheyTakeThePlaceOfWere() {
        val boxes = listOf(BoxF(0f, 0f, 10f, 10f), BoxF(10f, 0f, 20f, 10f), null)
        // One for one; two in one's place share it along the line; one without a place has none
        assertEquals(listOf(boxes[0], boxes[1], null), TextEdit.of("末来x", "未来x").places(boxes, vertical = false))
        assertEquals(
            listOf(boxes[0], BoxF(10f, 0f, 15f, 10f), BoxF(15f, 0f, 20f, 10f), null),
            TextEdit.of("東京x", "東京にx").places(boxes, vertical = false),
        )
        // Down a column
        assertEquals(
            listOf(BoxF(0f, 0f, 10f, 5f), BoxF(0f, 5f, 10f, 10f)),
            TextEdit.of("a", "bc").places(listOf(BoxF(0f, 0f, 10f, 10f)), vertical = true),
        )
    }
}
