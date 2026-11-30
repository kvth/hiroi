package io.github.kvth.hiroi

import android.accessibilityservice.GestureDescription
import android.accessibilityservice.GestureDescription.StrokeDescription
import android.graphics.Path
import android.graphics.PointF
import kotlin.math.hypot

/**
 * A two-finger drag on the overlay, to be done again with one finger on the app below: the path
 * of the point between the fingers, in screen coordinates, and when it got to each point (uptime ms).
 */
class AppScroll(private val points: List<PointF>, private val times: List<Long>) {

    /**
     * The drag as one finger's stroke. A stroke moves at one speed, so it's done at the speed the
     * fingers had at the end, which is what decides how far the app flings ([minFlingVelocity]
     * in px/s, below which it doesn't). If the fingers had stopped before they were lifted, it
     * ends with a [Strokes.hold] instead, so the app doesn't fling, and only how far they went
     * counts: a slow drag is done quicker than it was.
     */
    fun strokes(minFlingVelocity: Int): Strokes {
        val path = Path()
        points.forEachIndexed { i, p ->
            // Gestures can't go off the screen's top or left edge
            val x = maxOf(p.x, 0f)
            val y = maxOf(p.y, 0f)
            if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
        }
        val length = points.zipWithNext { a, b -> hypot(b.x - a.x, b.y - a.y) }.sum()
        val took = (times.last() - times.first()).coerceIn(MIN_STROKE_MS, MAX_STROKE_MS)
        val speed = endSpeed()
        if (speed < minFlingVelocity) {
            val stroke = StrokeDescription(path, 0, took.coerceAtMost(STOPPED_STROKE_MS), true)
            val end = Path().apply { moveTo(maxOf(points.last().x, 0f), maxOf(points.last().y, 0f)) }
            return Strokes(stroke, stroke.continueStroke(end, 0, HOLD_MS, false))
        }
        val duration = (length / speed * 1000).toLong().coerceIn(MIN_STROKE_MS, took)
        return Strokes(StrokeDescription(path, 0, duration, false), null)
    }

    class Strokes(val drag: StrokeDescription, val hold: StrokeDescription?) {
        fun dragGesture(): GestureDescription = GestureDescription.Builder().addStroke(drag).build()
        fun holdGesture(): GestureDescription? = hold?.let { GestureDescription.Builder().addStroke(it).build() }
    }

    /** How fast the fingers moved over the last [VELOCITY_WINDOW_MS], in px/s */
    private fun endSpeed(): Float {
        val last = points.lastIndex
        if (last < 1) return 0f
        val from = points.indices.first { times[last] - times[it] <= VELOCITY_WINDOW_MS }.coerceAtMost(last - 1)
        val dt = times[last] - times[from]
        if (dt <= 0) return 0f
        return hypot(points[last].x - points[from].x, points[last].y - points[from].y) / dt * 1000
    }

    private companion object {
        const val MIN_STROKE_MS = 30L
        const val STOPPED_STROKE_MS = 250L
        /** Leaves room for the hold within the longest gesture Android dispatches */
        val MAX_STROKE_MS = GestureDescription.getMaxGestureDuration() - 1000

        /** Apps estimate the speed a finger is lifted at from roughly its last 100 ms */
        const val VELOCITY_WINDOW_MS = 80L

        /** Long enough that apps see the finger stopped (Android's VelocityTracker takes 40 ms without moving as stopped) */
        const val HOLD_MS = 120L
    }
}
