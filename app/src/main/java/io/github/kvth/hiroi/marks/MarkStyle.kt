package io.github.kvth.hiroi.marks

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.text.TextPaint
import android.widget.TextView
import kotlin.math.ceil

/** How marked words look, as AnkiMark's "Style" and "Background strength". */
data class MarkStyle(val underline: Boolean = false, val opacity: Int = 35) {

    /**
     * Marks [rect] (one line of a word, or column of [vertical] text) in [color]; underlined left
     * of a column, [thickness] dp. It stops a little short of the word's start and end (where
     * [first] and [last] say they're in [rect]), so two words marked alike beside each other
     * don't look like one.
     */
    fun draw(
        canvas: Canvas, rect: RectF, color: Int, paint: Paint, dp: Float,
        vertical: Boolean = false, thickness: Float = 2f, first: Boolean = true, last: Boolean = true,
    ) {
        // Less for small characters, whose mark it would take too much of
        val gap = minOf(GAP * dp, (if (vertical) rect.width() else rect.height()) * MAX_GAP)
        val start = if (first) gap else 0f
        val end = if (last) gap else 0f
        val left = if (vertical) rect.left else rect.left + start
        val top = if (vertical) rect.top + start else rect.top
        val right = if (vertical) rect.right else rect.right - end
        val bottom = if (vertical) rect.bottom - end else rect.bottom
        if (underline) {
            paint.color = color or 0xFF000000.toInt()
            if (vertical) canvas.drawRect(left, top, left + thickness * dp, bottom, paint)
            else canvas.drawRect(left, bottom - thickness * dp, right, bottom, paint)
        } else {
            paint.color = (color and 0xFFFFFF) or ((opacity.coerceIn(5, 100) * 255 / 100) shl 24)
            canvas.drawRoundRect(left, top, right, bottom, 3 * dp, 3 * dp, paint)
        }
    }

    companion object {
        /** How far a mark stops short of its word's start and end, dp, and at most, of the characters' size */
        private const val GAP = 1f
        private const val MAX_GAP = 0.06f

        fun of(settings: MarkSettings) = MarkStyle(settings.style == "underline", settings.opacity)
    }
}

/**
 * A TextView that marks character ranges like the overlay marks words on screen, and the
 * looked-up word like the overlay's highlight; with [furigana], readings over its words.
 */
class MarkedTextView(context: Context) : TextView(context) {
    /** [start] to [end] in the text, in [color], by the rule with the id [rule] */
    class Mark(val start: Int, val end: Int, val color: Int, val rule: String = "")

    /** [reading] over [start] to [end] in the text, as furigana */
    class Ruby(val start: Int, val end: Int, val reading: String)

    var marks: List<Mark> = emptyList()
        set(value) {
            field = value
            invalidate()
        }

    var markStyle = MarkStyle()

    /** The looked-up word, start to end; for views that don't show it as a selection. */
    var highlight: Pair<Int, Int>? = null
        set(value) {
            field = value
            invalidate()
        }

    /**
     * Leaves room above each line for [rubies]. It stays while the text changes, so the text
     * doesn't move down and back up as its readings are found again.
     */
    var furigana = false
        set(value) {
            if (field == value) return
            field = value
            makeRoom()
        }

    /**
     * Leaves room under each line for [words]' brackets, under a mark's underline and the
     * highlight's. It stays while the text changes, as [furigana]'s does.
     */
    var splitWords = false
        set(value) {
            if (field == value) return
            field = value
            makeRoom()
        }

    /** Words ([start] to [last] in the text), each bracketed on its own, in the room [splitWords] leaves */
    var words: List<IntRange> = emptyList()
        set(value) {
            field = value
            invalidate()
        }

    /** Where boxes' texts end in the text (all boxes' text, a box's after the other), each marked with a small corner after its last character */
    var boxEnds: List<Int> = emptyList()
        set(value) {
            field = value
            invalidate()
        }

    /** Readings to draw over the text, in the room [furigana] leaves */
    var rubies: List<Ruby> = emptyList()
        set(value) {
            field = value
            invalidate()
        }

    /** The room above each line for furigana, in px: extra line spacing, and padding above the first line */
    private var room = 0

