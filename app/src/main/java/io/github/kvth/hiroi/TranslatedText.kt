package io.github.kvth.hiroi

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Typeface
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import io.github.kvth.hiroi.ocr.Picture
import io.github.kvth.hiroi.ocr.textColors

/**
 * A box's translation laid out over its text, as Google Lens draws one: on the text's background,
 * in its colour, as big as its characters at most, filling the room the text took, smaller (to
 * half their size) where it doesn't fit, in a condensed font. The room is where the characters
 * are (an app's view can be much wider than its text), else the box. A translation that doesn't
 * fit there even small gets more room: a column of vertical text wider, the rest taller, where
 * that's not over other text if it can be. In screen coordinates; [over]: the boxes it's over.
 */
class TranslatedText private constructor(val area: RectF, val over: List<TextBlock>, private val layout: StaticLayout, private val background: Int, private val radius: Float) {

    /** The background over the text, and the translation on it, in the middle, then [dim] over both as over the rest of the screen (if it's dimmed) */
    fun draw(canvas: Canvas, fill: Paint, dim: Int) {
        fill.color = background
        canvas.drawRoundRect(area, radius, radius, fill)
        canvas.save()
        canvas.translate(area.left + (area.width() - layout.width) / 2, area.top + (area.height() - layout.height) / 2)
        layout.draw(canvas)
        canvas.restore()
        if (dim == 0) return
        fill.color = dim
        canvas.drawRoundRect(area, radius, radius, fill)
    }

