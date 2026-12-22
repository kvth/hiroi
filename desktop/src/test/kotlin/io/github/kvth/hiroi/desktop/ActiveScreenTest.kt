package io.github.kvth.hiroi.desktop

import javafx.geometry.Rectangle2D
import org.junit.Assert.assertEquals
import org.junit.Test

class ActiveScreenTest {
    private val json = """{"outputs": [
        {"name": "DP-1", "enabled": true, "pos": {"x": 0, "y": 0}, "size": {"width": 3840, "height": 2160}, "scale": 2},
        {"name": "HDMI-1", "enabled": true, "pos": {"x": 1920, "y": 0}, "size": {"width": 1920, "height": 1080}, "scale": 1},
        {"name": "eDP-1", "enabled": false, "pos": {"x": 0, "y": 0}, "size": {"width": 1, "height": 1}, "scale": 1}
    ]}"""

    @Test
    fun kscreenDoctorsOutputsInTheDesktopsCoordinates() {
        val outputs = ActiveScreen.outputs(json)
        assertEquals(setOf("DP-1", "HDMI-1"), outputs.keys)
        assertEquals(Rectangle2D(0.0, 0.0, 1920.0, 1080.0), outputs["DP-1"])
    }

    @Test
    fun theActiveOutputIsTheJavaFxScreenInItsPlace() {
        val outputs = ActiveScreen.outputs(json)
        // JavaFX (XWayland) may see the screens in other, scaled coordinates
        val screens = listOf(Rectangle2D(0.0, 0.0, 3840.0, 2160.0), Rectangle2D(3840.0, 0.0, 3840.0, 2160.0))
        assertEquals(screens[1], ActiveScreen.pick(outputs.getValue("HDMI-1"), outputs.values.toList(), screens))
        assertEquals(screens[0], ActiveScreen.pick(outputs.getValue("DP-1"), outputs.values.toList(), screens))
    }
}
