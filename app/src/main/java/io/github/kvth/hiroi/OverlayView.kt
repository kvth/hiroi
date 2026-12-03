package io.github.kvth.hiroi

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Insets
import android.graphics.Paint
import android.graphics.PointF
import android.graphics.Rect
import android.graphics.RectF
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import io.github.kvth.hiroi.marks.MarkStyle
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

/** Dims the screen and outlines every captured text block; reports which block was tapped. */
@SuppressLint("ViewConstructor")
class OverlayView(
    context: Context,
    blocks: List<TextBlock>,
    /** The tapped block and the tap's screen coordinates */
    private val onBlockTap: (TextBlock, Int, Int) -> Unit,
    /** A tap outside every box, with its screen coordinates */
    private val onEmptyTap: (Int, Int) -> Unit,
    /** A region dragged out on the screen, in screen coordinates */
    private val onRegion: (Rect) -> Unit = {},
    /** Two fingers dragged over the screen, to scroll the app below; false if it can't be */
    private val onScroll: (AppScroll) -> Boolean = { false },
) : View(context) {

    var blocks: List<TextBlock> = blocks
        set(value) {
            field = value
            selected = null
        }

    /** Shows [all] boxes (the app's OCR checked, OCR's added) without losing the selection, if it's still there. */
    fun showBlocks(all: List<TextBlock>) {
        val keep = selected
        blocks = all
        selected = keep?.takeIf { it in all }
    }

    /** The looked-up word's characters on screen, one rectangle per line. */
    var highlight: List<RectF> = emptyList()
        set(value) {
            field = value
            invalidate()
        }

    var selected: TextBlock? = null
        set(value) {
            field = value
            invalidate()
        }

    /** The region whose text the panel shows (or the one being dragged out), in screen coordinates */
    var region: Rect? = null
        set(value) {
            field = value
            invalidate()
        }

    /** A word marked in its rule's [color] (from Anki, see marks/), one rectangle per line. */
    class Mark(val lines: List<RectF>, val color: Int)

    var marks: List<Mark> = emptyList()
        set(value) {
            field = value
            invalidate()
        }

    /**
     * The screen as it was when Hiroi was triggered, shown instead of the live one so that what
     * the boxes are about stays (a toast or notification that times out, a video, an animation).
     * Null shows the live screen.
     */
    var frozen: Bitmap? = null
        set(value) {
            // Another screen isn't zoomed in where this one was
            if (value !== field) setZoom(1f, 0f, 0f)
            field = value
            invalidate()
        }

    /**
     * The frozen screen pinched bigger: drawn [zoomScale] times as big, moved by [zoomX] and
     * [zoomY], with its boxes; Hiroi's own picture, so neither the app nor OCR need do anything.
     */
    private var zoomScale = 1f
    private var zoomX = 0f
    private var zoomY = 0f

    /** [screen] (in screen coordinates) where the overlay shows it, zoomed in or not */
    fun shown(screen: Rect): Rect {
        getLocationOnScreen(screenOffset)
        rect.set(screen)
        rect.toView()
        rect.offset(screenOffset[0].toFloat(), screenOffset[1].toFloat())
        return Rect().also(rect::round)
    }

    /** The system bars, which stay live: the system draws them over the overlay anyway. */
    var liveBars: Insets = Insets.NONE
        set(value) {
            field = value
            invalidate()
        }

    /**
     * A replayed screen compared with when it was saved: where its saved boxes are that aren't
     * there now ([gone], dashed red), and boxes that are new or read differently, in their colour.
     */
    var gone: List<Rect> = emptyList()
        set(value) {
            field = value
            invalidate()
        }

    var flagged: Map<TextBlock, Int> = emptyMap()
        set(value) {
            field = value
            invalidate()
        }

    /**
     * Furigana: [reading] over a word's kanji, which are [lines] (a rectangle per line); with
     * [vertical] text, on their right, top to bottom.
     */
    class Reading(val lines: List<RectF>, val reading: String, val vertical: Boolean)

    var readings: List<Reading> = emptyList()
        set(value) {
            field = value
            invalidate()
        }

    /** A word (a rectangle per line), underlined on its own: under it, or left of [vertical] text */
    class Word(val lines: List<RectF>, val vertical: Boolean)

    var words: List<Word> = emptyList()
        set(value) {
            field = value
            invalidate()
        }

    /** How marks look: a background of [opacity] percent, or an underline. */
    var markStyle = MarkStyle()
        set(value) {
            field = value
            invalidate()
        }

    private val dp = resources.displayMetrics.density
    private val screenOffset = IntArray(2)
    private val rect = RectF()
    private val characterRect = RectF()

    private val outline = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.5f * dp
        color = 0xCC4A90FF.toInt()
    }
    private val ocrOutline = Paint(outline).apply { pathEffect = DashPathEffect(floatArrayOf(6 * dp, 4 * dp), 0f) }
    private val fill = Paint().apply { color = 0x1A4A90FF }
    private val selectedFill = Paint().apply { color = 0x664A90FF }
    private val ocrBackground = Paint().apply { color = 0xEEFFFFFF.toInt() }
    private val ocrText = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = 0xFF1A1A1A.toInt()
        textAlign = Paint.Align.CENTER
    }
    private val markPaint = Paint()
    private val flaggedOutline = Paint(outline).apply { strokeWidth = 3 * dp }
    private val goneOutline = Paint(flaggedOutline).apply {
        color = GONE
        pathEffect = DashPathEffect(floatArrayOf(6 * dp, 4 * dp), 0f)
    }
    // Furigana in dark ink with a light outline, so they read over any picture or text under them
    private val rubyInk = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = 0xFF1A1A1A.toInt()
        textAlign = Paint.Align.CENTER
    }
    private val rubyOutline = Paint(rubyInk).apply {
        style = Paint.Style.STROKE
        strokeJoin = Paint.Join.ROUND
        strokeWidth = 3 * dp
        color = 0xF2FFFFFF.toInt()
    }
    private val wordLine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        strokeWidth = 2 * dp
        strokeCap = Paint.Cap.ROUND
    }
    private val highlightFill = Paint().apply { color = 0x66FFB300 }
    private val highlightLine = Paint().apply { color = 0xFFFF8F00.toInt() }
    private val regionFill = Paint().apply { color = 0x22FFB300 }
    private val regionOutline = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 2 * dp
        color = 0xFFFF8F00.toInt()
        pathEffect = DashPathEffect(floatArrayOf(8 * dp, 5 * dp), 0f)
    }

    override fun onDraw(canvas: Canvas) {
        getLocationOnScreen(screenOffset)
        canvas.translate(scrollShift.x, scrollShift.y)
        frozen?.let { picture ->
            canvas.save()
            canvas.clipRect(liveBars.left, liveBars.top, width - liveBars.right, height - liveBars.bottom)
            canvas.translate(zoomX, zoomY)
            canvas.scale(zoomScale, zoomScale)
            canvas.drawBitmap(picture, -screenOffset[0].toFloat(), -screenOffset[1].toFloat(), null)
            canvas.restore()
        }
        canvas.drawColor(0x33000000)
        // Zoomed in, the boxes go with the picture: not over the bars, which show the live screen
        if (zoomScale > 1f) canvas.clipRect(liveBars.left, liveBars.top, width - liveBars.right, height - liveBars.bottom)
        val radius = 4 * dp
        for (block in blocks) {
            rect.set(block.bounds)
            rect.toView()
            if (block.ocr) drawRecognizedText(canvas, block)
            canvas.drawRoundRect(rect, radius, radius, if (block === selected) selectedFill else fill)
            canvas.drawRoundRect(rect, radius, radius, if (block.ocr) ocrOutline else outline)
        }
        for ((block, color) in flagged) {
            rect.set(block.bounds)
            rect.toView()
            flaggedOutline.color = color
            canvas.drawRoundRect(rect, radius, radius, flaggedOutline)
        }
        for (box in gone) {
            rect.set(box)
            rect.toView()
            canvas.drawRoundRect(rect, radius, radius, goneOutline)
        }
        for (mark in marks) {
            for (line in mark.lines) {
                rect.set(line)
                rect.toView()
                markStyle.draw(canvas, rect, mark.color, markPaint, dp)
            }
        }
        for ((i, word) in words.withIndex()) drawWord(canvas, word, WORD_COLORS[i % WORD_COLORS.size])
        for (reading in readings) drawReading(canvas, reading)
        region?.let {
            rect.set(it)
            rect.toView()
            canvas.drawRect(rect, regionFill)
            canvas.drawRect(rect, regionOutline)
        }
        for (line in highlight) {
            rect.set(line)
            rect.toView()
            canvas.drawRect(rect, highlightFill)
            canvas.drawRect(rect.left, rect.bottom - 2 * dp, rect.right, rect.bottom, highlightLine)
        }
    }

    /** A word's line under it, a little shorter than it so the next word's starts apart; left of vertical text */
    private fun drawWord(canvas: Canvas, word: Word, color: Int) {
        wordLine.color = color
        val inset = 2 * dp
        for (line in word.lines) {
            rect.set(line)
            rect.toView()
            // Clear of the box's outline
            if (word.vertical) canvas.drawLine(rect.left - 3 * dp, rect.top + inset, rect.left - 3 * dp, rect.bottom - inset, wordLine)
            else canvas.drawLine(rect.left + inset, rect.bottom + 3 * dp, rect.right - inset, rect.bottom + 3 * dp, wordLine)
        }
    }

    /**
     * Furigana a [RUBY_SIZE] of the characters' size: centred over them, squeezed sideways if
     * wider (up to a point); right of vertical text, a kana under the other. A word broken over
     * lines gets a share of its reading on each, by how long its part there is.
     */
    private fun drawReading(canvas: Canvas, reading: Reading) {
        val lengths = reading.lines.map { if (reading.vertical) it.height() else it.width() }
        val total = lengths.sum().takeIf { it > 0f } ?: return
        var shown = 0
        var along = 0f
        for ((i, line) in reading.lines.withIndex()) {
            along += lengths[i]
            val share = if (i == reading.lines.lastIndex) reading.reading.length else (reading.reading.length * along / total).toInt().coerceIn(shown, reading.reading.length)
            val part = reading.reading.substring(shown, share)
            shown = share
            if (part.isEmpty()) continue
            rect.set(line)
            rect.toView()
            if (reading.vertical) {
                val size = rect.width() * RUBY_SIZE
                setRubySize(size, 1f)
                val step = minOf(size, rect.height() / part.length)
                val x = rect.right + size * 0.6f
                for ((k, c) in part.withIndex()) {
                    val y = rect.top + step * (k + 0.5f) - (rubyInk.ascent() + rubyInk.descent()) / 2
                    canvas.drawText(c.toString(), x, y, rubyOutline)
                    canvas.drawText(c.toString(), x, y, rubyInk)
                }
            } else {
                setRubySize(rect.height() * RUBY_SIZE, 1f)
                val width = rubyInk.measureText(part)
                if (width > rect.width()) setRubySize(rubyInk.textSize, maxOf(MIN_RUBY_SCALE_X, rect.width() / width))
                val y = rect.top - rubyInk.descent()
                canvas.drawText(part, rect.centerX(), y, rubyOutline)
                canvas.drawText(part, rect.centerX(), y, rubyInk)
            }
        }
    }

    /** This, in screen coordinates, where the view draws it: in its own coordinates, zoomed in as the frozen screen is */
    private fun RectF.toView(): RectF {
        offset(-screenOffset[0].toFloat(), -screenOffset[1].toFloat())
        set(left * zoomScale + zoomX, top * zoomScale + zoomY, right * zoomScale + zoomX, bottom * zoomScale + zoomY)
        return this
    }

    private fun setRubySize(size: Float, scaleX: Float) {
        for (paint in listOf(rubyInk, rubyOutline)) {
            paint.textSize = size
            paint.textScaleX = scaleX
        }
    }

    /**
     * OCR text drawn over the picture where it was found, each character in its own box, so it's
     * visible what was read (works for vertical text too, whose boxes run downwards).
     */
    private fun drawRecognizedText(canvas: Canvas, block: TextBlock) {
        val characters = block.characters
        val area = RectF(block.bounds).toView()
        canvas.drawRect(area, ocrBackground)
        if (characters == null) {
            ocrText.textSize = minOf(area.height() * 0.8f, area.width() / maxOf(block.text.length, 1) * 1.1f)
            canvas.drawText(block.text, area.centerX(), area.centerY() - (ocrText.ascent() + ocrText.descent()) / 2, ocrText)
            return
        }
        for (i in block.text.indices) {
            characterRect.set(characters.getOrNull(block.textOffset + i) ?: continue)
            val box = characterRect.toView()
            ocrText.textSize = maxOf(box.height(), box.width()) * 0.9f
            val x = box.centerX()
            val y = box.centerY() - (ocrText.ascent() + ocrText.descent()) / 2
            canvas.drawText(block.text, i, i + 1, x, y, ocrText)
        }
    }

    private val dragSlop = ViewConfiguration.get(context).scaledTouchSlop * 2
    private var downX = 0
    private var downY = 0
    private var dragging = false
    private var regionBefore: Rect? = null

    /** Where the point between the fingers went while two drag the app below, and when; null otherwise */
    private var scrollPoints: MutableList<PointF>? = null
    private val scrollTimes = mutableListOf<Long>()
    private var scrollEnded = false // a finger was lifted: the rest of the gesture doesn't count
    private val scrollShift = PointF() // how far the screen is drawn moved with the fingers
    private var twoFingers = TwoFingers.UNDECIDED
    private var startSpan = 0f // how far apart the fingers were when the second came down
    private val startFocus = PointF() // the point between them then, in the view
    private var startZoom = floatArrayOf(1f, 0f, 0f) // the zoom then: scale, x, y

    /** What two fingers do: not known until they've moved; scroll the app below, zoom the frozen screen, or nothing */
    private enum class TwoFingers { UNDECIDED, SCROLL, ZOOM, NONE }

    /**
     * A tap picks a box; a drag selects the region between where it started and ended. A drag
     * with two fingers scrolls the app below: the screen follows the fingers, and the drag is
     * handed on ([onScroll]) when they're lifted. Two fingers pinching zoom the frozen screen
     * instead, and move it about while it's zoomed in; a tap or drag there is where it shows.
     */
    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        getLocationOnScreen(screenOffset)
        if (scrollTouch(event)) return true
        val x = ((event.x - zoomX) / zoomScale).toInt() + screenOffset[0]
        val y = ((event.y - zoomY) / zoomScale).toInt() + screenOffset[1]
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                downX = x
                downY = y
                dragging = false
                regionBefore = region
            }
            MotionEvent.ACTION_MOVE -> {
                if (!dragging && (abs(x - downX) > dragSlop || abs(y - downY) > dragSlop)) dragging = true
                if (dragging) region = Rect(min(downX, x), min(downY, y), max(downX, x), max(downY, y))
            }
            MotionEvent.ACTION_UP -> {
                if (dragging) {
                    region?.let(onRegion)
                } else {
                    val hit = blockAt(x, y)
                    if (hit != null) onBlockTap(hit, x, y) else onEmptyTap(x, y)
                }
            }
            MotionEvent.ACTION_CANCEL -> if (dragging) region = regionBefore
        }
        return true
    }

    /**
     * Two fingers: once they've moved, either they pinch (or the frozen screen is zoomed in
     * already), and zoom and move it, or they drag, and the screen follows them and the drag is
     * handed on ([onScroll]). True while that's what the touch is.
     */
    private fun scrollTouch(event: MotionEvent): Boolean {
        val points = scrollPoints
        if (points == null) {
            if (event.actionMasked != MotionEvent.ACTION_POINTER_DOWN) return false
            // The second finger: a region the first had started dragging out is dropped
            if (dragging) region = regionBefore
            dragging = false
            scrollPoints = mutableListOf(between(event))
            scrollTimes.clear()
            scrollTimes += event.eventTime
            scrollEnded = false
            startSpan = span(event)
            startFocus.set(focus(event))
            startZoom = floatArrayOf(zoomScale, zoomX, zoomY)
            twoFingers = if (zoomScale > 1f) TwoFingers.ZOOM else TwoFingers.UNDECIDED
            return true
        }
        when (event.actionMasked) {
            MotionEvent.ACTION_MOVE, MotionEvent.ACTION_POINTER_UP -> if (!scrollEnded) {
                val point = between(event)
                points += point
                scrollTimes += event.eventTime
                val focus = focus(event)
                if (twoFingers == TwoFingers.UNDECIDED) twoFingers = when {
                    // Only Hiroi's own picture can be zoomed: the live screen is the app's
                    abs(span(event) - startSpan) > dragSlop -> if (frozen != null) TwoFingers.ZOOM else TwoFingers.NONE
                    hypot(focus.x - startFocus.x, focus.y - startFocus.y) > dragSlop -> TwoFingers.SCROLL
                    else -> TwoFingers.UNDECIDED
                }
                when (twoFingers) {
                    TwoFingers.SCROLL -> scrollShift.set(point.x - points[0].x, point.y - points[0].y)
                    TwoFingers.ZOOM -> pinch(startSpan.takeIf { it > 0f }?.let { span(event) / it } ?: 1f, focus)
                    else -> {}
                }
                invalidate()
                scrollEnded = event.actionMasked == MotionEvent.ACTION_POINTER_UP
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                scrollPoints = null
                // Stays where the fingers left it while the overlay closes
                val handedOn = twoFingers == TwoFingers.SCROLL && event.actionMasked == MotionEvent.ACTION_UP && onScroll(AppScroll(points, scrollTimes.toList()))
                if (!handedOn) {
                    scrollShift.set(0f, 0f)
                    // Pinched back almost all the way: as it was
                    if (zoomScale < MIN_ZOOM) setZoom(1f, 0f, 0f)
                    invalidate()
                }
            }
        }
        return true
    }

    /**
     * The zoom the fingers started with, [factor] times as big: what was under the point
     * between them stays under it as it moves to [focus], and the picture covers the view.
     */
    private fun pinch(factor: Float, focus: PointF) {
        val (scale, x, y) = startZoom
        val newScale = (scale * factor).coerceIn(1f, MAX_ZOOM)
        // Where the fingers started on the unzoomed picture
        val pictureX = (startFocus.x - x) / scale
        val pictureY = (startFocus.y - y) / scale
        setZoom(newScale, focus.x - pictureX * newScale, focus.y - pictureY * newScale)
    }

    private fun setZoom(scale: Float, x: Float, y: Float) {
        zoomScale = scale
        zoomX = x.coerceIn(width * (1 - scale), 0f)
        zoomY = y.coerceIn(height * (1 - scale), 0f)
        invalidate()
    }

    /** How far apart the first two fingers are */
    private fun span(event: MotionEvent) = hypot(event.getX(0) - event.getX(1), event.getY(0) - event.getY(1))

    /** The point between the fingers, in the view */
    private fun focus(event: MotionEvent) = between(event).apply { offset(-screenOffset[0].toFloat(), -screenOffset[1].toFloat()) }

    /** The point between the fingers on the screen, which the view moves with while they drag */
    private fun between(event: MotionEvent): PointF {
        var x = 0f
        var y = 0f
        for (i in 0 until event.pointerCount) {
            x += event.getX(i)
            y += event.getY(i)
        }
        return PointF(x / event.pointerCount + screenOffset[0], y / event.pointerCount + screenOffset[1])
    }

    /**
     * The box at screen point ([x], [y]); containers and their children overlap, so the smallest,
     * and of boxes as small (a link around its text), one that knows where its characters are.
     * The app's text comes before OCR's reading of it where the app says where its characters
     * are (OCR's box hugs the letters, so it's often the smaller); a picture's description doesn't.
     */
    fun blockAt(x: Int, y: Int): TextBlock? {
        val hits = blocks.filter { it.bounds.contains(x, y) }
        val appCharacters = hits.any { !it.ocr && it.characters != null }
        return hits.minWithOrNull(
            compareBy<TextBlock> { it.ocr && appCharacters }
                .thenBy { it.bounds.width().toLong() * it.bounds.height() }
                .thenBy { it.characters == null },
        )
    }

    companion object {
        /** Furigana's size, of their characters' (as the panel's); squeezed at most to this much of their width */
        const val RUBY_SIZE = 0.45f
        const val MIN_RUBY_SCALE_X = 0.6f

        /** How far the frozen screen can be zoomed in; less than [MIN_ZOOM] when the fingers are lifted is back to as it was */
        const val MAX_ZOOM = 5f
        const val MIN_ZOOM = 1.1f

        /** Words underlined on their own, the next in the other colour: neither the boxes' blue nor the highlight's orange */
        val WORD_COLORS = intArrayOf(0xF02E9E5B.toInt(), 0xF09C27B0.toInt())

        /** A replayed screen's boxes compared with when it was saved: gone, new, read differently */
        const val GONE = 0xFFE53935.toInt()
        const val ADDED = 0xFF43A047.toInt()
        const val CHANGED = 0xFFFB8C00.toInt()
    }
}
