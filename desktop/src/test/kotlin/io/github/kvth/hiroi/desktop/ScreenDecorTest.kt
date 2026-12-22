package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.Box
import io.github.kvth.hiroi.BoxF
import io.github.kvth.hiroi.ScreenBlock
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ScreenDecorTest {
    /** [text] in rows of [perRow] characters, 40 pixels each */
    private fun rows(text: String, perRow: Int) = ScreenBlock(
        text, Box(0, 0, perRow * 40, (text.length + perRow - 1) / perRow * 50),
        text.indices.map { i -> BoxF((i % perRow) * 40f, (i / perRow) * 50f, (i % perRow + 1) * 40f, (i / perRow) * 50f + 40f) },
        ocr = true,
    )

    /** [text] in a column, 40 pixels a character */
    private fun column(text: String) = ScreenBlock(text, Box(0, 0, 40, text.length * 40), text.indices.map { i -> BoxF(0f, i * 40f, 40f, (i + 1) * 40f) }, ocr = true)

    @Test
    fun rowsAndColumnsAreToldApart() {
        assertFalse(ScreenDecor.isVertical(rows("朝の駅前は", 5)))
        assertTrue(ScreenDecor.isVertical(column("入口")))
    }

    @Test
    fun textAcrossTwoRowsIsALineOnEach() {
        // 通勤客 from the end of the first row of four into the second
        val lines = ScreenDecor.lines(rows("朝の駅通勤客で", 4), 3, 6, vertical = false)
        assertEquals(listOf(BoxF(120f, 0f, 160f, 40f), BoxF(0f, 50f, 80f, 90f)), lines)
        assertEquals(listOf(BoxF(0f, 40f, 40f, 120f)), ScreenDecor.lines(column("入口です"), 1, 3, vertical = true))
    }
}
