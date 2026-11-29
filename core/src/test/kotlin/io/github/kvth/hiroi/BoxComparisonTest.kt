package io.github.kvth.hiroi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class BoxComparisonTest {
    private fun block(text: String, left: Int, top: Int, ocr: Boolean = false) = ScreenBlock(text, Box(left, top, left + 100, top + 50), ocr = ocr)

    @Test
    fun pairsBoxesByTextAndPlace() {
        val saved = listOf(block("猫", 0, 0), block("犬", 0, 100), block("鳥", 0, 200), block("写真", 0, 300, ocr = true))
        val now = listOf(
            block("猫", 2, 1), // moved a little
            block("太", 0, 100), // read differently
            block("魚", 500, 500), // new
            block("写真", 0, 300, ocr = true),
        )
        val comparison = BoxComparison.of(saved, now)
        assertEquals(listOf("猫", "写真"), comparison.same.map { it.text })
        assertEquals(listOf("犬" to "太"), comparison.changed.map { (a, b) -> a.text to b.text })
        assertEquals(listOf("鳥"), comparison.gone.map { it.text })
        assertEquals(listOf("魚"), comparison.added.map { it.text })
        assertFalse(comparison.unchanged)
        assertTrue(BoxComparison.of(saved, saved).unchanged)
    }

    @Test
    fun matchesTheSameTextBeforeAnotherInTheSamePlace() {
        // Two boxes over each other: each goes with the one of its own text
        val saved = listOf(block("上", 0, 0), block("下", 0, 10))
        val now = listOf(block("下", 0, 10), block("上", 0, 0))
        assertTrue(BoxComparison.of(saved, now).unchanged)
    }

    @Test
    fun appAndOcrBoxesDontMatch() {
        val comparison = BoxComparison.of(listOf(block("猫", 0, 0)), listOf(block("猫", 0, 0, ocr = true)))
        assertEquals(1, comparison.gone.size)
        assertEquals(1, comparison.added.size)
    }

    @Test
    fun overlapIsOfTheAreaCoveredTogether() {
        assertEquals(1.0, BoxComparison.overlap(Box(0, 0, 10, 10), Box(0, 0, 10, 10)), 0.0)
        assertEquals(1.0 / 3, BoxComparison.overlap(Box(0, 0, 10, 10), Box(5, 0, 15, 10)), 1e-9)
        assertEquals(0.0, BoxComparison.overlap(Box(0, 0, 10, 10), Box(10, 0, 20, 10)), 0.0)
        assertEquals(1.0, BoxComparison.overlap(Box(5, 5, 5, 5), Box(5, 5, 5, 5)), 0.0)
    }
}
