package io.github.kvth.hiroi

import org.junit.Assert.assertEquals
import org.junit.Test

class TextLinesTest {
    @Test
    fun aLineIsOneBoxWithoutTheGapsBetweenItsCharacters() {
        // OCR's boxes hold only the ink: a little apart, は lower and narrower
        val characters = listOf(BoxF(0f, 0f, 18f, 20f), BoxF(22f, 0f, 40f, 20f), BoxF(44f, 4f, 58f, 18f))
        assertEquals(listOf(BoxF(0f, 0f, 58f, 20f)), TextLines.of(characters, vertical = false))
    }

    @Test
    fun aColumnOfVerticalTextIsOneBox() {
        // 吾輩は, down a manga's speech bubble: one box, not three with gaps between them
        val characters = listOf(BoxF(100f, 0f, 120f, 18f), BoxF(100f, 22f, 120f, 40f), BoxF(103f, 44f, 117f, 58f))
        assertEquals(listOf(BoxF(100f, 0f, 120f, 58f)), TextLines.of(characters, vertical = true))
    }

    @Test
    fun theNextColumnIsLeftOfIt() {
        // 吾輩は | 猫で, the second column to the left, and a small っ on the right of its column
        val characters = listOf(
            BoxF(100f, 0f, 120f, 20f), BoxF(100f, 24f, 120f, 44f), BoxF(100f, 48f, 120f, 68f),
            BoxF(70f, 0f, 90f, 20f), BoxF(80f, 26f, 90f, 36f), BoxF(70f, 40f, 90f, 60f),
        )
        assertEquals(listOf(BoxF(100f, 0f, 120f, 68f), BoxF(70f, 0f, 90f, 60f)), TextLines.of(characters, vertical = true))
    }

    @Test
    fun charactersWithoutABoxAreLeftOut() {
        val characters = listOf(BoxF(0f, 0f, 20f, 20f), null, BoxF(0f, 24f, 20f, 44f))
        assertEquals(listOf(BoxF(0f, 0f, 20f, 44f)), TextLines.of(characters, vertical = true))
        assertEquals(listOf(BoxF(0f, 0f, 20f, 20f), BoxF(0f, 24f, 20f, 44f)), TextLines.of(characters, vertical = false))
        assertEquals(emptyList<BoxF>(), TextLines.of(listOf(null), vertical = false))
    }

    @Test
    fun wordsWhoseBoxesOverlapMeetInTheMiddle() {
        val word = BoxF(0f, 0f, 44f, 20f)
        assertEquals(42f, TextLines.border(word, BoxF(40f, 0f, 80f, 20f), vertical = false))
        // Apart, or on the next line
        assertEquals(null, TextLines.border(word, BoxF(46f, 0f, 80f, 20f), vertical = false))
        assertEquals(null, TextLines.border(word, BoxF(0f, 18f, 40f, 38f), vertical = false))

        val column = BoxF(100f, 0f, 120f, 44f)
        assertEquals(42f, TextLines.border(column, BoxF(100f, 40f, 120f, 80f), vertical = true))
        assertEquals(null, TextLines.border(column, BoxF(78f, 0f, 102f, 40f), vertical = true))
    }
}
