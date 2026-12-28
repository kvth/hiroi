package io.github.kvth.hiroi

import android.animation.ValueAnimator
import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.Insets
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.RectF
import android.graphics.drawable.Drawable
import android.view.HapticFeedbackConstants
import android.view.View
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/**
 * The tab that comes out of the edge of the screen a finger drags to, with what lifting it there
 * does in the app below ([AppMove]): it grows and fills up the nearer the finger gets, and is
 * [armed] with a tick once it's full. Dragged back it goes in again, and lifting it does nothing.
 * Two fingers swiping pull it out too, wherever they are. It's drawn as big as [view], over all
 * that's on the screen, the round button and its icons too.
 */
class EdgeTab(private val view: View) : Drawable() {
    private val dp = view.resources.displayMetrics.density
    private var move: AppMove? = null
    private var progress = 0f // 0 in the edge, 1 all the way out
    private var armed = false // lifted now, the finger does [move]
    private var fingerX = 0f
    private var fingerY = 0f
    private var beside = 1 // the side of the finger it's on along the edge, so the finger doesn't cover it
    private var goingIn: ValueAnimator? = null

    /** Whether it shows; not over a saved screen or a picture, which have no app below */
    var shows = true

    /** The system bars, inside which the edges are */
    var bars: Insets = Insets.NONE

