package io.github.kvth.hiroi.translation

import io.github.kvth.hiroi.ocr.Picture
import io.github.kvth.hiroi.ocr.textColors
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ScreenTranslationTest {

    @Test
    fun aBoxsLinesRunOn() {
        // A paragraph wrapped by the app: Japanese runs on without a space
        assertEquals("今日はいい天気ですね。散歩に行きましょう。", ScreenTranslation.source("今日はいい天\n気ですね。\n散歩に行きましょう。"))
        // A space where a side is Latin, and blank lines and runs of spaces go
        assertEquals("Hiroi は screen reader です", ScreenTranslation.source("  Hiroi は\n\n screen   reader\nです "))
        // Full-width forms run on too
        assertEquals("「猫」！ＯＫ", ScreenTranslation.source("「猫」！\nＯＫ"))
    }

    @Test
    fun aTranslationIsSharedOutByWords() {
        // Two bubbles, the first with a third of the text
        assertEquals(listOf("I went to the", "station and bought a ticket"), ScreenTranslation.split("I went to the station and bought a ticket", listOf(4, 8)))
        // As much each
        assertEquals(listOf("one two", "three four"), ScreenTranslation.split(" one two three four ", listOf(3, 3)))
        // One box: all of it
        assertEquals(listOf("all of it"), ScreenTranslation.split("all of it ", listOf(5)))
    }

    @Test
    fun noPieceIsEmptyWhileThereAreWordsEnough() {
        // The first box's share would be no word at all
        assertEquals(listOf("Hello", "there", "friend"), ScreenTranslation.split("Hello there friend", listOf(0, 1, 30)))
        // Fewer words than boxes: the last get none
        assertEquals(listOf("Yes", ""), ScreenTranslation.split("Yes", listOf(1, 1)))
    }

    @Test
    fun aLanguageWithoutSpacesIsCutBetweenCharacters() {
        assertEquals(listOf("我去了", "车站"), ScreenTranslation.split("我去了车站", listOf(3, 2)))
    }

    @Test
    fun textColorsAreTheInksAndTheBackgrounds() {
        // White text on dark blue, with a pale edge of anti-aliasing round it
        val blue = 0xFF102040.toInt()
        val white = 0xFFFFFFFF.toInt()
        val edge = 0xFF8890A0.toInt()
        val pixels = IntArray(20 * 10) { i ->
            val x = i % 20
            val y = i / 20
            when {
                x in 5..14 && y in 3..6 -> white
                x in 4..15 && y in 2..7 -> edge
                else -> blue
            }
        }
        val look = textColors(Picture(20, 10, pixels))!!
        assertEquals(white, look.ink)
        assertEquals(blue, look.background)
        // A box of one colour has no text
        assertNull(textColors(Picture(4, 4, IntArray(16) { blue })))
    }
}
