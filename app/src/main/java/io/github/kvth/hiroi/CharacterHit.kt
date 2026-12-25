package io.github.kvth.hiroi

import kotlin.math.hypot

/**
 * Which character of a text a tap is on, from where the app said its characters are (the app's
 * CharacterLocator).
 */
object CharacterHit {
    /**
     * Index into [characters] of the one at ([x], [y]): the one under it, or the nearest within
     * half a line (taps between lines); null if none is.
     */
    fun at(characters: List<BoxF?>, x: Float, y: Float): Int? {
        var best = -1
        var bestDistance = Float.MAX_VALUE
        for ((i, box) in placed(characters).withIndex()) {
            if (box == null || box.width <= 0 || box.height <= 0) continue
            val dx = maxOf(box.left - x, 0f, x - box.right)
            val dy = maxOf(box.top - y, 0f, y - box.bottom)
            val distance = hypot(dx, dy)
            if (distance < bestDistance && distance <= box.height / 2) {
                best = i
                bestDistance = distance
            }
        }
        return best.takeIf { it >= 0 }
    }

    /**
     * The place between two of [characters] nearest to ([x], [y]), for a selection's handle: 0
     * before the first, [characters]' size after the last. On the line (column of [vertical]
     * text) nearest across, however far it is (a handle dragged past the text stays at its end),
     * the character nearest along it, then before or after it as the point is before or after its
     * middle. Null if no character is placed.
     */
    fun boundaryAt(characters: List<BoxF?>, x: Float, y: Float, vertical: Boolean): Int? {
        // The characters' lines as TextLines makes them: a character level with the line so far is on it
        class Line(var box: BoxF, val characters: MutableList<Int>)
        val lines = mutableListOf<Line>()
        for ((i, box) in placed(characters).withIndex()) {
            if (box == null || box.width <= 0 || box.height <= 0) continue
            val last = lines.lastOrNull()
            if (last != null && if (vertical) box.centerX in last.box.left..last.box.right else box.centerY in last.box.top..last.box.bottom) {
                last.box = BoxF(minOf(last.box.left, box.left), minOf(last.box.top, box.top), maxOf(last.box.right, box.right), maxOf(last.box.bottom, box.bottom))
                last.characters += i
            } else {
                lines += Line(box, mutableListOf(i))
            }
        }
        fun across(box: BoxF) = if (vertical) maxOf(box.left - x, 0f, x - box.right) else maxOf(box.top - y, 0f, y - box.bottom)
        fun along(box: BoxF) = if (vertical) maxOf(box.top - y, 0f, y - box.bottom) else maxOf(box.left - x, 0f, x - box.right)
        val line = lines.minByOrNull { across(it.box) } ?: return null
        val best = line.characters.minBy { along(characters[it]!!) }
        val box = characters[best]!!
        val after = if (vertical) y > box.centerY else x > box.centerX
        return if (after) best + 1 else best
    }

    /**
     * [characters] without the boxes that hold other characters' (their middles): Chrome's
     * answer for a character it can't place (the space where a line wraps, a <br>, one it hasn't
     * loaded) is the whole element's box, which a tap anywhere in it would find first (the 29
     * characters of 「…とも書く。 b) これより前…」 in two lines, the space after 。 in both).
     * Only boxes bigger than most are looked at, so a long text is quick.
     */
    fun placed(characters: List<BoxF?>): List<BoxF?> {
        val boxes = characters.filterNotNull().filter { it.width > 0 && it.height > 0 }
        if (boxes.size < 2) return characters
        val areas = boxes.map { it.width * it.height }.sorted()
        val big = areas[areas.size / 2] * BIG
        return characters.map { box ->
            box?.takeUnless { box.width * box.height > big && boxes.any { other -> other != box && box.holds(other.centerX, other.centerY) } }
        }
    }

    private fun BoxF.holds(x: Float, y: Float) = left < x && x < right && top < y && y < bottom

    /** How many times a typical character's area a box has to be to be looked at */
    private const val BIG = 1.5f
}
