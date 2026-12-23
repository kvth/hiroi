package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.BoxF
import io.github.kvth.hiroi.ScreenBlock
import javafx.scene.text.Font
import javafx.scene.text.Text
import kotlin.math.abs

/**
 * A box's translation laid out over its text, as the app's TranslatedText and Google Lens draw
 * one: on the text's background, in its colour, as big as its characters at most, filling the
 * room the text took, smaller (to half their size) where it doesn't fit. A translation that
 * doesn't fit even small gets more room: a column of vertical text wider, the rest taller, within
 * the picture. In the picture's pixels: [lines] of [size] pixels from [area]'s top, centred in a
 * column's area, else from its left.
 */
class TranslatedText(
    val area: BoxF,
    val lines: List<String>,
    val size: Double,
    val lineHeight: Double,
    val centred: Boolean,
    val ink: Int,
    val background: Int,
) {
    companion object {
        /** Its size, of its characters': at most this (Latin letters look bigger than kana as big), at least half that */
        private const val MAX_SIZE = 0.85
        private const val MIN_SIZE = 0.5
        private const val SMALLEST = 7.0

        /** Its lines closer together than the font's, for more of them in the room */
        private const val LINE_SPACING = 1.08

        /** A box without character places: its text at most this big */
        private const val MAX_WITHOUT_CHARACTERS = 22.0

        private const val GROW_TIMES = 8
        private const val GROWTH = 0.25

        private const val DEFAULT_BACKGROUND = 0xFFFFFFFF.toInt()
        private const val DEFAULT_INK = 0xFF1A1A1A.toInt()
        private const val MIN_CONTRAST = 90

        /** [translation] over [parts] (a box, or boxes joined that touch), within [room] (the picture) */
        fun of(parts: List<ScreenBlock>, translation: String, room: BoxF, measure: (String, Double) -> Double = ::width): TranslatedText {
            val area = parts.map(::textArea).reduce { a, b -> BoxF(minOf(a.left, b.left), minOf(a.top, b.top), maxOf(a.right, b.right), maxOf(a.bottom, b.bottom)) }
            val look = parts.firstNotNullOfOrNull { it.look }
            val background = look?.background?.or(0xFF000000.toInt()) ?: DEFAULT_BACKGROUND
            val ink = look?.let { readable(it.ink, it.background) } ?: DEFAULT_INK
            val vertical = ScreenDecor.isVertical(parts.first())
            val characters = parts.flatMap { part -> part.text.indices.mapNotNull { part.characters?.getOrNull(part.textOffset + it) } }
            val biggest = if (characters.isEmpty()) minOf(area.height * MAX_SIZE, MAX_WITHOUT_CHARACTERS)
            else median(characters.map { (if (vertical) it.width else it.height).toDouble() }) * MAX_SIZE
            val min = (biggest * MIN_SIZE / MAX_SIZE).coerceAtLeast(SMALLEST)
            val max = maxOf(biggest, min)
            val pad = maxOf(2.0, min * 0.15)
            // Chinese has no spaces: its lines break between characters
            val unspaced = translation.any { it.code in 0x2E80..0x9FFF || it.code in 0xFF00..0xFFEF }
            val space = if (unspaced) "" else " "
            val words = if (unspaced) translation.filterNot(Char::isWhitespace).map(Char::toString)
            else translation.trim().split(Regex("\\s+")).filter { it.isNotEmpty() }

            fun longestWord(size: Double) = words.maxOfOrNull { measure(it, size) } ?: 0.0
            fun wrap(size: Double, width: Double): List<String> {
                val out = mutableListOf<String>()
                var line = ""
                for (word in words) {
                    val next = if (line.isEmpty()) word else "$line$space$word"
                    if (line.isNotEmpty() && measure(next, size) > width) {
                        out += line
                        line = word
                    } else line = next
                }
                if (line.isNotEmpty()) out += line
                return out
            }
            fun fits(size: Double, box: Box) =
                longestWord(size) <= box.width - 2 * pad && wrap(size, box.width - 2 * pad).size * size * LINE_SPACING <= box.height - 2 * pad
            fun biggest(box: Box): Double {
                if (fits(max, box)) return max
                var lo = min
                var hi = max
                repeat(8) {
                    val mid = (lo + hi) / 2
                    if (fits(mid, box)) lo = mid else hi = mid
                }
                return lo
            }
            fun done(box: Box, size: Double): TranslatedText {
                val kept = box.keptIn(room)
                return TranslatedText(kept.toBoxF(), wrap(size, kept.width - 2 * pad), size, size * LINE_SPACING, vertical, ink, background)
            }

            val box = Box(area.left - pad, area.top - pad, area.right + pad, area.bottom + pad)
            repeat(GROW_TIMES + 1) { grown ->
                if (fits(min, box)) {
                    var size = biggest(box)
                    // Columns are narrow for a line of text across: wider where that makes it much bigger
                    if (vertical && size < max) {
                        val wider = box.copy().apply { grow(true, width * GROWTH * 2, room) }
                        val bigger = biggest(wider)
                        if (bigger >= size * 1.2) return done(wider, bigger)
                    }
                    return done(box, size)
                }
                val wordTooLong = longestWord(min) > box.width - 2 * pad
                val wider = wordTooLong || (vertical && box.width < box.height)
                if (grown < GROW_TIMES) box.grow(wider, (if (wider) box.width else box.height) * GROWTH, room)
            }
            // At its smallest: as wide as its longest word, and as tall as it takes
            val more = longestWord(min) + 2 * pad - box.width
            if (more > 0) box.grow(true, more, room)
            val taller = wrap(min, box.width - 2 * pad).size * min * LINE_SPACING + 2 * pad - box.height
            if (taller > 0) box.grow(false, taller, room)
            return done(box, min)
        }

        /** Where [block]'s text is: around its characters, else its box */
        fun textArea(block: ScreenBlock): BoxF {
            val characters = block.text.indices.mapNotNull { block.characters?.getOrNull(block.textOffset + it) }
            if (characters.isEmpty()) return block.bounds.toBoxF()
            return BoxF(characters.minOf { it.left }, characters.minOf { it.top }, characters.maxOf { it.right }, characters.maxOf { it.bottom })
        }

        /** [ink], or black or white (whichever stands out more) if it's too like [background] to read */
        fun readable(ink: Int, background: Int): Int {
            fun lightness(c: Int) = (((c shr 16) and 0xff) * 299 + ((c shr 8) and 0xff) * 587 + (c and 0xff) * 114) / 1000
            if (abs(lightness(ink) - lightness(background)) >= MIN_CONTRAST) return ink or 0xFF000000.toInt()
            return if (lightness(background) > 128) 0xFF000000.toInt() else 0xFFFFFFFF.toInt()
        }

        /** How wide [text] is in the translations' font at [size] */
        fun width(text: String, size: Double): Double = Text(text).apply { font = font(size) }.layoutBounds.width

        fun font(size: Double): Font = Font.font(Font.getDefault().family, size)

        private fun median(values: List<Double>) = values.sorted()[values.size / 2]
    }

    /** A box being grown, in the picture's pixels */
    private class Box(var left: Double, var top: Double, var right: Double, var bottom: Double) {
        val width get() = right - left
        val height get() = bottom - top

        fun copy() = Box(left, top, right, bottom)

        /** [by] wider or taller, as much on either side, then moved back into [room] as far as it fits */
        fun grow(wider: Boolean, by: Double, room: BoxF) {
            if (wider) {
                left -= by / 2
                right += by / 2
            } else {
                top -= by / 2
                bottom += by / 2
            }
            val kept = keptIn(room)
            left = kept.left; top = kept.top; right = kept.right; bottom = kept.bottom
        }

        fun keptIn(room: BoxF): Box {
            fun shift(start: Double, end: Double, from: Double, to: Double) = when {
                start < from -> from - start
                end > to -> maxOf(to - end, from - start)
                else -> 0.0
            }
            val dx = shift(left, right, room.left.toDouble(), room.right.toDouble())
            val dy = shift(top, bottom, room.top.toDouble(), room.bottom.toDouble())
            return Box(left + dx, top + dy, right + dx, bottom + dy)
        }

        fun toBoxF() = BoxF(left.toFloat(), top.toFloat(), right.toFloat(), bottom.toFloat())
    }
}
