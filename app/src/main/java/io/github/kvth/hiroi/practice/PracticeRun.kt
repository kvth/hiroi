package io.github.kvth.hiroi.practice

import kotlin.random.Random

/**
 * A character to practise: a kanji or a kana, for a kanji words with it to make its cue of
 * ([words], yours first), for a kana what tells it from another of the same romaji ([note]: だ行's
 * ぢ is ji as じ is)
 */
data class PracticeItem(val character: String, val words: List<String> = emptyList(), val note: String? = null)

/** How a character was written: right, with a slip or two, or missed */
enum class Outcome { RIGHT, SLIPS, MISSED }

/**
 * Writing one character once: its mistakes by kind ("order", "direction", "shape", "room", "missing",
 * "extra", as the core names them), the hints taken and whether it was shown whole
 */
class Attempt {
    val mistakes = LinkedHashMap<String, Int>()
    /** The strokes a hint showed, by number from 0: one shown again doesn't count again */
    private val hinted = mutableSetOf<Int>()
    val hints: Int get() = hinted.size
    var shown = false

    fun mistake(kind: String) {
        mistakes[kind] = (mistakes[kind] ?: 0) + 1
    }

    fun hint(stroke: Int) {
        hinted += stroke
    }

    /** Right without help; a slip or two (each stroke hinted counts as one); else missed, as it is shown whole or with a stroke left out */
    fun outcome(): Outcome {
        val slips = mistakes.values.sum() + hints
        return when {
            shown || (mistakes["missing"] ?: 0) > 0 -> Outcome.MISSED
            slips == 0 -> Outcome.RIGHT
            slips <= SLIPS -> Outcome.SLIPS
            else -> Outcome.MISSED
        }
    }

    companion object {
        /** The most slips that aren't a miss */
        const val SLIPS = 2
    }
}

/**
 * A run through a set of [items], one after another: each one's outcome is its first attempt's
 * (writing it again only practises it more), unless you say you wrote it right. You can go back
 * and forth in it; one passed over has no outcome. Nothing is kept after the run: its missed ones
 * can start the next.
 */
class PracticeRun(val items: List<PracticeItem>) {
    var index = 0
        private set

    val current: PracticeItem? get() = items.getOrNull(index)
    val isOver: Boolean get() = index >= items.size

    private val outcomes = arrayOfNulls<Outcome>(items.size)
    private val attempts = arrayOfNulls<Attempt>(items.size)

    /** The current one written as [attempt]: its outcome, which counts only the first time */
    fun finish(attempt: Attempt): Outcome {
        val outcome = attempt.outcome()
        if (outcomes[index] == null) {
            outcomes[index] = outcome
            attempts[index] = attempt
        }
        return outcomes[index]!!
    }

    /** The current one was written right after all: the core took a right stroke for a wrong one */
    fun wroteItRight() {
        outcomes[index] = Outcome.RIGHT
        attempts[index] = null
    }

    fun outcome(i: Int): Outcome? = outcomes.getOrNull(i)

    /** On to the next one; false once they're all done */
    fun next(): Boolean {
        if (index < items.size) index++
        return !isOver
    }

    /** Back to the one before, which keeps its outcome; false at the first */
    fun previous(): Boolean {
        if (index == 0) return false
        index--
        return true
    }

    fun count(outcome: Outcome): Int = outcomes.count { it == outcome }

    /** Those not written right, to practise again */
    val missed: List<PracticeItem> get() = items.filterIndexed { i, _ -> outcomes[i].let { it != null && it != Outcome.RIGHT } }

    /** The mistakes made, by kind, the commonest first (those of a character said to be right after all left out) */
    val mistakes: List<Pair<String, Int>>
        get() {
            val all = LinkedHashMap<String, Int>()
            for (a in attempts) a?.mistakes?.forEach { (kind, n) -> all[kind] = (all[kind] ?: 0) + n }
            return all.entries.sortedByDescending { it.value }.map { it.key to it.value }
        }

    companion object {
        /** A run of [count] of [set] (0: all of it), shuffled if [shuffle], else as it comes */
        fun of(set: List<PracticeItem>, count: Int, shuffle: Boolean, random: Random = Random.Default): PracticeRun {
            val items = if (shuffle) set.shuffled(random) else set
            return PracticeRun(if (count > 0) items.take(count) else items)
        }
    }
}
