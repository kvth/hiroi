package io.github.kvth.hiroi

import io.github.kvth.hiroi.ReadingOrder.Item
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ReadingOrderTest {
    private fun line(left: Int, top: Int, right: Int, bottom: Int) = Item(Box(left, top, right, bottom), vertical = false)
    private fun column(left: Int, top: Int, right: Int, bottom: Int) = Item(Box(left, top, right, bottom), vertical = true)

    @Test
    fun linesFromTopToBottomAndBoxesBesideEachOtherFromLeftToRight() {
        // Given out of order: a list item's text and its time on the right, a line under them, a title above
        val items = listOf(
            line(40, 200, 600, 240),
            line(40, 300, 900, 340),
            line(40, 20, 900, 80),
            line(700, 205, 900, 235),
        )
        assertEquals(listOf(2, 0, 3, 1), ReadingOrder.of(items))
    }

    @Test
    fun linesThatOnlyJustOverlapAreRowsOfTheirOwn() {
        // A paragraph's lines, each a box, the second's top a little over the first's bottom; the second starts further left
        val items = listOf(line(100, 100, 900, 150), line(40, 140, 900, 190))
        assertEquals(listOf(0, 1), ReadingOrder.of(items))
    }

    @Test
    fun speechBubblesFromRightToLeftThenTheNextRowOfPanels() {
        val items = listOf(
            // The top panels: the bubble on the left starts higher than the one on the right, which still comes first
            column(100, 100, 200, 400),
            column(700, 300, 800, 600),
            column(400, 150, 480, 350),
            // The panels under them
            column(150, 900, 250, 1200),
            column(650, 950, 750, 1150),
        )
        assertEquals(listOf(1, 2, 0, 4, 3), ReadingOrder.of(items))
    }

    @Test
    fun aRowGoesTheWayMostOfItsBoxesAre() {
        val items = listOf(
            // The app's title bar, horizontal, over a manga page
            line(40, 20, 400, 80),
            line(500, 20, 900, 80),
            // A page's bubbles, and a sound effect OCR read as a horizontal line among them
            column(100, 300, 200, 600),
            line(300, 400, 500, 440),
            column(700, 300, 800, 600),
        )
        assertEquals(listOf(0, 1, 4, 3, 2), ReadingOrder.of(items))
    }

    @Test
    fun stepsToTheNextBoxOrTheOneBeforeAndStopsAtEitherEnd() {
        val items = listOf(column(100, 100, 200, 400), column(700, 100, 800, 400), column(400, 100, 500, 400))
        assertEquals(2, ReadingOrder.step(items, 1, next = true))
        assertEquals(0, ReadingOrder.step(items, 2, next = true))
        assertEquals(2, ReadingOrder.step(items, 0, next = false))
        assertNull(ReadingOrder.step(items, 0, next = true))
        assertNull(ReadingOrder.step(items, 1, next = false))
    }
}