    companion object {
        /**
         * The translation's size, of its characters': at most [MAX_SIZE] (Latin letters look
         * bigger than kana as big), at least [MIN_SIZE], which zooming in makes readable; never
         * below [SMALLEST_SP], where it's dots
         */
        private const val MAX_SIZE = 0.85f
        private const val MIN_SIZE = 0.5f
        private const val SMALLEST_SP = 4f

        /** Its lines closer together than the font's, for more of them in the room */
        private const val LINE_SPACING = 0.9f

        /** Narrower letters, for more of them on a line */
        private val FONT = Typeface.create("sans-serif-condensed", Typeface.NORMAL)

        /** A box without character positions: its text at most this big, as its lines are unknown */
        private const val MAX_SP_WITHOUT_CHARACTERS = 18f

        /**
         * How many times the room grows, by [GROWTH] each time, before the text is laid out at its
         * smallest. It grows over other text only where there's less than half of that beside it
         * (and for a taller room, less than that to the sides too).
         */
        private const val GROW_TIMES = 8
        private const val GROWTH = 0.25f

        /** A box's text is where its characters are if this much of them is in it */
        private const val MOSTLY = 0.8f

        /** A column's translation is laid out wider where that makes it at least this much bigger */
        private const val MUCH_BIGGER = 1.2f

        private const val DEFAULT_BACKGROUND = 0xFFFFFFFF.toInt()
        private const val DEFAULT_INK = 0xFF1A1A1A.toInt()

        /**
         * [translation] over [parts] (a box, or those of boxes joined by hand that are one shape),
         * coloured as OCR saw their text, else as [screen] (the frozen screen, pixels readable)
         * shows it there, else dark on white. [room]: the screen, which it stays in; [others]: the
         * other text on it ([textArea]), which it grows away from.
         */
        fun of(parts: List<TextBlock>, translation: String, screen: Bitmap?, room: RectF, others: List<RectF>, dp: Float, sp: Float): TranslatedText {
            val pad = 2 * dp
            val area = parts.map(::textArea).reduce { a, b -> RectF(a).apply { union(b) } }
            val look = parts.firstNotNullOfOrNull { it.look } ?: screen?.let { colors(it, area) }
            val background = look?.background?.or(0xFF000000.toInt()) ?: DEFAULT_BACKGROUND
            val ink = look?.let { RecognizedText.readable(it.ink, it.background) } ?: DEFAULT_INK
            val vertical = parts.first().isVertical()
            val characters = parts.flatMap { part -> part.text.indices.mapNotNull { part.characters?.getOrNull(part.textOffset + it) } }
            val biggest = if (characters.isEmpty()) minOf(area.height() * MAX_SIZE, MAX_SP_WITHOUT_CHARACTERS * sp)
            else median(characters.map { if (vertical) it.width() else it.height() }) * MAX_SIZE
            val min = (biggest * MIN_SIZE / MAX_SIZE).coerceAtLeast(SMALLEST_SP * sp)
            val max = maxOf(biggest, min)
            val paint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
                color = ink
                typeface = FONT
            }
            val alignment = if (vertical) Layout.Alignment.ALIGN_CENTER else Layout.Alignment.ALIGN_NORMAL
            fun layout(size: Float, box: RectF): StaticLayout {
                paint.textSize = size
                val width = maxOf(1, (box.width() - 2 * pad).toInt())
                return StaticLayout.Builder.obtain(translation, 0, translation.length, paint, width).setAlignment(alignment).setIncludePad(false).setLineSpacing(0f, LINE_SPACING).build()
            }
            // Its lines in the room, none breaking a word
            val words = translation.split(' ').filter { it.isNotEmpty() }
            fun longestWord(size: Float): Float {
                paint.textSize = size
                return words.maxOfOrNull { paint.measureText(it) } ?: 0f
            }
            fun fits(size: Float, box: RectF) = longestWord(size) <= box.width() - 2 * pad && layout(size, box).height <= box.height() - 2 * pad
            // The biggest that fits
            fun biggest(box: RectF): Float {
                if (max > min && fits(max, box)) return max
                var lo = min
                var hi = max
                repeat(8) {
                    val mid = (lo + hi) / 2
                    if (fits(mid, box)) lo = mid else hi = mid
                }
                return lo
            }
            val box = RectF(area).apply { inset(-pad, -pad) }
            repeat(GROW_TIMES + 1) { grown ->
                if (fits(min, box)) {
                    var size = biggest(box)
                    // Columns are narrow for a line of text across: a little wider (into the speech bubble, not over other text) where that makes it much bigger
                    if (vertical && size < max) {
                        val wider = RectF(box)
                        repeat(2) { expand(wider, true, wider.width() * GROWTH, room, others) }
                        val bigger = biggest(wider)
                        if (bigger >= size * MUCH_BIGGER) {
                            box.set(wider)
                            size = bigger
                        }
                    }
                    return TranslatedText(keepIn(box, room), parts, layout(size, box), background, pad)
                }
                // Wider where a word doesn't fit across, or a column; else taller
                val wordTooLong = longestWord(min) > box.width() - 2 * pad
                val wider = wordTooLong || (vertical && box.width() < box.height())
                if (grown < GROW_TIMES) grow(box, wider, room, others, onlyWider = wordTooLong)
            }
            // At its smallest: as wide as its longest word, if the text was narrower, and as tall as it takes
            box.set(area)
            box.inset(-pad, -pad)
            val more = longestWord(min) + 2 * pad - box.width()
            if (more > 0) expandAnyway(box, true, more, room, others)
            val laidOut = layout(min, box)
            val taller = laidOut.height + 2 * pad - box.height()
            if (taller > 0) expandAnyway(box, false, taller, room, others)
            return TranslatedText(keepIn(box, room), parts, laidOut, background, pad)
        }

        /**
         * Where [block]'s text is: its characters, else its box. Also its box where the characters
         * are mostly outside it: text only for screen readers, which a web page hides off screen
         * or under an icon.
         */
        fun textArea(block: TextBlock): RectF {
            val lines = block.lineRects(0, block.text.length)
            if (lines.isEmpty()) return RectF(block.bounds)
            val characters = lines.reduce { a, b -> RectF(a).apply { union(b) } }
            val inside = RectF(characters)
            if (!inside.intersect(RectF(block.bounds))) return RectF(block.bounds)
            return if (inside.width() * inside.height() >= characters.width() * characters.height() * MOSTLY) characters else RectF(block.bounds)
        }

