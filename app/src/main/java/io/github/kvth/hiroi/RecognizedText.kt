package io.github.kvth.hiroi

import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import kotlin.math.abs

/**
 * OCR's text laid out to cover the text it was read from, as alike as it can: in its colours, on
 * its background, each line as big as its ink and as long ([TextLook]). A row is drawn as one
 * string, stretched or squeezed to the row's length; a column a character under the other, in
 * the forms vertical text has (ー, 「」 and … stand on end), each where its glyph is. All in
 * screen coordinates.
 */
class RecognizedText private constructor(val ink: Int, val background: Int, val lines: List<Line>) {
    /** [text] drawn from ([x], [y]), its baseline's start */
    class Run(val text: String, val x: Float, val y: Float)

    /** A row or column of the block: its [runs] at [size], [scaleX] as wide, in [vertical] forms */
    class Line(val size: Float, val scaleX: Float, val vertical: Boolean, val runs: List<Run>)

    /** Sets [paint] up to draw [line]: its size, width and forms, in the text's colour */
    fun apply(paint: Paint, line: Line) {
        paint.color = ink
        paint.textSize = line.size
        paint.textScaleX = line.scaleX
        paint.fontFeatureSettings = if (line.vertical) VERTICAL_FORMS else null
    }

    companion object {
        /** Glyphs are measured at this size, and scaled from there */
        private const val MEASURE = 100f

        /** A line's text no smaller or bigger than this much of the line is across (its box's height, a column's width) */
        private const val MIN_SIZE = 0.4f
        private const val MAX_SIZE = 1.5f

        /** A row stretched or squeezed at most this much */
        private const val MIN_SCALE_X = 0.6f
        private const val MAX_SCALE_X = 1.6f

        /** Text this much lighter or darker than its background at least, else it's drawn black or white */
        private const val MIN_CONTRAST = 90

        private const val VERTICAL_FORMS = "'vert' 1"

        /** [block]'s text laid out with [paint] (whose settings it changes); null if OCR didn't say how it looks */
        fun of(block: TextBlock, paint: Paint): RecognizedText? {
            val look = block.look ?: return null
            val characters = block.characters ?: return null
            val vertical = block.isVertical()
            paint.textAlign = Paint.Align.LEFT
            paint.textScaleX = 1f
            paint.fontFeatureSettings = if (vertical) VERTICAL_FORMS else null
            val lines = lines(block, characters, vertical).mapNotNull { range ->
                val cells = range.mapNotNull { characters.getOrNull(block.textOffset + it) }
                val glyphs = range.map { i -> i to look.glyphs.getOrNull(block.textOffset + i) }
                    .filter { (i, glyph) -> glyph != null && !block.text[i].isWhitespace() }
                    .map { (i, glyph) -> i to RectF(glyph!!.left, glyph.top, glyph.right, glyph.bottom) }
                if (glyphs.isEmpty()) null
                else if (vertical) column(block.text, glyphs, cells.maxOf { it.width() }, paint)
                else row(block.text, glyphs, cells.maxOf { it.height() }, paint)
            }
            if (lines.isEmpty()) return null
            return RecognizedText(readable(look.ink, look.background), look.background or 0xFF000000.toInt(), lines)
        }

        /** The block's lines (rows, or columns), as ranges of its text: a character whose box is beside the line's starts the next */
        private fun lines(block: TextBlock, characters: List<RectF?>, vertical: Boolean): List<IntRange> {
            val lines = mutableListOf<IntRange>()
            var start = -1
            var from = 0f
            var to = 0f
            for (i in block.text.indices) {
                val cell = characters.getOrNull(block.textOffset + i) ?: continue
                val middle = if (vertical) cell.centerX() else cell.centerY()
                if (start >= 0 && middle in from..to) {
                    from = minOf(from, if (vertical) cell.left else cell.top)
                    to = maxOf(to, if (vertical) cell.right else cell.bottom)
                    continue
                }
                if (start >= 0) lines += start until i
                start = i
                from = if (vertical) cell.left else cell.top
                to = if (vertical) cell.right else cell.bottom
            }
            if (start >= 0) lines += start until block.text.length
            return lines
        }

        /**
         * A row as one string: as tall as its glyphs are (from the usual top of their ink to the
         * usual bottom, so ー or a neighbouring line's stroke doesn't count), as long as its ink,
         * and where it is. [thickness]: the row's box's height, which bounds its size.
         */
        private fun row(text: String, glyphs: List<Pair<Int, RectF>>, thickness: Float, paint: Paint): Line? {
            val bounds = Rect()
            val measured = glyphs.map { (i, _) ->
                paint.textSize = MEASURE
                paint.getTextBounds(text, i, i + 1, bounds)
                Rect(bounds)
            }
            val top = median(glyphs.map { it.second.top })
            val bottom = median(glyphs.map { it.second.bottom })
            val measuredTop = median(measured.map { it.top.toFloat() })
            val measuredBottom = median(measured.map { it.bottom.toFloat() })
            if (bottom <= top || measuredBottom <= measuredTop) return null
            val size = (MEASURE * (bottom - top) / (measuredBottom - measuredTop)).coerceIn(thickness * MIN_SIZE, thickness * MAX_SIZE)
            // From the first character's ink to the last's, spaces between included
            val first = glyphs.first().first
            val last = glyphs.last().first
            val left = glyphs.first().second.left
            val right = glyphs.last().second.right
            paint.textSize = size
            paint.getTextBounds(text, first, last + 1, bounds)
            val scaleX = if (bounds.width() > 0) ((right - left) / bounds.width()).coerceIn(MIN_SCALE_X, MAX_SCALE_X) else 1f
            paint.textScaleX = scaleX
            paint.getTextBounds(text, first, last + 1, bounds)
            paint.textScaleX = 1f
            // The usual top of the ink where the glyphs' is
            val baseline = top - measuredTop * size / MEASURE
            val x = (left + right) / 2 - bounds.exactCenterX()
            return Line(size, scaleX, false, listOf(Run(text.substring(first, last + 1), x, baseline)))
        }

        /**
         * A column, a character under the other: as wide as its glyphs usually are, each glyph
         * where the one it was read from is (characters read from one glyph share its place).
         * [thickness]: the column's width, which bounds its size.
         */
        private fun column(text: String, glyphs: List<Pair<Int, RectF>>, thickness: Float, paint: Paint): Line? {
            val bounds = Rect()
            paint.textSize = MEASURE
            val measured = glyphs.map { (i, _) ->
                paint.getTextBounds(text, i, i + 1, bounds)
                Rect(bounds)
            }
            val left = median(glyphs.map { it.second.left })
            val right = median(glyphs.map { it.second.right })
            val measuredLeft = median(measured.map { it.left.toFloat() })
            val measuredRight = median(measured.map { it.right.toFloat() })
            if (right <= left || measuredRight <= measuredLeft) return null
            val size = (MEASURE * (right - left) / (measuredRight - measuredLeft)).coerceIn(thickness * MIN_SIZE, thickness * MAX_SIZE)
            val x = left - measuredLeft * size / MEASURE
            val scale = size / MEASURE
            val runs = mutableListOf<Run>()
            var k = 0
            while (k < glyphs.size) {
                // The characters read from this glyph, one under the other in it
                val glyph = glyphs[k].second
                var n = 1
                while (k + n < glyphs.size && glyphs[k + n].second == glyph) n++
                for (j in 0 until n) {
                    val (i, _) = glyphs[k + j]
                    val ink = measured[k + j]
                    val middle = glyph.top + glyph.height() * (j + 0.5f) / n
                    runs += Run(text.substring(i, i + 1), x, middle - (ink.top + ink.bottom) / 2f * scale)
                }
                k += n
            }
            return Line(size, 1f, true, runs)
        }

        private fun median(values: List<Float>) = values.sorted()[values.size / 2]

        /** [ink], or black or white (whichever stands out more) if it's too like [background] to read */
        private fun readable(ink: Int, background: Int): Int {
            fun lightness(c: Int) = (Color.red(c) * 299 + Color.green(c) * 587 + Color.blue(c) * 114) / 1000
            if (abs(lightness(ink) - lightness(background)) >= MIN_CONTRAST) return ink or 0xFF000000.toInt()
            return if (lightness(background) > 128) Color.BLACK else Color.WHITE
        }
    }
}
