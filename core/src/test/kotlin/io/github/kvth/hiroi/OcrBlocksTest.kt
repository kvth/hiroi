package io.github.kvth.hiroi

import io.github.kvth.hiroi.ocr.OcrLine
import org.junit.Assert.assertEquals
import org.junit.Test

/** OCR's lines put together into blocks (PaddleOcrModelsTest does it on pages read with the real models) */
class OcrBlocksTest {

    /** A column OCR read: [text] from [top] down, characters [size] square, in a box grown a little around them */
    private fun column(text: String, left: Int, top: Int, size: Int = 40): ScreenBlock {
        val characters = text.indices.map { i -> BoxF(left.toFloat(), (top + i * size).toFloat(), (left + size).toFloat(), (top + (i + 1) * size).toFloat()) }
        return ScreenBlock(text, Box(left - 8, top - 8, left + size + 8, top + text.length * size + 8), characters, ocr = true)
    }

    /** A row OCR read: [text] from [left] on, in a box grown [grown] around it */
    private fun row(text: String, left: Int, top: Int, size: Int = 40, grown: Int = 8): ScreenBlock {
        val characters = text.indices.map { i -> BoxF((left + i * size).toFloat(), top.toFloat(), (left + (i + 1) * size).toFloat(), (top + size).toFloat()) }
        return ScreenBlock(text, Box(left - grown, top - grown, left + text.length * size + grown, top + size + grown), characters, ocr = true)
    }

    private fun texts(vararg lines: ScreenBlock) = OcrBlocks.group(lines.toList()).map { it.text }

    /** [block] as the line OCR read */
    private fun line(block: ScreenBlock, vertical: Boolean = false) = OcrLine(block.text, block.bounds, block.characters!!, vertical, 0.9f)

    @Test
    fun aPictureReadAloneKeepsItsJapaneseLinesInBlocks() {
        // The desktop's screens: a bubble's columns together, its furigana and the Latin line left out
        val blocks = OcrBlocks.ofPicture(
            listOf(
                line(column("行くつもりか？", 540, 100), vertical = true),
                line(column("お前、本気で", 600, 100), vertical = true),
                OcrLine("ほん", Box(644, 220, 662, 260), listOf(BoxF(644f, 220f, 662f, 240f), BoxF(644f, 240f, 662f, 260f)), true, 0.9f),
                line(row("Settings", 40, 600)),
            ),
        )
        assertEquals(listOf("お前、本気で行くつもりか？"), blocks.map { it.text })
        assertEquals(true, blocks.single().ocr)
    }

    @Test
    fun aBubblesColumnsAreOneBlockReadFromRightToLeft() {
        // Read in any order; the shorter last column starts at the top too
        val blocks = OcrBlocks.group(listOf(column("行くつもりか？", 540, 100), column("お前、本気で", 600, 100), column("なあ", 480, 100)))
        assertEquals(listOf("お前、本気で行くつもりか？なあ"), blocks.map { it.text })
        assertEquals(Box(472, 92, 648, 388), blocks.single().bounds)
        // Each character keeps its place: 行 is the first of the second column
        assertEquals(BoxF(540f, 100f, 580f, 140f), blocks.single().characters!![6])
        assertEquals(true, blocks.single().ocr)
    }

    @Test
    fun bubblesApartStayApart() {
        // Two bubbles side by side, two characters and more between them; a sound effect twice the size
        assertEquals(listOf("右の吹き出し", "左の吹き出し", "ドン"), texts(column("右の吹き出し", 600, 100), column("左の吹き出し", 450, 100), column("ドン", 520, 400, size = 80)))
        // A column that starts far lower isn't the next one of a bubble
        assertEquals(listOf("上の吹き出し", "下の吹き出し"), texts(column("上の吹き出し", 600, 100), column("下の吹き出し", 550, 420)))
    }

    @Test
    fun furiganaStaysBesideItsColumn() {
        assertEquals(listOf("轟いた", "とどろ"), texts(column("轟いた", 600, 100), column("とどろ", 645, 100, size = 20)))
    }

    @Test
    fun aColumnCutInPiecesIsOneLine() {
        // The detector cut 東京ラーメンは駅から at a gap; the column beside it is another paragraph, further away
        assertEquals(listOf("東京ラーメンは駅から", "ゆっくりしていってね"), texts(column("東京ラー", 600, 100), column("メンは駅から", 600, 262), column("ゆっくりしていってね", 470, 100)))
    }

    @Test
    fun aParagraphsRowsAreOneBlock() {
        // Wrapped: the first row as long as the next or longer; centred, as in a bubble
        assertEquals(listOf("朝の駅前は通勤客で犇めいていた。"), texts(row("朝の駅前は通勤客で", 40, 100), row("犇めいていた。", 40, 160)))
        assertEquals(listOf("まさか、こんな所で会うとは"), texts(row("まさか、", 200, 100), row("こんな所で会うとは", 120, 160)))
        // The next paragraph, further down; a menu's items, each shorter than the next
        assertEquals(listOf("一つ目の段落です。", "二つ目の段落です。"), texts(row("一つ目の段落です。", 40, 100), row("二つ目の段落です。", 40, 210)))
        assertEquals(listOf("設定", "つづきから"), texts(row("設定", 40, 100), row("つづきから", 40, 160)))
    }

    @Test
    fun rowsPastAnEmptyLineAreBlocksOfTheirOwn() {
        // A note in GitJournal: rows 1.3 characters apart, in boxes grown a third of one above and
        // below; past an empty line, less than a character between the boxes
        fun row(text: String, line: Int) = row(text, 40, 100 + line * 52, grown = 14)
        assertEquals(listOf("構わない", "轟く"), texts(row("構わない", 0), row("轟く", 2)))
        assertEquals(listOf("一つ目の段落です。", "二つ目の段落です。"), texts(row("一つ目の段落です。", 0), row("二つ目の段落です。", 2)))
        // Wrapped, in the next line: one block
        assertEquals(listOf("朝の駅前は通勤客で犇めいていた。"), texts(row("朝の駅前は通勤客で", 0), row("犇めいていた。", 1)))
    }

    @Test
    fun aSpaceGoesOnlyBetweenWordsInLatinScript() {
        assertEquals(listOf("Hello world"), texts(row("Hello", 40, 100), row("world", 40, 160)))
    }

    @Test
    fun aBlockKeepsItsLinesLooks() {
        fun BoxF.ink() = BoxF(left + 4, top + 4, right - 4, bottom - 4)
        fun looked(line: ScreenBlock, ink: Int) = line.copy(look = TextLook(ink, 0xFFFFFFFF.toInt(), line.characters!!.map { it?.ink() }))
        val block = OcrBlocks.group(listOf(looked(row("Hello there", 40, 100), 0xFF222222.toInt()), looked(row("world", 40, 160), 0xFF000000.toInt()))).single()
        assertEquals("Hello there world", block.text)
        // Each character's ink where it is, none for the space put between; the colours of the longer line
        assertEquals(block.characters!!.map { it?.ink() }, block.look!!.glyphs)
        assertEquals(null, block.look!!.glyphs[11])
        assertEquals(0xFF222222.toInt(), block.look!!.ink)
    }
}
