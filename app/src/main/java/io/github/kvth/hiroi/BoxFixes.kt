package io.github.kvth.hiroi

import android.graphics.Rect

/**
 * What was done by hand to a screen's boxes, beyond joining and correcting them, while the
 * overlay shows it: [areas] read again by OCR (Read area, a box's Read again), each taking the
 * place of the boxes in it, and boxes [removed] as not text (Not text). [applied] makes the boxes
 * shown from those read with the screen, so they stay fixed when OCR adds its boxes. A saved
 * screen keeps them ([fromSaved]).
 */
class BoxFixes {
    /** An area read by hand ([TextBlock.area]) and the boxes OCR read in it */
    class Area(val area: Rect, val blocks: List<TextBlock>)

    /** In the order they were read: a later one takes the place of an earlier one's boxes where they overlap */
    val areas = mutableListOf<Area>()

    /** Boxes as read (the app's, OCR's or an area's) that aren't text */
    val removed = mutableListOf<TextBlock>()

    fun clear() {
        areas.clear()
        removed.clear()
    }

    fun isEmpty() = areas.isEmpty() && removed.isEmpty()

    /**
     * [read] (the boxes read with the screen) as fixed: each area's boxes where those whose middle
     * is in it were (else after them all), and without the boxes removed.
     */
    fun applied(read: List<TextBlock>): List<TextBlock> {
        var boxes = read
        for (area in areas) {
            val fixed = mutableListOf<TextBlock>()
            var placed = false
            for (box in boxes) {
                if (!area.covers(box)) fixed += box
                else if (!placed) fixed += area.blocks.also { placed = true }
            }
            if (!placed) fixed += area.blocks
            boxes = fixed
        }
        return boxes.filterNot { box -> removed.any { same(it, box) } }
    }

    /** The area [block] (as read, an area's) was read in, if it was */
    fun areaOf(block: TextBlock): Area? = areas.lastOrNull { area -> area.blocks.any { it == block } }

    private fun Area.covers(block: TextBlock) = area.contains(block.bounds.centerX(), block.bounds.centerY())

    companion object {
        /**
         * A box as the same one read again: its text, from the app or OCR alike, where it was; or
         * OCR's in the same place ([BoxComparison.SAME_PLACE]) with any text, as OCR reads what
         * isn't text differently each time (a saved screen's picture, read again: 品。 as 口。0。)
         */
        fun same(a: TextBlock, b: TextBlock) = a.ocr == b.ocr && (
            a.text == b.text && Rect.intersects(a.bounds, b.bounds) ||
                a.ocr && BoxComparison.overlap(a.bounds.box(), b.bounds.box()) >= BoxComparison.SAME_PLACE
            )

        /**
         * What a replayed screen's boxes had done to them when it was saved: its boxes read from
         * an area by hand ([saved], as read, so corrected again as the others are) and those
         * [removed] as not text.
         */
        fun fromSaved(saved: List<TextBlock>, removed: List<TextBlock>): BoxFixes = BoxFixes().apply {
            val read = saved.map { it.original ?: it }.filter { it.area != null }
            for ((area, blocks) in read.groupBy { it.area!! }) areas += Area(area, blocks)
            this.removed += removed
        }
    }
}
