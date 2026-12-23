package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.Box
import io.github.kvth.hiroi.BoxF
import io.github.kvth.hiroi.ScreenBlock
import io.github.kvth.hiroi.TextLook
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class TranslatedTextTest {
    /** Every character half as wide as it's big, as a measure without a font */
    private val measure = { text: String, size: Double -> text.length * size * 0.5 }
    private val room = BoxF(0f, 0f, 2000f, 2000f)

    /** [text] in a row from (100, 100), [size] pixels a character */
    private fun row(text: String, size: Int = 40) = ScreenBlock(
        text, Box(100, 100, 100 + text.length * size, 100 + size),
        text.indices.map { i -> BoxF(100f + i * size, 100f, 100f + (i + 1) * size, 100f + size) }, ocr = true,
    )

    @Test
    fun aShortTranslationIsAsBigAsTheCharactersAtMostOnOneLine() {
        val laid = TranslatedText.of(listOf(row("こんにちは")), "Hello", room, measure)
        assertEquals(40 * 0.85, laid.size, 0.01)
        assertEquals(listOf("Hello"), laid.lines)
        assertTrue(laid.area.left <= 100f && laid.area.right >= 300f)
    }

    @Test
    fun aLongOneGetsSmallerThenMoreRoom() {
        val long = "This is a much longer translation than the Japanese it comes from, which was short"
        val laid = TranslatedText.of(listOf(row("短い文")), long, room, measure)
        // Grown until it fits small, then as big as fits in what it grew to
        assertTrue(laid.size >= 40 * 0.5 && laid.size < 40 * 0.85)
        assertTrue(laid.lines.size > 1)
        // Every line fits across it
        assertTrue(laid.lines.all { measure(it, laid.size) <= laid.area.width })
        assertTrue(laid.area.height > 40f)
    }

    @Test
    fun itStaysInThePicture() {
        val block = ScreenBlock("端", Box(0, 0, 40, 40), listOf(BoxF(0f, 0f, 40f, 40f)), ocr = true)
        val laid = TranslatedText.of(listOf(block), "at the very edge of the screen", BoxF(0f, 0f, 400f, 400f), measure)
        assertTrue(laid.area.left >= 0f && laid.area.top >= 0f)
    }

    @Test
    fun ocrsColoursAndInkThatCanBeRead() {
        val dark = row("夜").copy(look = TextLook(0xFFFFFFFF.toInt(), 0xFF101010.toInt(), emptyList()))
        val laid = TranslatedText.of(listOf(dark), "Night", room, measure)
        assertEquals(0xFF101010.toInt(), laid.background)
        assertEquals(0xFFFFFFFF.toInt(), laid.ink)
        // Grey on grey: black, which stands out more
        assertEquals(0xFF000000.toInt(), TranslatedText.readable(0xFF999999.toInt(), 0xFFAAAAAA.toInt()))
    }

    @Test
    fun chineseBreaksBetweenCharacters() {
        val laid = TranslatedText.of(listOf(row("短")), "这是一个很长的中文翻译句子", room, measure)
        assertTrue(laid.lines.size > 1)
        assertEquals("这是一个很长的中文翻译句子", laid.lines.joinToString(""))
    }
}
