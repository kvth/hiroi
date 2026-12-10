package io.github.kvth.hiroi.ocr

import io.github.kvth.hiroi.BoxF
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class InpaintTest {
    @Test
    fun aHoleInAGradientIsFilledWithTheGradient() {
        // Red rising from left to right, blue from top to bottom; text taken out of the middle
        val w = 200
        val h = 100
        val picture = Picture(w, h, IntArray(w * h) { i -> (0xff shl 24) or ((i % w * 255 / (w - 1)) shl 16) or ((i / w * 255 / (h - 1))) })
        val hole = BooleanArray(w * h) { i -> i % w in 60 until 140 && i / w in 30 until 70 }
        val filled = Inpaint.fill(picture, hole)
        for (i in filled.pixels.indices) {
            if (!hole[i]) assertEquals(picture.pixels[i], filled.pixels[i])
            else {
                val red = (filled.pixels[i] shr 16) and 0xff
                val blue = filled.pixels[i] and 0xff
                assertTrue("$i: red $red", abs(red - (i % w * 255 / (w - 1))) <= 40)
                assertTrue("$i: blue $blue", abs(blue - (i / w * 255 / (h - 1))) <= 40)
            }
        }
    }

    @Test
    fun aFlatBackgroundStaysFlat() {
        val picture = Picture(50, 50, IntArray(2500) { if (it % 50 in 20..30 && it / 50 in 20..30) 0xff000000.toInt() else 0xff336699.toInt() })
        val filled = Inpaint.fill(picture, BooleanArray(2500) { it % 50 in 18..32 && it / 50 in 18..32 })
        assertTrue(filled.pixels.all { it == 0xff336699.toInt() })
    }

    @Test
    fun aTurnedGlyphCoversItsTurnedBox() {
        // A glyph 40 by 10 at (50, 50), turned 90°: 10 wide and 40 high on the screen
        val covered = Inpaint.covered(100, 100, 0, 0, listOf(BoxF(30f, 45f, 70f, 55f)), 90f, 0f)
        assertTrue(covered[30 * 100 + 50])
        assertTrue(covered[68 * 100 + 50])
        assertFalse(covered[50 * 100 + 35])
        assertFalse(covered[50 * 100 + 65])
    }
}