    /** The room under each line for words' brackets, in px: extra line spacing, and padding under the last line */
    private var below = 0

    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val rubyPaint = TextPaint(Paint.ANTI_ALIAS_FLAG)
    private val highlightFill = Paint().apply { color = 0x66FFB300 }
    private val highlightLine = Paint().apply { color = 0xFFFF8F00.toInt() }
    private val wordLine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
        strokeWidth = 1.5f * resources.displayMetrics.density
    }
    private val wordPath = Path()
    private val boxEndLine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
        strokeWidth = 1.5f * resources.displayMetrics.density
    }
    private val rect = RectF()
    private val dp = resources.displayMetrics.density

    /** The index of the character under (x, y), not the nearest gap between characters; -1 if none. */
    fun characterAt(x: Float, y: Float): Int {
        val layout = layout ?: return -1
        if (text.isEmpty()) return -1
        val lineY = y - totalPaddingTop + scrollY
        var line = layout.getLineForVertical(lineY.toInt())
        // In the furigana over the next line: that line's
        if (room > 0 && line < layout.lineCount - 1 && lineY >= layout.getLineBottom(line) - room) line++
        val lineX = x - totalPaddingLeft + scrollX
        var offset = layout.getOffsetForHorizontal(line, lineX)
        if (offset > layout.getLineStart(line) && layout.getPrimaryHorizontal(offset) > lineX) offset--
        return offset.coerceAtMost(text.length - 1)
    }

    override fun onDraw(canvas: Canvas) {
        if (layout != null && (marks.isNotEmpty() || highlight != null || words.isNotEmpty() || boxEnds.isNotEmpty() || room > 0 && rubies.isNotEmpty())) {
            canvas.save()
            canvas.translate(totalPaddingLeft.toFloat(), totalPaddingTop.toFloat())
            for (mark in marks) {
                forEachLine(mark.start, mark.end) { from, to ->
                    markStyle.draw(canvas, rect, mark.color, paint, dp, first = from == mark.start, last = to >= minOf(mark.end, text.length))
                }
            }
            highlight?.let { (start, end) ->
                forEachLine(start, end) { _, _ ->
                    canvas.drawRect(rect, highlightFill)
                    canvas.drawRect(rect.left, rect.bottom - 2 * dp, rect.right, rect.bottom, highlightLine)
                }
            }
            if (below > 0) drawWords(canvas)
            drawBoxEnds(canvas)
            if (room > 0) drawRubies(canvas)
            canvas.restore()
        }
        super.onDraw(canvas)
    }

    /**
     * A box's end: a small corner (as 」) just after its last character, low on the line, faint in
     * the text's colour, so it's told apart from the text, where a line break alone doesn't say
     * whether the box goes on.
     */
    private fun drawBoxEnds(canvas: Canvas) {
        boxEndLine.color = (currentTextColor and 0xFFFFFF) or BOX_END_ALPHA
        for (end in boxEnds) {
            if (end <= 0 || end > text.length) continue
            // The last character that isn't a line break
            var last = end - 1
            while (last > 0 && text[last] == '\n') last--
            forEachLine(last, last + 1) { _, _ ->
                val size = rect.height() * 0.22f
                val x = rect.right + 2 * dp + size
                val bottom = rect.bottom - rect.height() * 0.2f
                wordPath.rewind()
                wordPath.moveTo(x, bottom - size * 1.6f)
                wordPath.lineTo(x, bottom)
                wordPath.lineTo(x - size, bottom)
                canvas.drawPath(wordPath, boxEndLine)
            }
        }
    }

    /**
     * Each reading centred over its characters, in the room above their line, squeezed to fit
     * them up to a point. A word broken over lines gets a share of its reading on each.
     */
    private fun drawRubies(canvas: Canvas) {
        rubyPaint.color = currentTextColor
        rubyPaint.typeface = typeface
        rubyPaint.textLocales = super.getPaint().textLocales // [paint] is the marks'
        val descent = rubyPaint.fontMetrics.descent
        for (ruby in rubies) {
            val length = ruby.end - ruby.start
            if (length <= 0 || ruby.reading.isEmpty()) continue
            var shown = 0
            forEachLine(ruby.start, ruby.end) { from, to ->
                val share = if (to >= ruby.end) ruby.reading.length else (ruby.reading.length * (to - ruby.start) / length).coerceIn(shown, ruby.reading.length)
                val part = ruby.reading.substring(shown, share)
                shown = share
                if (part.isNotEmpty()) {
                    rubyPaint.textScaleX = 1f
                    val width = rubyPaint.measureText(part)
                    if (width > rect.width()) rubyPaint.textScaleX = maxOf(MIN_RUBY_SCALE_X, rect.width() / width)
                    val x = rect.centerX() - rubyPaint.measureText(part) / 2
                    canvas.drawText(part, x, rect.top - descent, rubyPaint)
                }
            }
        }
        rubyPaint.textScaleX = 1f
    }

    /**
     * Each word's bracket, as the overlay's: a line under it with a tick up at its start and at
     * its end, in the text's colour; a word broken over lines is open where it goes on.
     */
    private fun drawWords(canvas: Canvas) {
        wordLine.color = (currentTextColor and 0xFFFFFF) or WORD_ALPHA
        val tick = below - 2.5f * dp
        for (word in words) {
            val end = word.last + 1
            forEachLine(word.first, end) { from, to ->
                val y = rect.bottom + below - 1.5f * dp
                val left = rect.left + 2 * dp
                val right = rect.right - 2 * dp
                wordPath.rewind()
                if (from == word.first) {
                    wordPath.moveTo(left, y - tick)
                    wordPath.lineTo(left, y)
                } else wordPath.moveTo(left, y)
                wordPath.lineTo(right, y)
                if (to >= end) wordPath.lineTo(right, y - tick)
                canvas.drawPath(wordPath, wordLine)
            }
        }
    }

    /** Sets the line spacing and padding for [furigana] and [splitWords] (or back), for the text size set now. */
    private fun makeRoom() {
        rubyPaint.textSize = textSize * RUBY_SIZE
        val wanted = if (!furigana) 0 else rubyPaint.fontMetrics.let { ceil(it.descent - it.ascent).toInt() }
        val wantedBelow = if (!splitWords) 0 else ceil(WORD_ROOM * dp).toInt()
        if (wanted == room && wantedBelow == below) return
        setLineSpacing(lineSpacingExtra - room - below + wanted + wantedBelow, lineSpacingMultiplier)
        setPadding(paddingLeft, paddingTop - room + wanted, paddingRight, paddingBottom - below + wantedBelow)
        room = wanted
        below = wantedBelow
    }

    /**
     * Sets [rect] to each line's part of [start]..[end] in turn, which is [draw]n with its start
     * and end in the text. The room for words' brackets and the next line's furigana isn't part of a line.
     */
    private inline fun forEachLine(start: Int, end: Int, draw: (from: Int, to: Int) -> Unit) {
        val layout = layout
        val stop = minOf(end, text.length)
        if (start >= stop) return
        for (line in layout.getLineForOffset(start)..layout.getLineForOffset(stop - 1)) {
            val from = maxOf(start, layout.getLineStart(line))
            val to = minOf(stop, layout.getLineEnd(line))
            val left = layout.getPrimaryHorizontal(from)
            val right = if (to >= layout.getLineEnd(line)) layout.getLineRight(line) else layout.getPrimaryHorizontal(to)
            val bottom = layout.getLineBottom(line) - if (line < layout.lineCount - 1) room + below else 0
            rect.set(minOf(left, right), layout.getLineTop(line).toFloat(), maxOf(left, right), bottom.toFloat())
            draw(from, to)
        }
    }

    private companion object {
        /** Furigana's size, of the text's */
        const val RUBY_SIZE = 0.5f

        /** How narrow a reading longer than its characters gets, before it's wider than them */
        const val MIN_RUBY_SCALE_X = 0.6f

        /** The room under a line for words' brackets, dp */
        const val WORD_ROOM = 5f

        /** A box's end in all boxes' text, in the text's colour, fainter than words' brackets */
        const val BOX_END_ALPHA = 0x80 shl 24

        /** Words' brackets in the text's colour, a little lighter */
        const val WORD_ALPHA = 0x99 shl 24
    }
}
