package io.github.kvth.hiroi

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.accessibilityservice.GestureDescription.StrokeDescription
import android.graphics.Path
import android.graphics.Rect
import android.os.SystemClock
import android.view.WindowInsets
import android.view.WindowManager
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction
import android.view.accessibility.AccessibilityWindowInfo

/**
 * One finger's drag that scrolls the app that has the focus by a page: most of the height of the
 * biggest view that scrolls up and down, or of the app's window if it tells of none. The view's own
 * actions for scrolling won't do: how far they go is up to the app, a third of the screen in a
 * WebView. The finger stops before it's lifted ([hold]), so the app doesn't fling.
 */
class PageScroll private constructor(x: Float, from: Float, to: Float) {
    private val stroke = StrokeDescription(line(x, from, to), 0, DRAG_MS, true)

    val drag: GestureDescription = GestureDescription.Builder().addStroke(stroke).build()
    val hold: GestureDescription = GestureDescription.Builder()
        .addStroke(stroke.continueStroke(line(x, to, to), 0, HOLD_MS, false)).build()

    companion object {
        private const val DRAG_MS = 300L

        /** Long enough that apps see the finger stopped (Android's VelocityTracker takes 40 ms without moving as stopped) */
        private const val HOLD_MS = 120L

        /** Left out at either end: what's read last stays on the screen, and bars drawn over the view aren't touched */
        private const val MARGIN = 0.1f

        /** A view lower than this part of the window isn't what a page is */
        private const val MIN_HEIGHT = 0.3f

        /** Finding the view goes no further than this, from the outermost views in: a long web page has thousands */
        private const val SEARCH_MS = 500L

        private val DOWN = listOf(AccessibilityAction.ACTION_SCROLL_DOWN, AccessibilityAction.ACTION_PAGE_DOWN, AccessibilityAction.ACTION_SCROLL_FORWARD)
        private val UP = listOf(AccessibilityAction.ACTION_SCROLL_UP, AccessibilityAction.ACTION_PAGE_UP, AccessibilityAction.ACTION_SCROLL_BACKWARD)
        private val VERTICAL = DOWN.take(2) + UP.take(2)
        private val SIDEWAYS = listOf(
            AccessibilityAction.ACTION_SCROLL_LEFT, AccessibilityAction.ACTION_SCROLL_RIGHT,
            AccessibilityAction.ACTION_PAGE_LEFT, AccessibilityAction.ACTION_PAGE_RIGHT,
        )

        /** The drag a page [down] or up; null at the top already, where one down would reload many apps */
        fun of(service: AccessibilityService, down: Boolean): PageScroll? {
            val room = room(service)
            val root = service.rootInActiveWindow
            root?.let { app -> Rect().also(app::getBoundsInScreen).let { if (!it.isEmpty) room.intersect(it) } }
            val view = root?.let { biggestScroller(it, room) }
            if (view != null) {
                // A view has only the actions it can do now
                val actions = view.actionList
                if (!down && actions.none { it in UP } && actions.any { it in DOWN }) return null
                room.intersect(Rect().also(view::getBoundsInScreen))
            }
            val top = room.top + room.height() * MARGIN
            val bottom = room.bottom - room.height() * MARGIN
            return if (down) PageScroll(room.exactCenterX(), bottom, top) else PageScroll(room.exactCenterX(), top, bottom)
        }

        /** The screen without the system's bars, where a drag would be the system's, and the keyboard */
        private fun room(service: AccessibilityService): Rect {
            val metrics = service.getSystemService(WindowManager::class.java).currentWindowMetrics
            val bars = metrics.windowInsets.getInsetsIgnoringVisibility(WindowInsets.Type.systemBars() or WindowInsets.Type.mandatorySystemGestures())
            val room = Rect(metrics.bounds)
            room.inset(bars)
            service.windows.firstOrNull { it.type == AccessibilityWindowInfo.TYPE_INPUT_METHOD }?.let { keyboard ->
                val top = Rect().also(keyboard::getBoundsInScreen).top
                if (top > room.centerY()) room.bottom = minOf(room.bottom, top)
            }
            return room
        }

        private fun biggestScroller(root: AccessibilityNodeInfo, room: Rect): AccessibilityNodeInfo? {
            val until = SystemClock.uptimeMillis() + SEARCH_MS
            var biggest: AccessibilityNodeInfo? = null
            var size = 0L
            val views = ArrayDeque(listOf(root))
            while (views.isNotEmpty() && SystemClock.uptimeMillis() < until) {
                val view = views.removeFirst()
                if (view.isVisibleToUser && view.isScrollable && scrollsUpAndDown(view)) {
                    val box = Rect().also(view::getBoundsInScreen)
                    val high = box.intersect(room) && box.height() >= room.height() * MIN_HEIGHT
                    val area = if (high) box.width().toLong() * box.height() else 0
                    if (area > size) {
                        biggest = view
                        size = area
                    }
                }
                for (i in 0 until view.childCount) view.getChild(i)?.let(views::add)
            }
            return biggest
        }

        /** Many lists only say forward and backward, whichever way they go */
        private fun scrollsUpAndDown(view: AccessibilityNodeInfo): Boolean {
            val actions = view.actionList
            if (actions.any { it in VERTICAL }) return true
            if (actions.any { it in SIDEWAYS } || view.collectionInfo?.rowCount == 1) return false
            val name = view.className?.toString().orEmpty()
            return "Horizontal" !in name && "ViewPager" !in name
        }

        private fun line(x: Float, from: Float, to: Float) = Path().apply {
            moveTo(x, from)
            if (to != from) lineTo(x, to)
        }
    }
}
