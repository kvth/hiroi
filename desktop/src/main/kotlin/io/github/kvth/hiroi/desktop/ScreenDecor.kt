package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.BoxF
import io.github.kvth.hiroi.ScreenBlock
import io.github.kvth.hiroi.ScreenWords
import io.github.kvth.hiroi.anki.Furigana
import io.github.kvth.hiroi.marks.MarkSettings
import io.github.kvth.hiroi.marks.RuleNote
import io.github.kvth.hiroi.marks.WordMatcher
import kotlin.math.abs

/**
 * What's drawn over a block's text besides its box, as the app's overlay draws it: the
 * furigana over its words' kanji, a bracket under each word, and the marks of the words you have
 * in Anki. Places are in the picture's pixels, a rectangle per line a piece of text is on.
 */
class ScreenDecor(
    val readings: List<Reading> = emptyList(),
    val words: List<List<BoxF>> = emptyList(),
    val marks: List<Mark> = emptyList(),
    val vertical: Boolean = false,
) {
    class Reading(val lines: List<BoxF>, val text: String)

    /** A mark over [start] to [end] of the block's text */
    class Mark(val lines: List<BoxF>, val color: Int, val rule: String, val start: Int = 0, val end: Int = 0)

    companion object {
        /**
         * [block]'s decor from its words ([segments], as the dictionaries split it): readings if
         * [furigana] (with [FURIGANA_UNKNOWN][MarkSettings.FURIGANA_UNKNOWN], not over the words in
         * Anki), brackets if [brackets], marks by [matcher] in [colors] if [marks].
         */
        fun of(
            block: ScreenBlock,
            segments: List<List<Furigana.Segment>>,
            settings: MarkSettings,
            matcher: WordMatcher<RuleNote>?,
            colors: Map<String, Int>,
            furigana: Boolean,
            brackets: Boolean,
            marks: Boolean,
        ): ScreenDecor {
            val found = matcher?.find(block.text).orEmpty()
            val known = if (settings.furigana == MarkSettings.FURIGANA_UNKNOWN) found.filter { it.entry.ruleId != MarkSettings.LOOKED_UP }.map { it.start until it.end } else emptyList()
            val screen = ScreenWords.of(segments, known)
            val vertical = isVertical(block)
            return ScreenDecor(
                if (!furigana) emptyList() else screen.rubies.mapNotNull { r -> lines(block, r.start, r.end, vertical).takeIf { it.isNotEmpty() }?.let { Reading(it, r.reading) } },
                if (!brackets) emptyList() else screen.words.mapNotNull { w -> lines(block, w.first, w.last + 1, vertical).takeIf { it.isNotEmpty() } },
                if (!marks) emptyList() else found.mapNotNull { m ->
                    val color = colors[m.entry.ruleId] ?: return@mapNotNull null
                    lines(block, m.start, m.end, vertical).takeIf { it.isNotEmpty() }?.let { Mark(it, color, m.entry.ruleId, m.start, m.end) }
                },
                vertical,
            )
        }

        /** Whether [block]'s characters run down a column, as most of each one's next is below it rather than beside it */
        fun isVertical(block: ScreenBlock): Boolean {
            val boxes = block.characters.orEmpty().filterNotNull()
            if (boxes.size < 2) return block.bounds.height > block.bounds.width * 1.5
            var down = 0
            for ((a, b) in boxes.zipWithNext()) if (abs(b.centerY - a.centerY) > abs(b.centerX - a.centerX)) down++
            return down * 2 > boxes.size - 1
        }

        /** The characters [start] to [end] of [block]'s text, a rectangle for each line (row or column) they're on */
        fun lines(block: ScreenBlock, start: Int, end: Int, vertical: Boolean): List<BoxF> {
            val boxes = (start until end).mapNotNull { block.characters?.getOrNull(block.textOffset + it) }
            val out = mutableListOf<BoxF>()
            var line: BoxF? = null
            for (b in boxes) {
                val current = line
                line = if (current != null && sameLine(current, b, vertical)) {
                    BoxF(minOf(current.left, b.left), minOf(current.top, b.top), maxOf(current.right, b.right), maxOf(current.bottom, b.bottom))
                } else {
                    current?.let(out::add)
                    b
                }
            }
            line?.let(out::add)
            return out
        }

        private fun sameLine(line: BoxF, b: BoxF, vertical: Boolean): Boolean =
            if (vertical) abs(b.centerX - line.centerX) < line.width / 2 else abs(b.centerY - line.centerY) < line.height / 2
    }
}
