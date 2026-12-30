package io.github.kvth.hiroi.practice

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PathMeasure
import android.graphics.RectF
import android.view.MotionEvent
import android.view.View
import android.view.animation.LinearInterpolator

/**
 * The box writing practice is written in: a square in the middle of the view with a dashed cross,
 * the strokes written ([strokes]: each one's x, y…), and what the page puts over them: the
 * character in grey to trace ([guide], where the next stroke starts marked with a dot), a stroke
 * just written wrongly until the finger's down again ([wrong]), the strokes meant there dashed
 * with a dot where they start and their number ([meant]), the strokes written wrongly
 * ([marked]), each in its [Fault]'s colour, and the character written stroke by stroke ([play]). A stroke lifted goes to
 * [onStroke]; the page adds it with [add] if it's kept.
 */
@SuppressLint("ViewConstructor")
class PracticePad(context: Context, private val colors: Colors) : View(context) {
    /** The text's, the secondary text's, the accent's, red for what's wrong, and a stroke's that's right but out of order */
    class Colors(val ink: Int, val secondary: Int, val accent: Int, val wrong: Int, val order: Int)

    /** What a stroke written wrongly is: one of the character's written too early or late, or anything else */
    enum class Fault { ORDER, WRONG }

    private val dp = resources.displayMetrics.density

    var onStroke: ((FloatArray) -> Unit)? = null

    /** Whether strokes can be written now */
    var writable = true

    private val written = mutableListOf<FloatArray>()
    val strokes: List<FloatArray> get() = written.toList()

    var guide: List<FloatArray> = emptyList()
        set(value) {
            field = value
            invalidate()
        }

    /** The stroke of [guide] whose start is marked; -1 for none */
    var nextStart = -1
        set(value) {
            field = value
            invalidate()
        }

    /** A stroke written wrongly, shown until the finger's down again */
    var wrong: Pair<FloatArray, Fault>? = null
        set(value) {
            field = value
            invalidate()
        }

    /** The strokes meant, each with its number from 0, dashed */
    var meant: List<Pair<FloatArray, Int>> = emptyList()
        set(value) {
            field = value
            invalidate()
        }

    /** Which of [strokes] are written wrongly, and how */
    var marked: Map<Int, Fault> = emptyMap()
        set(value) {
            field = value
            invalidate()
        }

    private var current: Path? = null
    private val currentPoints = ArrayList<Float>()

    /** What [play] draws, and how far it is along their length */
    private var playing: List<Path> = emptyList()
    private var played = 0f
    private var animator: ValueAnimator? = null

