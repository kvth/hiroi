package io.github.kvth.hiroi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** What a finger dragged to the edge of the screen, or two swiped over the overlay, do in the app below. */
class AppMoveTest {
    @Test
    fun aSwipeGoesToWhatItBringsOntoTheScreen() {
        assertEquals(AppMove.ARROW_RIGHT, AppMove.ofSwipe(-300f, 40f))
        assertEquals(AppMove.ARROW_LEFT, AppMove.ofSwipe(300f, -40f))
        assertEquals(AppMove.PAGE_DOWN, AppMove.ofSwipe(40f, -300f))
        assertEquals(AppMove.PAGE_UP, AppMove.ofSwipe(-40f, 300f))
    }

    @Test
    fun aFingerPullsTheTabOutOnlyNearTheEdge() {
        assertEquals(0f, EdgeTab.pulled(-400f, 0f, toEdge = 300f, dp = 2f), 0f)
        assertEquals(0.5f, EdgeTab.pulled(-400f, 0f, toEdge = 144f, dp = 2f), 0.001f)
        assertEquals(1f, EdgeTab.pulled(-400f, 0f, toEdge = 64f, dp = 2f), 0f)
        // Past the edge, into the system bars
        assertEquals(1f, EdgeTab.pulled(0f, -400f, toEdge = -20f, dp = 2f), 0f)
    }

    @Test
    fun aFingerThatOnlyStartedNearTheEdgeDoesNothing() {
        assertTrue(EdgeTab.pulled(-40f, 0f, toEdge = 10f, dp = 2f) < 0.5f)
    }

    @Test
    fun twoFingersPullItOutAnywhere() {
        assertEquals(0.5f, EdgeTab.swiped(10f, 48f, dp = 2f), 0.001f)
        assertEquals(1f, EdgeTab.swiped(-96f, 0f, dp = 2f), 0f)
    }
}
