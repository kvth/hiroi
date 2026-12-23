package io.github.kvth.hiroi.desktop

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ActiveAppTest {
    @Test
    fun theFocusedWindowInSwaysTree() {
        val tree = JSONObject(
            """{"type":"root","nodes":[{"type":"output","nodes":[{"type":"workspace","nodes":[
                {"type":"con","app_id":"foot","focused":false},
                {"type":"con","app_id":null,"window_properties":{"class":"Anki"},"focused":false},
                {"type":"con","app_id":"org.mozilla.firefox","focused":true}
            ],"floating_nodes":[]}]}]}""",
        )
        assertEquals("org.mozilla.firefox", ActiveApp.focusedInSway(tree))
        val x11 = JSONObject("""{"nodes":[{"app_id":null,"window_properties":{"class":"Anki"},"focused":true}]}""")
        assertEquals("Anki", ActiveApp.focusedInSway(x11))
        assertNull(ActiveApp.focusedInSway(JSONObject("""{"nodes":[{"type":"workspace","focused":true,"nodes":[]}]}""")))
    }

    @Test
    fun hyprlandsAndX11sClass() {
        assertEquals("firefox", ActiveApp.classInHyprland("""{"class":"firefox","initialClass":"firefox","title":"x"}"""))
        assertNull(ActiveApp.classInHyprland("{}"))
        assertEquals("firefox", ActiveApp.classInXprop("""WM_CLASS(STRING) = "Navigator", "firefox""""))
        assertEquals("xterm", ActiveApp.classInXprop("""WM_CLASS(STRING) = "xterm""""))
        assertNull(ActiveApp.classInXprop("WM_CLASS:  not found."))
    }

    @Test
    fun namesAreKeptInLowerCaseWithoutDotDesktop() {
        assertEquals("org.kde.okular", ActiveApp.clean("org.kde.okular.desktop"))
        assertEquals("anki", ActiveApp.clean(" Anki "))
    }
}
