package io.github.kvth.hiroi

import org.junit.Assert.assertEquals
import org.junit.Test

/** Where the badge and the panel go when they're let go. */
class OverlayPlacesTest {
    @Test
    fun theBadgeGoesToTheNearestEdge() {
        // Room of 1000 by 2000: near the right edge, it keeps its height
        assertEquals(1f to 0.5f, OverlayPlaces.snapToEdge(900f, 1000f, 1000f, 2000f))
        assertEquals(0f to 0.25f, OverlayPlaces.snapToEdge(50f, 500f, 1000f, 2000f))
        // Near the bottom, it keeps how far across it was
        assertEquals(0.5f to 1f, OverlayPlaces.snapToEdge(500f, 1950f, 1000f, 2000f))
        assertEquals(0.3f to 0f, OverlayPlaces.snapToEdge(300f, 20f, 1000f, 2000f))
        // Dragged past the room's edge, it stays inside
        assertEquals(1f to 1f, OverlayPlaces.snapToEdge(1200f, 2100f, 1000f, 2000f))
    }

    @Test
    fun thePanelSnapsToTheTopOrBottomOnlyNearThem() {
        assertEquals(0f, OverlayPlaces.snapToTopOrBottom(30f, 1000f, 50f), 0f)
        assertEquals(1f, OverlayPlaces.snapToTopOrBottom(960f, 1000f, 50f), 0f)
        assertEquals(0.4f, OverlayPlaces.snapToTopOrBottom(400f, 1000f, 50f), 0f)
        // Filling the room, it has nowhere to go
        assertEquals(0f, OverlayPlaces.snapToTopOrBottom(0f, 0f, 50f), 0f)
    }
}
