package io.github.kvth.hiroi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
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

    /**
     * AnkiDroid's card with Jitendex's "See also 穴が開く" (a link with <ruby>), as the emulator
     * saved it: the app's line, the kanji's boxes with their furigana in them, none for "See also",
     * and the furigana the page gives; OCR's lines of the furigana over 穴 and 開.
     */
    private val seeAlso = ScreenBlock(
        "See also穴が開く", Box(162, 1563, 493, 1642),
        List<BoxF?>(8) { null } +
            listOf(BoxF(320f, 1563f, 367f, 1642f), BoxF(362f, 1577f, 409f, 1642f), BoxF(404f, 1563f, 451f, 1642f), BoxF(446f, 1577f, 493f, 1642f)),
        rubies = listOf(Ruby(8, 9, "あな"), Ruby(10, 11, "あ")),
    )

    @Test
    fun furiganaOverTheAppsTextIsntALineOfItsOwn() {
        val ana = ScreenBlock("あな", Box(325, 1570, 360, 1588), ocr = true)
        val a = ScreenBlock("ア", Box(420, 1571, 433, 1587), ocr = true)
        assertTrue(OcrCheck.isFurigana(ana, listOf(seeAlso)))
        // Read as katakana: the same kana
        assertTrue(OcrCheck.isFurigana(a, listOf(seeAlso)))
        // As tall as the line under it, a reading the app doesn't give: text of its own
        val other = ScreenBlock("あなた", Box(320, 1520, 470, 1580), ocr = true)
        assertFalse(OcrCheck.isFurigana(other, listOf(seeAlso)))
        // Not over kanji (over "See also"), or not kana: not furigana
        assertFalse(OcrCheck.isFurigana(ScreenBlock("あな", Box(170, 1570, 210, 1588), ocr = true), listOf(seeAlso)))
        assertFalse(OcrCheck.isFurigana(ScreenBlock("穴", Box(325, 1570, 360, 1588), ocr = true), listOf(seeAlso)))
        // Far above it
        assertFalse(OcrCheck.isFurigana(ScreenBlock("あな", Box(326, 1400, 362, 1422), ocr = true), listOf(seeAlso)))
    }

    @Test
    fun smallKanaOverKanjiAreFuriganaWithoutReadingsToo() {
        // A picture's furigana over a line OCR read: half as tall as the kanji under it
        val text = line("漢字を読む", 100, 500, size = 40)
        assertTrue(OcrCheck.isFurigana(ScreenBlock("かんじ", Box(105, 478, 175, 498), ocr = true), listOf(text)))
        assertFalse(OcrCheck.isFurigana(ScreenBlock("かんじ", Box(105, 462, 175, 498), ocr = true), listOf(text)))
    }

    @Test
    fun theAppsPiecesOfALineSayItsText() {
        // The assistant's: "See also" and the link, without where their characters are
        val app = listOf(ScreenBlock("See also", Box(162, 1587, 325, 1640)), ScreenBlock("穴が開く", Box(320, 1563, 493, 1642)))
        val read = ScreenBlock("See also穴が開く", Box(165, 1588, 490, 1640), ocr = true)
        assertTrue(OcrCheck.spelledOut(read, app))
        // OCR misreads a character or two
        assertTrue(OcrCheck.spelledOut(read.copy(text = "Seealso穴が閉く"), app))
        // Text the app doesn't have there
        assertFalse(OcrCheck.spelledOut(read.copy(text = "全然違う文章です"), app))
        // A picture's description, however much it says, doesn't hide the text in the picture
        val reel = ScreenBlock("shengongfutiのリール動画です。いいね！ダブルタップで再生または一時停止します。", Box(0, 639, 1080, 1382))
        assertFalse(OcrCheck.spelledOut(ScreenBlock("いいね！", Box(400, 900, 560, 940), ocr = true), listOf(reel)))
    }

    @Test
    fun aLatinLineWithOneKanaIsASymbolMisread() {
        // A list's ○ read as る
        assertTrue(OcrCheck.isMisreadSymbol(ScreenBlock("る 5-danintransitive", Box(0, 0, 400, 30), ocr = true)))
        // Japanese words in it, or only a few letters: Japanese
        assertFalse(OcrCheck.isMisreadSymbol(ScreenBlock("Tokyo 東京", Box(0, 0, 400, 30), ocr = true)))
        assertFalse(OcrCheck.isMisreadSymbol(ScreenBlock("CDを買う", Box(0, 0, 400, 30), ocr = true)))
        assertFalse(OcrCheck.isMisreadSymbol(ScreenBlock("の", Box(0, 0, 40, 30), ocr = true)))
    }
}
