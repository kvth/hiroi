package io.github.kvth.hiroi

import kotlin.math.abs

/**
 * What two fingers swiped over the overlay do in the app below ([HiroiAccessibilityService.moveAndShow]):
 * press ← or →, or scroll it a page up or down ([PageScroll])
 */
enum class AppMove {
    ARROW_LEFT, ARROW_RIGHT, PAGE_UP, PAGE_DOWN;

    /** Whether it's a key: Android lets a service press these since 13 */
    val isArrow: Boolean get() = this == ARROW_LEFT || this == ARROW_RIGHT

    companion object {
        /**
         * What fingers that went ([dx], [dy]) do: towards what a swipe brings onto the screen, so →
         * for one to the left, as a page is turned, and a page down for one up. Null for one
         * shorter than [min].
         */
        fun ofSwipe(dx: Float, dy: Float, min: Float): AppMove? = when {
            maxOf(abs(dx), abs(dy)) < min -> null
            abs(dx) >= abs(dy) -> if (dx < 0) ARROW_RIGHT else ARROW_LEFT
            else -> if (dy < 0) PAGE_DOWN else PAGE_UP
        }
    }
}
