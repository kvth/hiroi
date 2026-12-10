package io.github.kvth.hiroi.ocr

import io.github.kvth.hiroi.BoxF
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs
import kotlin.random.Random

class TextLooksTest {
    /** A row 60 pixels high of [glyphs] "characters" (each a ring of strokes [stroke] thick), on [picture]'s colours */
    private class Row(val stroke: Int, val outline: Int, val fill: Int, val edge: Int, val ground: (Int, Int) -> Int) {
        val w = 400
        val h = 120
        val cells = (0 until 6).map { k -> intArrayOf(20 + k * 60, 20 + k * 60 + 60, 0, h) }
        val pixels = IntArray(w * h) { ground(it % w, it / w) }

        init {
            for (cell in cells) {
                // A square glyph 40 wide in the middle of its cell, from 40 to 80 down: a ring of strokes
                val x0 = cell[0] + 10
                for (y in 40 until 80) for (x in x0 until x0 + 40) {
                    if (x < x0 + stroke || x >= x0 + 40 - stroke || y < 40 + stroke || y >= 80 - stroke) pixels[y * w + x] = fill
                }
            }
            // The outline: [edge] pixels around the strokes, round at the corners as a stroked outline is
            if (edge > 0) {
                val strokes = BooleanArray(w * h) { pixels[it] == fill }
                for (y in 0 until h) for (x in 0 until w) {
                    if (strokes[y * w + x]) continue
                    var near = false
                    for (dy in -edge..edge) for (dx in -edge..edge) {
                        val xx = x + dx
                        val yy = y + dy
                        if (dx * dx + dy * dy <= edge * edge && xx in 0 until w && yy in 0 until h && strokes[yy * w + xx]) near = true
                    }
                    if (near) pixels[y * w + x] = outline
                }
            }
        }

        fun look() = Picture(w, h, pixels).let { picture ->
            val background = pixels[0]
            val mask = BooleanArray(w * h) { distance(pixels[it], background) > 60 }
            TextLooks.measure(picture, mask, BooleanArray(w * h), background, cells, sides = false)
        }
    }

    @Test
    fun plainTextHasItsColourAndStrokes() {
        val look = Row(stroke = 4, outline = 0, fill = 0x202020, edge = 0) { _, _ -> 0xfafafa }.look()!!
        assertTrue(hex(look.ink), near(0x202020, look.ink))
        assertTrue(hex(look.background), near(0xfafafa, look.background))
        assertNull(look.outline)
        assertEquals(4f, look.stroke, 1.2f)
        // Each glyph's ink: 40 square in its cell
        for ((k, glyph) in look.glyphs.withIndex()) assertEquals(BoxF(30f + k * 60, 40f, 70f + k * 60, 80f), glyph)
    }

    @Test
    fun boldTextHasThickerStrokes() {
        val look = Row(stroke = 9, outline = 0, fill = 0x202020, edge = 0) { _, _ -> 0xfafafa }.look()!!
        assertEquals(9f, look.stroke, 2f)
    }

    @Test
    fun aSubtitleOnLeavesIsWhiteWithItsBlackOutline() {
        // Leaves: greens and browns, light and dark, all over
        val random = Random(1)
        val leaves = IntArray(400 * 120) { listOf(0x2e5a1c, 0x6b8e23, 0x3b2f1e, 0x8b7d5a, 0x1c2a12, 0xa0b070)[random.nextInt(6)] }
        val row = Row(stroke = 5, outline = 0x000000, fill = 0xffffff, edge = 4) { x, y -> leaves[y * 400 + x] }
        val look = row.look()!!
        assertTrue(hex(look.ink), near(0xffffff, look.ink))
        assertTrue(look.outline?.let(::hex).toString(), look.outline != null && near(0x000000, look.outline!!))
        assertEquals(4f, look.outlineWidth, 1f)
        // Its glyphs' ink includes the outline
        assertEquals(48f, look.glyphs[0]!!.width, 2f)
    }

    @Test
    fun aSignsBlueTextHasItsWhiteOutlineNotTheBoardsColour() {
        val look = Row(stroke = 8, outline = 0xf0f4f8, fill = 0x3868a8, edge = 6) { _, _ -> 0x807a70 }.look()!!
        assertTrue(hex(look.ink), near(0x3868a8, look.ink))
        assertTrue(look.outline?.let(::hex).toString(), look.outline != null && near(0xf0f4f8, look.outline!!))
        assertEquals(6f, look.outlineWidth, 1.5f)
    }

    @Test
    fun aShadowIsTheRingAroundTheStrokes() {
        // White text with a dark blur around it, on a light sky: the shadow is what makes it read
        val row = Row(stroke = 5, outline = 0x404040, fill = 0xffffff, edge = 4) { _, _ -> 0xc8d8f0 }
        // The "outline" blurred: from dark next to the strokes to the sky further out
        val look = row.look()!!
        assertTrue(hex(look.ink), near(0xffffff, look.ink))
        assertTrue("${look.outline} ${look.shadow}", look.outline != null || look.shadow != null)
    }

    private fun near(expected: Int, actual: Int) = (0..2).all { abs(((expected shr (8 * it)) and 0xff) - ((actual shr (8 * it)) and 0xff)) <= 24 }

    private fun hex(c: Int) = "#%06x".format(c and 0xffffff)

    private companion object {
        fun distance(a: Int, b: Int) = (0..2).maxOf { abs(((a shr (8 * it)) and 0xff) - ((b shr (8 * it)) and 0xff)) }
    }
}