        /** [box] moved into [room] where it sticks out, as far as it fits */
        private fun keepIn(box: RectF, room: RectF): RectF {
            // How far to move from [start] to [end] so it's between [from] and [to], its start first
            fun shift(start: Float, end: Float, from: Float, to: Float) = when {
                start < from -> from - start
                end > to -> maxOf(to - end, from - start)
                else -> 0f
            }
            box.offset(shift(box.left, box.right, room.left, room.right), shift(box.top, box.bottom, room.top, room.bottom))
            return box
        }

        /**
         * [box] a [GROWTH] bigger, [wider] or taller, within [room], where there's room beside it
         * without [others]' text. Where there's less than half of that: a taller box wider instead,
         * unless it must be wider ([onlyWider], a word too long for it), else over the text.
         */
        private fun grow(box: RectF, wider: Boolean, room: RectF, others: List<RectF>, onlyWider: Boolean) {
            val wanted = (if (wider) box.width() else box.height()) * GROWTH
            val grown = expand(box, wider, wanted, room, others)
            if (grown >= wanted / 2) return
            if (!onlyWider && !wider) {
                val across = box.width() * GROWTH * (1 - grown / wanted)
                if (expand(box, true, across, room, others) >= across / 2) return
            }
            expand(box, wider, wanted - grown, room, emptyList())
        }

        /** [box] [more] bigger [across] or down, within [room]: beside [others]' text as far as there's room, the rest over it */
        private fun expandAnyway(box: RectF, across: Boolean, more: Float, room: RectF, others: List<RectF>) {
            val grown = expand(box, across, more, room, others)
            if (grown < more) expand(box, across, more - grown, room, emptyList())
        }

        /**
         * [box] up to [more] bigger [across] or down: as much on either side, as far as [room] and
         * the text of [others] beside it let it, the rest on the side with room left. Text beside
         * it is where its middle is past the box's edge, also if the two overlap a little (OCR's
         * boxes of lines close together); text whose middle is in the box (a container, a box
         * read twice) doesn't count. How much bigger it got.
         */
        private fun expand(box: RectF, across: Boolean, more: Float, room: RectF, others: List<RectF>): Float {
            // Room before (left, above) and after (right, below)
            var before = if (across) box.left - room.left else box.top - room.top
            var after = if (across) room.right - box.right else room.bottom - box.bottom
            for (other in others) {
                if (across) {
                    if (other.bottom <= box.top || other.top >= box.bottom) continue
                    if (other.centerX() <= box.left) before = minOf(before, box.left - other.right)
                    else if (other.centerX() >= box.right) after = minOf(after, other.left - box.right)
                } else {
                    if (other.right <= box.left || other.left >= box.right) continue
                    if (other.centerY() <= box.top) before = minOf(before, box.top - other.bottom)
                    else if (other.centerY() >= box.bottom) after = minOf(after, other.top - box.bottom)
                }
            }
            before = maxOf(0f, before)
            after = maxOf(0f, after)
            var first = minOf(more / 2, before)
            val second = minOf(more - first, after)
            first = minOf(more - second, before)
            if (across) {
                box.left -= first
                box.right += second
            } else {
                box.top -= first
                box.bottom += second
            }
            return first + second
        }

        /** How the text in [area] of [screen] looks, as OCR would see it there */
        private fun colors(screen: Bitmap, area: RectF): TextLook? {
            val crop = Rect()
            RectF(area).roundOut(crop)
            if (!crop.intersect(0, 0, screen.width, screen.height) || crop.width() < 2 || crop.height() < 2) return null
            val pixels = IntArray(crop.width() * crop.height())
            screen.getPixels(pixels, 0, crop.width(), crop.left, crop.top, crop.width(), crop.height())
            return textColors(Picture(crop.width(), crop.height(), pixels))
        }

        private fun median(values: List<Float>) = values.sorted()[values.size / 2]
    }
}
