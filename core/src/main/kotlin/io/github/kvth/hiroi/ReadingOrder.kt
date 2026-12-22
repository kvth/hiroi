package io.github.kvth.hiroi

/**
 * The order a screen's boxes are read in, for going on from one box to the next (a swipe past a
 * box's last word): in rows from top to bottom, a row being the boxes beside each other, read
 * from right to left where most of them are vertical text (manga's speech bubbles, a novel's
 * columns), else from left to right. Boxes of vertical text are in a row with the row's first
 * box if they overlap it from top to bottom at all, as the bubbles of a manga panel start at
 * different heights; others where they overlap by half the shorter's height, so that a page's
 * lines, which nearly touch, aren't one row.
 */
object ReadingOrder {
    class Item(val box: Box, val vertical: Boolean)

    /** The indices of [items] in reading order */
    fun of(items: List<Item>): List<Int> {
        val rows = mutableListOf<Row>()
        for (i in items.indices.sortedBy { items[it].box.top }) {
            val item = items[i]
            val row = rows.firstOrNull { it.takes(item) }
            if (row == null) rows += Row(item, i) else row.add(item, i)
        }
        return rows.flatMap { it.inOrder(items) }
    }

    /** The index of the box after the one at [from] in reading order, or before it; null at either end */
    fun step(items: List<Item>, from: Int, next: Boolean): Int? {
        val order = of(items)
        val at = order.indexOf(from)
        if (at < 0) return null
        return order.getOrNull(if (next) at + 1 else at - 1)
    }

    private class Row(first: Item, index: Int) {
        private val vertical = first.vertical
        private var top = first.box.top
        private var bottom = first.box.bottom
        private val members = mutableListOf(index)

        fun takes(item: Item): Boolean {
            val overlap = minOf(bottom, item.box.bottom) - maxOf(top, item.box.top)
            if (overlap <= 0) return false
            return (vertical && item.vertical) || overlap * 2 >= minOf(bottom - top, item.box.height)
        }

        fun add(item: Item, index: Int) {
            members += index
            top = minOf(top, item.box.top)
            bottom = maxOf(bottom, item.box.bottom)
        }

        fun inOrder(items: List<Item>): List<Int> {
            val rightToLeft = members.count { items[it].vertical } * 2 > members.size
            return if (rightToLeft) members.sortedByDescending { items[it].box.right } else members.sortedBy { items[it].box.left }
        }
    }
}
