package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.Box
import io.github.kvth.hiroi.BoxF
import io.github.kvth.hiroi.Ruby
import io.github.kvth.hiroi.ScreenBlock
import io.github.kvth.hiroi.TextLook
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class BlockJoinTest {
    /** [text] in a row from ([x], [y]), 40 pixels a character */
    private fun row(text: String, x: Int, y: Int, offset: Int = 0, look: Boolean = false): ScreenBlock {
        val boxes = text.indices.map { i -> BoxF(x + i * 40f, y.toFloat(), x + (i + 1) * 40f, y + 40f) }
        val characters = List(offset) { null } + boxes
        return ScreenBlock(
            text, Box(x, y, x + text.length * 40, y + 40), characters, textOffset = offset, ocr = true,
            look = if (look) TextLook(0xFF000000.toInt(), 0xFFFFFFFF.toInt(), characters) else null,
        )
    }

    @Test
    fun theSecondBlocksTextGoesAfterTheFirstsWithTheirCharacters() {
        val joined = BlockJoin.join(row("届かな", 0, 0), row("かった", 0, 100))
        assertEquals("届かなかった", joined.text)
        assertEquals(Box(0, 0, 120, 140), joined.bounds)
        assertEquals(0, joined.textOffset)
        assertEquals(BoxF(0f, 100f, 40f, 140f), joined.characters!![3])
        assertTrue(joined.ocr)
    }

    @Test
    fun aBlocksOwnTextIsTakenNotTheSourceTextBeforeIt() {
        // The second's characters start 2 into its source text
        val joined = BlockJoin.join(row("今日は", 0, 0), row("晴れ", 200, 0, offset = 2))
        assertEquals("今日は晴れ", joined.text)
        assertEquals(5, joined.characters!!.size)
        assertEquals(BoxF(200f, 0f, 240f, 40f), joined.characters!![3])
    }

    @Test
    fun latinWordsGetASpaceBetweenThemAndJapaneseNone() {
        assertEquals("Hello world", BlockJoin.join(row("Hello", 0, 0), row("world", 0, 50)).text)
        val joined = BlockJoin.join(row("Hello", 0, 0), row("世界", 0, 50))
        assertEquals("Hello世界", joined.text)
        val spaced = BlockJoin.join(row("abc", 0, 0), row("def", 0, 50))
        assertNull(spaced.characters!![3])
    }

    @Test
    fun furiganaAndOcrsLookGoWithTheirCharacters() {
        val second = row("漢字", 0, 50).copy(rubies = listOf(Ruby(0, 2, "かんじ")))
        val joined = BlockJoin.join(row("この", 0, 0), second)
        assertEquals(listOf(Ruby(2, 4, "かんじ")), joined.rubies)
        val looked = BlockJoin.join(row("この", 0, 0, look = true), row("漢字", 0, 50, look = true))
        assertEquals(4, looked.look!!.glyphs.size)
        assertFalse(BlockJoin.join(row("この", 0, 0, look = true), row("漢字", 0, 50)).look != null)
    }

    @Test
    fun partsThatTouchAreOneGroupAndBubblesApartTheirOwn() {
        // Two lines of a paragraph, nearly touching; a speech bubble far off
        val parts = listOf(BoxF(0f, 0f, 400f, 40f), BoxF(0f, 50f, 300f, 90f), BoxF(800f, 0f, 840f, 200f))
        assertEquals(listOf(listOf(0, 1), listOf(2)), BlockJoin.groups(parts))
        assertEquals(listOf(listOf(0), listOf(1)), BlockJoin.groups(listOf(BoxF(0f, 0f, 40f, 200f), BoxF(300f, 0f, 340f, 200f))))
    }
}
