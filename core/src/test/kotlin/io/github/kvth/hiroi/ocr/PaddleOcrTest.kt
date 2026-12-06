package io.github.kvth.hiroi.ocr

import io.github.kvth.hiroi.Box
import org.junit.Assert.assertEquals
import org.junit.Test

/** PaddleOcr's own steps, with models that give what the test says (PaddleOcrModelsTest runs the real ones) */
class PaddleOcrTest {

    @Test
    fun aGlyphFoundInPartsIsOneBox() {
        // 犇's top and bottom, as the detector found them on a reel
        assertEquals(listOf(Box(335, 607, 680, 970)), PaddleOcr.merge(listOf(Box(339, 607, 672, 830), Box(335, 719, 680, 970))))
    }

    @Test
    fun linesThatOverlapStayApart() {
        // A paragraph's lines, grown into each other a little, and a column with its furigana
        val lines = listOf(Box(40, 100, 1000, 160), Box(40, 150, 1000, 210))
        assertEquals(lines, PaddleOcr.merge(lines))
        val column = listOf(Box(500, 100, 560, 900), Box(550, 120, 580, 220))
        assertEquals(column, PaddleOcr.merge(column))
    }

    @Test
    fun aPictureTurnsLeft() {
        // 1 2 3      3 6
        // 4 5 6  →   2 5
        //            1 4
        val turned = Picture(3, 2, intArrayOf(1, 2, 3, 4, 5, 6)).turnedLeft()
        assertEquals(2, turned.width)
        assertEquals(3, turned.height)
        assertEquals(listOf(3, 6, 2, 5, 1, 4), turned.pixels.toList())
    }

    @Test
    fun scalingKeepsAPlainPicturePlain() {
        val grey = 0xff808080.toInt()
        assertEquals(setOf(grey), Picture(10, 10, IntArray(100) { grey }).scaled(7, 3).pixels.toSet())
    }

    @Test
    fun onlyTheCharactersItMayReadAreRead() {
        // The recognizer finds 魉 likeliest, then 魎: Hiroi takes 魎 (魉 is only Chinese)
        val characters = "+魍\n-魉\n+魎"
        val picture = Picture(200, 100, IntArray(200 * 100) { x -> if (x % 200 in 60..140 && x / 200 in 30..70) 0xff000000.toInt() else -1 })
        val detector = OcrModel { _, shape ->
            val h = shape[2].toInt()
            val w = shape[3].toInt()
            // The middle of the dark patch
            Tensor(FloatArray(w * h) { i -> if (i % w in w * 35 / 100..w * 65 / 100 && i / w in h * 40 / 100..h * 60 / 100) 1f else 0f }, longArrayOf(1, 1, h.toLong(), w.toLong()))
        }
        // Classes: blank, 魍, 魉, 魎, space. Steps: 魍, blank, 魉 (then 魎), 魉 (then 魎)
        val steps = listOf(
            floatArrayOf(0.1f, 0.9f, 0f, 0f, 0f),
            floatArrayOf(0.9f, 0f, 0.1f, 0f, 0f),
            floatArrayOf(0f, 0f, 0.8f, 0.2f, 0f),
            floatArrayOf(0f, 0f, 0.7f, 0.3f, 0f),
        )
        val recognizer = OcrModel { _, _ -> Tensor(steps.flatMap { it.toList() }.toFloatArray(), longArrayOf(1, 4, 5)) }
        val lines = PaddleOcr(detector, recognizer, characters).read(picture)
        assertEquals(listOf("魍魎"), lines.map { it.text })
        assertEquals(2, lines.single().characters.size)
    }
}
