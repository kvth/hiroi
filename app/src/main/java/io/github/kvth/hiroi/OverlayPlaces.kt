package io.github.kvth.hiroi

import android.annotation.SuppressLint
import android.content.Context
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import kotlin.math.hypot

/**
 * Where the overlay's badge and panel were dragged to, per app (the one the overlay is over).
 * Each is kept as a fraction of the room it can move in, so it lands in the same place on a screen
 * of another size, or held the other way.
 */
class OverlayPlaces(context: Context) {
    private val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    /** The badge's place across and down, each 0 (left, top) to 1 (right, bottom); null: wherever it hides the least */
    fun badge(app: String): Pair<Float, Float>? =
        prefs.getString(BADGE + app, null)?.split(',')?.let { (x, y) -> x.toFloat() to y.toFloat() }

    fun setBadge(app: String, place: Pair<Float, Float>?) {
        prefs.edit().apply { if (place == null) remove(BADGE + app) else putString(BADGE + app, "${place.first},${place.second}") }.apply()
    }

    /** The panel's place down the screen, 0 (top) to 1 (bottom); null: away from the text being read */
    fun panel(app: String): Float? = if (prefs.contains(PANEL + app)) prefs.getFloat(PANEL + app, 1f) else null

    fun setPanel(app: String, place: Float?) {
        prefs.edit().apply { if (place == null) remove(PANEL + app) else putFloat(PANEL + app, place) }.apply()
    }

    companion object {
        private const val PREFS = "overlay_places"
        private const val BADGE = "badge:"
        private const val PANEL = "panel:"

        /**
         * The badge's place once let go at [x], [y] (pixels into the room it can move in, [width]
         * by [height]): against the nearest edge, as fractions of the room.
         */
        fun snapToEdge(x: Float, y: Float, width: Float, height: Float): Pair<Float, Float> {
            val fx = if (width > 0) (x / width).coerceIn(0f, 1f) else 0f
            val fy = if (height > 0) (y / height).coerceIn(0f, 1f) else 0f
            val distances = listOf(x, width - x, y, height - y)
            return when (distances.indexOf(distances.min())) {
                0 -> 0f to fy
                1 -> 1f to fy
                2 -> fx to 0f
                else -> fx to 1f
            }
        }

        /** The panel's place once let go [y] pixels down the room it can move in ([height]): at the top or bottom within [snap] of it. */
        fun snapToTopOrBottom(y: Float, height: Float, snap: Float): Float = when {
            height <= 0 || y <= snap -> 0f
            y >= height - snap -> 1f
            else -> y / height
        }
    }
}

/**
 * Touches that drag this view about: a tap clicks it, a long press that doesn't move long-clicks
 * it, and moving further than a tap would starts a drag, reported in pixels the finger moved on the
 * screen since it went down, then [onDrop] when it lifts.
 */
@SuppressLint("ClickableViewAccessibility")
fun View.draggable(onStart: () -> Unit, onDrag: (dx: Float, dy: Float) -> Unit, onDrop: () -> Unit) {
    val slop = ViewConfiguration.get(context).scaledTouchSlop
    var downX = 0f
    var downY = 0f
    var dragging = false
    var longPressed = false
    val longPress = Runnable {
        longPressed = true
        isPressed = false
        performLongClick()
    }
    setOnTouchListener { _, event ->
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                downX = event.rawX
                downY = event.rawY
                dragging = false
                longPressed = false
                isPressed = true
                postDelayed(longPress, ViewConfiguration.getLongPressTimeout().toLong())
            }
            MotionEvent.ACTION_MOVE -> {
                val dx = event.rawX - downX
                val dy = event.rawY - downY
                if (!dragging && !longPressed && hypot(dx, dy) > slop) {
                    dragging = true
                    removeCallbacks(longPress)
                    isPressed = false
                    onStart()
                }
                if (dragging) onDrag(dx, dy)
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                removeCallbacks(longPress)
                isPressed = false
                when {
                    dragging -> onDrop()
                    !longPressed && event.actionMasked == MotionEvent.ACTION_UP -> performClick()
                }
            }
        }
        true
    }
}
