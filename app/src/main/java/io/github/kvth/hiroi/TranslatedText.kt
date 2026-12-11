package io.github.kvth.hiroi

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import io.github.kvth.hiroi.ocr.Picture
import io.github.kvth.hiroi.ocr.textColors

/**
 * A box's translation laid out over its text, as Google Lens draws one: on the text's background,
 * in its colour, as big as its characters at most, filling the room the text took. The room is
 * where the characters are (an app's view can be much wider than its text), else the box. A
 * translation that doesn't fit there even small gets more room: a column of vertical text wider,
 * the rest taller. In screen coordinates.
 */
class TranslatedText private constructor(val area: RectF, private val layout: StaticLayout, private val background: Int, private val radius: Float) {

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
        /** The translation's size, of its characters' at most (Latin letters look bigger than kana as big), and at least [MIN_SP] */
        private const val MAX_SIZE = 0.85f
        private const val MIN_SP = 9f
        private const val SMALLEST_SP = 7f

        /** A box without character positions: its text at most this big, as its lines are unknown */
        private const val MAX_SP_WITHOUT_CHARACTERS = 18f

        /** How many times the room grows, by [GROWTH] each time, before the text is laid out at its smallest */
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
         * shows it there, else dark on white. [room]: the screen, which it stays in.
         */
        fun of(parts: List<TextBlock>, translation: String, screen: Bitmap?, room: RectF, dp: Float, sp: Float): TranslatedText {
            val pad = 2 * dp
            val area = parts.map(::area).reduce { a, b -> RectF(a).apply { union(b) } }
            val look = parts.firstNotNullOfOrNull { it.look } ?: screen?.let { colors(it, area) }
            val background = look?.background?.or(0xFF000000.toInt()) ?: DEFAULT_BACKGROUND
            val ink = look?.let { RecognizedText.readable(it.ink, it.background) } ?: DEFAULT_INK
            val vertical = parts.first().isVertical()
            val characters = parts.flatMap { part -> part.text.indices.mapNotNull { part.characters?.getOrNull(part.textOffset + it) } }
            val biggest = if (characters.isEmpty()) minOf(area.height() * MAX_SIZE, MAX_SP_WITHOUT_CHARACTERS * sp)
            else median(characters.map { if (vertical) it.width() else it.height() }) * MAX_SIZE
            // Readable, however small the text under it
            val min = minOf(MIN_SP * sp, biggest).coerceAtLeast(SMALLEST_SP * sp)
            val max = maxOf(biggest, min)
            val paint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply { color = ink }
            val alignment = if (vertical) Layout.Alignment.ALIGN_CENTER else Layout.Alignment.ALIGN_NORMAL
            fun layout(size: Float, box: RectF): StaticLayout {
                paint.textSize = size
                val width = maxOf(1, (box.width() - 2 * pad).toInt())
                return StaticLayout.Builder.obtain(translation, 0, translation.length, paint, width).setAlignment(alignment).setIncludePad(false).build()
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
                    // Columns are narrow for a line of text across: a little wider (into the speech bubble) where that makes it much bigger
                    if (vertical && size < max) {
                        val wider = RectF(box)
                        grow(wider, true, room)
                        grow(wider, true, room)
                        val bigger = biggest(wider)
                        if (bigger >= size * MUCH_BIGGER) {
                            box.set(wider)
                            size = bigger
                        }
                    }
                    return TranslatedText(keepIn(box, room), layout(size, box), background, pad)
                }
                // Wider where a word doesn't fit across, or a column; else taller
                val wider = longestWord(min) > box.width() - 2 * pad || (vertical && box.width() < box.height())
                if (grown < GROW_TIMES) grow(box, wider, room)
            }
            // At its smallest: as wide as its longest word, if the text was narrower, and as tall as it takes
            box.set(area)
            box.inset(-pad, -pad)
            val more = (longestWord(min) + 2 * pad - box.width()) / 2
            if (more > 0) box.inset(-more, 0f)
            val laidOut = layout(min, box)
            box.bottom = maxOf(box.bottom, box.top + laidOut.height + 2 * pad)
            return TranslatedText(keepIn(box, room), laidOut, background, pad)
        }

        /**
         * Where [block]'s text is: its characters, else its box. Also its box where the characters
         * are mostly outside it: text only for screen readers, which a web page hides off screen
         * or under an icon.
         */
        private fun area(block: TextBlock): RectF {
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

        /** [box] a [GROWTH] bigger, [wider] or taller, either way about its middle, within [room] */
        private fun grow(box: RectF, wider: Boolean, room: RectF) {
            if (wider) {
                val more = box.width() * GROWTH / 2
                box.left = maxOf(room.left, box.left - more)
                box.right = minOf(room.right, box.right + more)
            } else {
                val more = box.height() * GROWTH / 2
                box.top = maxOf(room.top, box.top - more)
                box.bottom = minOf(room.bottom, box.bottom + more)
            }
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
