package io.github.kvth.hiroi

/**
 * A text corrected by hand, [old] to [new]: which of the old text's characters each new one is
 * or takes the place of, so what was known about the old text's characters (where they are on
 * screen, the furigana and links over them) goes with them. The characters both have in common
 * (the longest run of them in order) are kept; the others between two kept ones take the place
 * of the old ones there, spread over them, and those typed where nothing was replaced go with the
 * character before them (the first, at the start).
 */
class TextEdit private constructor(val old: String, val new: String, private val origins: IntArray, private val kept: BooleanArray) {
    /** The old character the new one at [index] is, or takes the place of; null if the old text was empty */
    fun origin(index: Int): Int? = origins[index].takeIf { it >= 0 }

    /** Whether the new character at [index] is its [origin] as it was */
    fun kept(index: Int): Boolean = kept[index]

    /** Where the old text's place [offset] (before its character there) is in the new text */
    fun offset(offset: Int): Int {
        var i = 0
        while (i < origins.size && origins[i] < offset) i++
        return i
    }

    /** The old text's characters [start] to [end] in the new text, if any are left */
    fun span(start: Int, end: Int): IntRange? {
        val from = offset(start)
        val to = offset(end)
        return if (from < to) from until to else null
    }

    /** The old text's characters [start] to [end] in the new text, if they're all there as they were and nothing was typed among them */
    fun unchanged(start: Int, end: Int): IntRange? {
        val range = span(start, end) ?: return null
        if (range.last - range.first + 1 != end - start || range.any { !kept[it] }) return null
        return range
    }

    /**
     * Where the new text's characters are, from where the old text's are ([old], one each): where
     * the one they are or take the place of was, shared out along the line (down it, [vertical])
     * among those that take the place of the same one.
     */
    fun places(old: List<BoxF?>, vertical: Boolean): List<BoxF?> {
        val places = arrayOfNulls<BoxF>(new.length)
        var i = 0
        while (i < new.length) {
            val origin = origin(i)
            var n = 1
            while (i + n < new.length && origin(i + n) == origin) n++
            val box = origin?.let(old::getOrNull)
            if (box != null) for (k in 0 until n) {
                places[i + k] = if (vertical) {
                    BoxF(box.left, box.top + box.height * k / n, box.right, box.top + box.height * (k + 1) / n)
                } else {
                    BoxF(box.left + box.width * k / n, box.top, box.left + box.width * (k + 1) / n, box.bottom)
                }
            }
            i += n
        }
        return places.toList()
    }

    companion object {
        /** Beyond this many old characters times new between what both start and end with, the characters aren't matched up */
        private const val MAX_CELLS = 1_000_000

        fun of(old: String, new: String): TextEdit {
            var prefix = 0
            while (prefix < old.length && prefix < new.length && old[prefix] == new[prefix]) prefix++
            var suffix = 0
            while (suffix < old.length - prefix && suffix < new.length - prefix && old[old.length - 1 - suffix] == new[new.length - 1 - suffix]) suffix++
            // The characters the middles have in common, as pairs of old and new indices, in order
            val pairs = mutableListOf<Pair<Int, Int>>()
            for (i in 0 until prefix) pairs += i to i
            pairs += common(old, prefix, old.length - suffix, new, prefix, new.length - suffix)
            for (k in suffix downTo 1) pairs += old.length - k to new.length - k
            val origins = IntArray(new.length) { -1 }
            val kept = BooleanArray(new.length)
            var oldAt = 0
            var newAt = 0
            for ((o, n) in pairs + (old.length to new.length)) {
                // Between two kept characters: the new ones take the old ones' places, spread over them
                val replaced = o - oldAt
                val typed = n - newAt
                for (k in 0 until typed) origins[newAt + k] = when {
                    replaced > 0 -> oldAt + k * replaced / typed
                    oldAt > 0 -> oldAt - 1
                    old.isNotEmpty() -> 0
                    else -> -1
                }
                if (n < new.length) {
                    origins[n] = o
                    kept[n] = true
                }
                oldAt = o + 1
                newAt = n + 1
            }
            return TextEdit(old, new, origins, kept)
        }

        /** The longest run of characters [a]'s [aFrom] to [aTo] and [b]'s [bFrom] to [bTo] have in common, in order, as index pairs */
        private fun common(a: String, aFrom: Int, aTo: Int, b: String, bFrom: Int, bTo: Int): List<Pair<Int, Int>> {
            val m = aTo - aFrom
            val n = bTo - bFrom
            if (m == 0 || n == 0 || m.toLong() * n > MAX_CELLS) return emptyList()
            // lengths[i][j]: how many of a's characters from i and b's from j have in common
            val lengths = Array(m + 1) { IntArray(n + 1) }
            for (i in m - 1 downTo 0) for (j in n - 1 downTo 0) {
                lengths[i][j] = if (a[aFrom + i] == b[bFrom + j]) lengths[i + 1][j + 1] + 1 else maxOf(lengths[i + 1][j], lengths[i][j + 1])
            }
            val pairs = mutableListOf<Pair<Int, Int>>()
            var i = 0
            var j = 0
            while (i < m && j < n) {
                when {
                    a[aFrom + i] == b[bFrom + j] -> pairs += (aFrom + i++) to (bFrom + j++)
                    lengths[i + 1][j] >= lengths[i][j + 1] -> i++
                    else -> j++
                }
            }
            return pairs
        }
    }
}
