package io.github.kvth.hiroi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What two fingers swiped over the overlay do in the app below. */
class AppMoveTest {
    @Test
    fun aSwipeGoesToWhatItBringsOntoTheScreen() {
        assertEquals(AppMove.ARROW_RIGHT, AppMove.ofSwipe(-300f, 40f, 100f))
        assertEquals(AppMove.ARROW_LEFT, AppMove.ofSwipe(300f, -40f, 100f))
        assertEquals(AppMove.PAGE_DOWN, AppMove.ofSwipe(40f, -300f, 100f))
        assertEquals(AppMove.PAGE_UP, AppMove.ofSwipe(-40f, 300f, 100f))
    }

    @Test
    fun aShortSwipeIsNone() {
        assertNull(AppMove.ofSwipe(-90f, 90f, 100f))
        assertNull(AppMove.ofSwipe(0f, 0f, 100f))
    }
}
