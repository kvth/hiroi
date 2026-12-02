package io.github.kvth.hiroi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test

class OcrCheckTest {
    /** A line OCR read, a character [size] square each from [left], [top] */
    private fun line(text: String, left: Int, top: Int, size: Int = 40) = ScreenBlock(
        text, Box(left, top, left + text.length * size, top + size),
        text.indices.map { i -> BoxF((left + i * size).toFloat(), top.toFloat(), (left + (i + 1) * size).toFloat(), (top + size).toFloat()) },
        ocr = true,
    )

    @Test
    fun keepsWhatOcrReadThereWhereItReadIt() {
        val more = ScreenBlock("表示を増やす", Box(48, 2071, 924, 2142))
        val result = OcrCheck.check(listOf(more), listOf(line("表示を増やす", 48, 2085)))
        val placed = result.boxes.single()!!
        assertEquals(Box(48, 2085, 288, 2125), placed.bounds)
        assertEquals(6, placed.characters!!.size)
        assertEquals(setOf(0), result.used)
    }

    @Test
    fun keepsWhatWasSelectedInTheBoxOcrPlaced() {
        // OCR's text starts where the trimmed box's does: two characters into its source text
        val more = ScreenBlock("表示を増やす", Box(48, 2071, 924, 2142), textOffset = 2, selection = 5..6)
        assertEquals(3..4, OcrCheck.check(listOf(more), listOf(line("表示を増やす", 48, 2085))).boxes.single()!!.selection)
        val song = ScreenBlock("義理に絡めた恤兵真綿", Box(500, 900, 900, 1000), selection = 0..1)
        assertEquals(0..1, OcrCheck.check(listOf(song), listOf(line("義理に紹めた血兵員係", 520, 950, 20))).boxes.single()!!.selection)
    }

    @Test
    fun keepsWhatOcrMostlyReadButWithoutItsCharacters() {
        val song = ScreenBlock("義理に絡めた恤兵真綿", Box(500, 900, 900, 1000))
        val result = OcrCheck.check(listOf(song), listOf(line("義理に紹めた血兵員係", 520, 950, 20)))
        assertEquals(ScreenBlock("義理に絡めた恤兵真綿", Box(520, 950, 720, 970)), result.boxes.single())
    }

    @Test
    fun dropsWhatOcrDidntReadThere() {
        // Instagram: what its heart and the count under it say, and its whole reel
        val heart = ScreenBlock("いいね！", Box(924, 880, 1056, 1012))
        val likes = ScreenBlock("「いいね！」の数は1621件です。「いいね！」を見る", Box(924, 1012, 1056, 1082))
        val reel = ScreenBlock("shengongfutiのリール動画です。ダブルタップで再生または一時停止します。", Box(0, 639, 1080, 1382))
        val lines = listOf(line("1,621", 950, 1030, 20), line("何處が河やら道さへ知れず", 633, 806, 22), line("そろりそろりと頸締め掛る", 568, 1040, 18))
        val result = OcrCheck.check(listOf(heart, likes, reel), lines)
        assertEquals(listOf(null, null, null), result.boxes)
        assertEquals(emptySet<Int>(), result.used)
    }

    @Test
    fun leavesBoxesThatSayWhereTheirCharactersAre() {
        val follow = line("フォロー", 644, 1974).copy(ocr = false)
        val english = ScreenBlock("Follow", Box(0, 0, 100, 40))
        val result = OcrCheck.check(listOf(follow, english), emptyList())
        assertSame(follow, result.boxes[0])
        assertSame(english, result.boxes[1])
        assertNull(OcrCheck.check(listOf(ScreenBlock("見えない", Box(0, 0, 100, 40))), emptyList()).boxes.single())
    }
}
