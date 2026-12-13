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
