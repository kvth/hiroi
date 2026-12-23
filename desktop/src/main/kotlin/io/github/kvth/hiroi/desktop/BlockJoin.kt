package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.BoxF
import io.github.kvth.hiroi.ScreenBlock

/**
 * Boxes joined by hand (the overlay's Join), as the app's TextBlock.joinedWith: one box with the
 * other's text after this one's, so a sentence split over speech bubbles or lines is looked up,
 * translated, shared and put on a card as one. The parts it was joined from are kept beside it
 * by the overlay, which draws them as they were.
 */
object BlockJoin {
    /**
     * [first] and [second] as one: [second]'s text after [first]'s, with a space between only
     * where both sides are Latin letters or digits, their characters' places, OCR's look of them
     * (where both have one), furigana and links with them, the box around both.
     */
    fun join(first: ScreenBlock, second: ScreenBlock): ScreenBlock {
        fun latin(c: Char?) = c != null && c.code < 0x80 && c.isLetterOrDigit()
        val separator = if (latin(first.text.lastOrNull()) && latin(second.text.firstOrNull())) " " else ""
        val secondStart = first.text.length + separator.length
        fun <T> own(block: ScreenBlock, all: List<T?>?) = block.text.indices.map { all?.getOrNull(block.textOffset + it) }
        val characters = (own(first, first.characters) + List(separator.length) { null } + own(second, second.characters))
            .takeIf { list -> list.any { it != null } }
        val look = if (first.look != null && second.look != null) {
            first.look!!.copy(
                glyphs = own(first, first.look!!.glyphs) + List(separator.length) { null } + own(second, second.look!!.glyphs),
                alternatives = own(first, first.look!!.alternatives).map { it.orEmpty() } + List(separator.length) { emptyList() } +
                    own(second, second.look!!.alternatives).map { it.orEmpty() },
            )
        } else null
        fun rubies(block: ScreenBlock, shift: Int) = block.rubies
            .map { it.copy(start = it.start - block.textOffset + shift, end = it.end - block.textOffset + shift) }
            .filter { it.start >= shift && it.end <= shift + block.text.length }
        fun links(block: ScreenBlock, shift: Int) = block.links
            .map { it.copy(start = maxOf(0, it.start - block.textOffset) + shift, end = minOf(block.text.length, it.end - block.textOffset) + shift) }
            .filter { it.start < it.end }
        return ScreenBlock(
            text = first.text + separator + second.text,
            bounds = first.bounds.union(second.bounds),
            characters = characters,
            ocr = first.ocr && second.ocr,
            rubies = rubies(first, 0) + rubies(second, secondStart),
            look = look,
            links = links(first, 0) + links(second, secondStart),
            anchor = first.anchor ?: second.anchor,
        )
    }

    /**
     * [parts] (boxes joined, in their order) in groups that touch or nearly do, each group's
     * indices in order: a paragraph's lines are one, speech bubbles apart are one each. Two boxes
     * are near where the gap between them is under half the smaller one's short side.
     */
    fun groups(parts: List<BoxF>): List<List<Int>> {
        val group = IntArray(parts.size) { it }
        fun root(i: Int): Int = if (group[i] == i) i else root(group[i]).also { group[i] = it }
        for (i in parts.indices) for (j in i + 1 until parts.size) {
            val a = parts[i]
            val b = parts[j]
            val slack = minOf(minOf(a.width, a.height), minOf(b.width, b.height)) / 2
            if (a.outset(slack).intersects(b)) group[root(j)] = root(i)
        }
        return parts.indices.groupBy(::root).values.map { it.sorted() }.sortedBy { it.first() }
    }
}
