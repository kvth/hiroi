package io.github.kvth.hiroi.settings

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class KeepOpenSettingsTest {
    private val settings = KeepOpenSettings(MemoryStore())

    @Test
    fun offUntilTurnedOn() {
        assertEquals(KeepOpenSettings.OFF, settings.mode)
        assertFalse(settings.isOnFor("com.reader"))
    }

    @Test
    fun inEveryApp() {
        settings.mode = KeepOpenSettings.ALL
        assertTrue(settings.isOnFor("com.reader"))
        assertTrue(settings.isOnFor("com.game"))
        assertFalse(settings.isOnFor(null))
    }

    @Test
    fun onlyInTheAppsChosen() {
        settings.mode = KeepOpenSettings.APPS
        assertFalse(settings.isOnFor("com.reader"))
        settings.apps = setOf("com.reader")
        assertTrue(settings.isOnFor("com.reader"))
        assertFalse(settings.isOnFor("com.game"))
        // The apps chosen are kept while it's off, for when it's on for some again
        settings.mode = KeepOpenSettings.OFF
        assertFalse(settings.isOnFor("com.reader"))
        assertEquals(setOf("com.reader"), settings.apps)
    }

    @Test
    fun timeLimit() {
        assertEquals(KeepOpenSettings.DEFAULT_MINUTES * 60_000L, settings.limitMillis)
        settings.minutes = 15
        assertEquals(15 * 60_000L, settings.limitMillis)
        settings.minutes = KeepOpenSettings.NO_LIMIT
        assertNull(settings.limitMillis)
    }

    @Test
    fun unknownValuesAreTheDefaults() {
        val store = MemoryStore()
        store.edit().putString(KeepOpenSettings.KEY_MODE, "sometimes").putInt(KeepOpenSettings.KEY_MINUTES, 7).apply()
        val read = KeepOpenSettings(store)
        assertEquals(KeepOpenSettings.OFF, read.mode)
        assertEquals(KeepOpenSettings.DEFAULT_MINUTES, read.minutes)
    }
}