    private val back = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = BACK }
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val rim = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = dp
        color = RIM
    }
    private val icon = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 2.5f * dp
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
        color = 0xFFFFFFFF.toInt()
    }
    private val shape = RectF()

    // Both point right; turned to where the move goes
    private val arrow = Path().apply {
        moveTo(-9 * dp, 0f)
        lineTo(9 * dp, 0f)
        moveTo(3 * dp, -6 * dp)
        lineTo(9 * dp, 0f)
        lineTo(3 * dp, 6 * dp)
    }
    private val chevrons = Path().apply {
        for (x in listOf(-6 * dp, 2 * dp)) {
            moveTo(x, -7 * dp)
            lineTo(x + 6 * dp, 0f)
            lineTo(x, 7 * dp)
        }
    }

    /** Out as far as [to] (1 or more: all the way) for [towards], beside the finger at ([x], [y]) in the view */
    fun pull(towards: AppMove, to: Float, x: Float, y: Float) {
        goingIn?.cancel()
        if (move != towards || progress <= 0f) {
            move = towards
            armed = false
            beside = if (towards.isArrow) { if (y > (BESIDE + LENGTH) * dp) -1 else 1 } else if (x < view.width / 2f) 1 else -1
        }
        progress = to.coerceIn(0f, 1f)
        fingerX = x
        fingerY = y
        // Fingers move a little as they're lifted
        val far = progress >= if (armed) STILL_ARMED else 1f
        if (far && !armed && shows) view.performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK)
        armed = far
        invalidateSelf()
    }

    /** The finger lifted: what it does, if the tab was all the way out; else the tab goes back in */
    fun letGo(): AppMove? {
        val does = move?.takeIf { armed }
        if (does != null) hide() else goIn()
        return does
    }

    /** The drag is something else now: back in, and lifting the finger does nothing */
    fun goIn() {
        armed = false
        if (progress <= 0f) return
        goingIn?.cancel()
        goingIn = ValueAnimator.ofFloat(progress, 0f).apply {
            duration = GO_IN_MS
            addUpdateListener {
                progress = it.animatedValue as Float
                invalidateSelf()
            }
            start()
        }
    }

    fun hide() {
        goingIn?.cancel()
        progress = 0f
        armed = false
        invalidateSelf()
    }

    override fun draw(canvas: Canvas) {
        val move = move ?: return
        if (progress <= 0f || !shows) return
        val left = bars.left.toFloat()
        val top = bars.top.toFloat()
        val right = (bounds.width() - bars.right).toFloat()
        val bottom = (bounds.height() - bars.bottom).toFloat()
        val out = DEPTH * dp * progress
        val radius = RADIUS * dp
        val half = LENGTH / 2 * dp
        // The side in the edge is square: its round corners are past it
        fun along(finger: Float, start: Float, end: Float) =
            (finger + beside * BESIDE * dp).coerceIn(start + half, max(start + half, end - half))
        val middleX: Float
        val middleY: Float
        if (move.isArrow) {
            middleY = along(fingerY, top, bottom)
            // A swipe to the left goes to the left edge, and presses →
            if (move == AppMove.ARROW_RIGHT) shape.set(left - radius, middleY - half, left + out, middleY + half)
            else shape.set(right - out, middleY - half, right + radius, middleY + half)
            middleX = if (move == AppMove.ARROW_RIGHT) left + out - DEPTH / 2 * dp else right - out + DEPTH / 2 * dp
        } else {
            middleX = along(fingerX, left, right)
            if (move == AppMove.PAGE_DOWN) shape.set(middleX - half, top - radius, middleX + half, top + out)
            else shape.set(middleX - half, bottom - out, middleX + half, bottom + radius)
            middleY = if (move == AppMove.PAGE_DOWN) top + out - DEPTH / 2 * dp else bottom - out + DEPTH / 2 * dp
        }
        canvas.save()
        canvas.clipRect(left, top, right, bottom)
        canvas.drawRoundRect(shape, radius, radius, back)
        canvas.save()
        if (!armed) {
            // Filled from the edge on
            val filled = out * progress
            when (move) {
                AppMove.ARROW_RIGHT -> canvas.clipRect(left, top, left + filled, bottom)
                AppMove.ARROW_LEFT -> canvas.clipRect(right - filled, top, right, bottom)
                AppMove.PAGE_DOWN -> canvas.clipRect(left, top, right, top + filled)
                AppMove.PAGE_UP -> canvas.clipRect(left, bottom - filled, right, bottom)
            }
        }
        fill.color = if (armed) ARMED else FILLING
        canvas.drawRoundRect(shape, radius, radius, fill)
        canvas.restore()
        canvas.drawRoundRect(shape, radius, radius, rim)
        canvas.translate(middleX, middleY)
        canvas.rotate(
            when (move) {
                AppMove.ARROW_RIGHT -> 0f
                AppMove.PAGE_DOWN -> 90f
                AppMove.ARROW_LEFT -> 180f
                AppMove.PAGE_UP -> 270f
            },
        )
        if (armed) canvas.scale(ARMED_ICON, ARMED_ICON)
        icon.alpha = if (armed) 255 else (80 + 120 * progress).toInt()
        canvas.drawPath(if (move.isArrow) arrow else chevrons, icon)
        canvas.restore()
    }

    override fun setAlpha(alpha: Int) = Unit

    override fun setColorFilter(colorFilter: ColorFilter?) = Unit

    @Deprecated("Deprecated in Java")
    override fun getOpacity() = PixelFormat.TRANSLUCENT

    companion object {
        /** From how near the edge (dp) a finger pulls the tab out, and how near it's all the way out */
        private const val FROM = 112f
        private const val FULL = 32f

        /** How far (dp) a finger, or two, have to have gone for it, wherever they started */
        private const val TRAVEL = 48f

        /** Once armed, it stays so until it's back to this much */
        private const val STILL_ARMED = 0.85f

        /** How far out it comes, how long it is along the edge, and its middle's distance from the finger, in dp */
        private const val DEPTH = 56f
        private const val LENGTH = 72f
        private const val BESIDE = 88f
        private const val RADIUS = 28f
        private const val GO_IN_MS = 150L
        private const val ARMED_ICON = 1.2f

        private const val BACK = 0xE6303238.toInt()
        private const val FILLING = 0x994A90FF.toInt()
        private const val ARMED = 0xFF1E6FE0.toInt()
        private const val RIM = 0x80FFFFFF.toInt()

        /**
         * How far out one finger pulls it that went ([dx], [dy]) and is [toEdge] from the edge
         * it's heading for (all in pixels, [dp] to a dp): nothing until it's near, and not all
         * the way for a finger that only started near it.
         */
        fun pulled(dx: Float, dy: Float, toEdge: Float, dp: Float): Float =
            min((FROM - toEdge / dp) / (FROM - FULL), swiped(dx, dy, dp)).coerceIn(0f, 1f)

        /** How far out two fingers pull it that went ([dx], [dy]) */
        fun swiped(dx: Float, dy: Float, dp: Float): Float = (max(abs(dx), abs(dy)) / (TRAVEL * dp)).coerceIn(0f, 1f)
    }
}
