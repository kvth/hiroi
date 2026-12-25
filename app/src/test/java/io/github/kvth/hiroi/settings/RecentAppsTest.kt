package io.github.kvth.hiroi.settings

import org.junit.Assert.assertEquals
import org.junit.Test

class RecentAppsTest {
    private val recent = RecentApps(MemoryStore())

    @Test
    fun theLatestComesFirstOnce() {
        assertEquals(emptyList<String>(), recent.list())
        recent.add("com.game")
        recent.add("com.browser")
        recent.add("com.game")
        assertEquals(listOf("com.game", "com.browser"), recent.list())
    }

    @Test
    fun keepsTheLatestOnes() {
        for (i in 1..RecentApps.MAX + 5) recent.add("app$i")
        assertEquals(RecentApps.MAX, recent.list().size)
        assertEquals("app${RecentApps.MAX + 5}", recent.list().first())
        assertEquals("app6", recent.list().last())
    }
}
