package io.github.kvth.hiroi

import org.junit.Assert.assertEquals
import org.junit.Test

class BoxComparisonTest {
    @Test
    fun overlapIsOfTheAreaCoveredTogether() {
        assertEquals(1.0, BoxComparison.overlap(Box(0, 0, 10, 10), Box(0, 0, 10, 10)), 0.0)
        assertEquals(1.0 / 3, BoxComparison.overlap(Box(0, 0, 10, 10), Box(5, 0, 15, 10)), 1e-9)
        assertEquals(0.0, BoxComparison.overlap(Box(0, 0, 10, 10), Box(10, 0, 20, 10)), 0.0)
        assertEquals(1.0, BoxComparison.overlap(Box(5, 5, 5, 5), Box(5, 5, 5, 5)), 0.0)
    }
}
