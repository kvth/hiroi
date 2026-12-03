package io.github.kvth.hiroi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class FieldCursorTest {
    @Test
    fun theCharacterTheCursorIsAt() {
        // |食べた, 食|べた: the one after
        assertEquals(0, FieldCursor.character("食べたい", 0))
        assertEquals(1, FieldCursor.character("食べたい", 1))
        // At the end, as when typing: the one before
        assertEquals(3, FieldCursor.character("食べたい", 4))
        // Before what isn't Japanese: the one before
        assertEquals(1, FieldCursor.character("寿司 OK", 2))
        // No Japanese on either side, or out of the text
        assertNull(FieldCursor.character("OK 寿司", 1))
        assertNull(FieldCursor.character("", 0))
        assertNull(FieldCursor.character("寿司", 3))
    }

    @Test
    fun theWordItsIn() {
        // 昨日、寿司を食べた
        val words = listOf(0..1, 3..4, 5..5, 6..8)
        assertEquals(6, FieldCursor.wordStart(words, 8))
        assertEquals(0, FieldCursor.wordStart(words, 1))
        assertEquals(2, FieldCursor.wordStart(words, 2))
    }
}
