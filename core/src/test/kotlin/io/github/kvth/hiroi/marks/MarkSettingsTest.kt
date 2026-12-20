package io.github.kvth.hiroi.marks

import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.settings.MemoryStore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class MarkSettingsTest {
    @Test
    fun syncSignatureChangesWithWhatASyncReads() {
        val rules = MarkSettings.DEFAULT_RULES
        val base = MarkSettings.syncSignature("deck:A", rules, listOf("Word"), "")
        assertEquals(base, MarkSettings.syncSignature("deck:A ", rules.map { it.copy(color = "#000000", enabled = false) }, listOf("Word"), " "))
        assertTrue(base != MarkSettings.syncSignature("deck:B", rules, listOf("Word"), ""))
        assertTrue(base != MarkSettings.syncSignature("deck:A", rules, listOf("Word"), "return [];"))
        // Searching the notes' memory too; without it, as before
        assertTrue(base != MarkSettings.syncSignature("deck:A", rules, listOf("Word"), "", memory = true))
        assertEquals(base, MarkSettings.syncSignature("deck:A", rules, listOf("Word"), "", memory = false))
    }

    @Test
    fun memoryLevelsAreOnByDefault() {
        val settings = MarkSettings(MemoryStore(), AnkiSettings(MemoryStore()))
        assertTrue(settings.memoryLevels)
        settings.memoryLevels = false
        assertEquals(false, settings.memoryLevels)
    }

    @Test
    fun marksOnScreenDefaultToEveryBoxAndKeepTheChoice() {
        val settings = MarkSettings(MemoryStore(), AnkiSettings(MemoryStore()))
        assertEquals(MarkSettings.ON_SCREEN_ALL, settings.onScreen)
        settings.onScreen = MarkSettings.ON_SCREEN_NOT_OCR
        assertEquals(MarkSettings.ON_SCREEN_NOT_OCR, settings.onScreen)
        settings.onScreen = "somewhere"
        assertEquals(MarkSettings.ON_SCREEN_ALL, settings.onScreen)
    }
}