    private val inkPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 5 * dp
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
        color = colors.ink
    }
    private val wrongPaint = Paint(inkPaint).apply { color = colors.wrong }
    private val orderPaint = Paint(inkPaint).apply { color = colors.order }
    private val guidePaint = Paint(inkPaint).apply {
        strokeWidth = 9 * dp
        color = colors.secondary
        alpha = 0x40
    }
    private val playPaint = Paint(inkPaint).apply {
        strokeWidth = 7 * dp
        color = colors.secondary
        alpha = 0xA0
    }
    private val meantPaint = Paint(inkPaint).apply {
        strokeWidth = 3 * dp
        color = colors.accent
        pathEffect = DashPathEffect(floatArrayOf(8 * dp, 6 * dp), 0f)
    }
    private val dotPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = colors.accent }
    private val numberPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = colors.accent
        textSize = 14 * dp
        isFakeBoldText = true
    }
    private val framePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1 * dp
        color = colors.secondary
        alpha = 0x80
    }
    private val crossPaint = Paint(framePaint).apply {
        alpha = 0x40
        pathEffect = DashPathEffect(floatArrayOf(6 * dp, 6 * dp), 0f)
    }
    private val frame = RectF()

    fun add(stroke: FloatArray) {
        written += stroke
        invalidate()
    }

    fun removeLast() {
        if (written.isNotEmpty()) written.removeAt(written.lastIndex)
        marked = emptyMap()
        invalidate()
    }

    /** Nothing written, nothing over it */
    fun clear() {
        stop()
        written.clear()
        current = null
        guide = emptyList()
        nextStart = -1
        wrong = null
        meant = emptyList()
        marked = emptyMap()
    }

    /** [lines] drawn one after another, as they're written, then [onEnd] */
    fun play(lines: List<FloatArray>, onEnd: () -> Unit = {}) {
        stop()
        playing = lines.map(::path)
        val total = playing.sumOf { PathMeasure(it, false).length.toDouble() }.toFloat()
        if (total <= 0f) return onEnd()
        animator = ValueAnimator.ofFloat(0f, total).apply {
            duration = (PLAY_MS_PER_STROKE * lines.size).coerceAtMost(PLAY_MS_MOST)
            interpolator = LinearInterpolator()
            addUpdateListener {
                played = it.animatedValue as Float
                invalidate()
            }
            addListener(object : android.animation.AnimatorListenerAdapter() {
                override fun onAnimationEnd(animation: android.animation.Animator) {
                    if (animator === animation) onEnd()
                }
            })
            start()
        }
    }

    private fun stop() {
        animator?.let {
            animator = null
            it.cancel()
        }
        playing = emptyList()
        invalidate()
    }

    override fun onDetachedFromWindow() {
        stop()
        super.onDetachedFromWindow()
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (!writable) return false
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                parent.requestDisallowInterceptTouchEvent(true)
                wrong = null
                currentPoints.clear()
                current = Path().apply { moveTo(event.x, event.y) }
                currentPoints += event.x
                currentPoints += event.y
            }
            MotionEvent.ACTION_MOVE -> {
                val path = current ?: return true
                for (i in 0 until event.historySize) addPoint(path, event.getHistoricalX(i), event.getHistoricalY(i))
                addPoint(path, event.x, event.y)
            }
            MotionEvent.ACTION_UP -> {
                val path = current ?: return true
                addPoint(path, event.x, event.y)
                current = null
                invalidate()
                onStroke?.invoke(currentPoints.toFloatArray())
            }
            MotionEvent.ACTION_CANCEL -> {
                current = null
                invalidate()
            }
        }
        return true
    }

    private fun addPoint(path: Path, x: Float, y: Float) {
        path.lineTo(x, y)
        currentPoints += x
        currentPoints += y
        invalidate()
    }

    private fun path(points: FloatArray) = Path().apply {
        if (points.size < 2) return@apply
        moveTo(points[0], points[1])
        // A dot tapped is a short line, so it shows
        if (points.size == 2) lineTo(points[0] + 0.1f, points[1])
        for (i in 2 until points.size - 1 step 2) lineTo(points[i], points[i + 1])
    }

    private fun paint(fault: Fault) = if (fault == Fault.ORDER) orderPaint else wrongPaint

    override fun onDraw(canvas: Canvas) {
        val side = minOf(width, height).toFloat()
        val left = (width - side) / 2
        val top = (height - side) / 2
        val inset = framePaint.strokeWidth / 2
        frame.set(left + inset, top + inset, left + side - inset, top + side - inset)
        canvas.drawRoundRect(frame, 8 * dp, 8 * dp, framePaint)
        canvas.drawLine(width / 2f, top, width / 2f, top + side, crossPaint)
        canvas.drawLine(left, height / 2f, left + side, height / 2f, crossPaint)
        for (line in guide) canvas.drawPath(path(line), guidePaint)
        guide.getOrNull(nextStart)?.takeIf { it.size >= 2 }?.let { canvas.drawCircle(it[0], it[1], 6 * dp, dotPaint) }
        drawPlayed(canvas)
        written.forEachIndexed { i, stroke -> canvas.drawPath(path(stroke), marked[i]?.let(::paint) ?: inkPaint) }
        current?.let { canvas.drawPath(it, inkPaint) }
        wrong?.let { (stroke, fault) -> canvas.drawPath(path(stroke), paint(fault)) }
        for ((line, number) in meant) {
            if (line.size < 2) continue
            canvas.drawPath(path(line), meantPaint)
            canvas.drawCircle(line[0], line[1], 4 * dp, dotPaint)
            canvas.drawText((number + 1).toString(), line[0] + 6 * dp, line[1] - 6 * dp, numberPaint)
        }
    }

    /** As much of [playing] as [play] has got to */
    private fun drawPlayed(canvas: Canvas) {
        var left = played
        for (path in playing) {
            if (left <= 0f) break
            val measure = PathMeasure(path, false)
            if (left >= measure.length) {
                canvas.drawPath(path, playPaint)
            } else {
                val part = Path()
                measure.getSegment(0f, left, part, true)
                canvas.drawPath(part, playPaint)
            }
            left -= measure.length
        }
    }

    private companion object {
        const val PLAY_MS_PER_STROKE = 450L
        const val PLAY_MS_MOST = 6000L
    }
}
