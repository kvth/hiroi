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

    @Test
    fun marksCanBeOnlyInABoxsText() {
        val settings = MarkSettings(MemoryStore(), AnkiSettings(MemoryStore()))
        assertTrue(settings.marksOnScreen("app"))
        settings.onScreen = MarkSettings.ON_SCREEN_NONE
        assertEquals(false, settings.marksOnScreen("app"))
        assertEquals(false, settings.isOffFor("app"))
        // Switched on again: as they were, never none
        assertEquals(MarkSettings.ON_SCREEN_ALL, settings.onScreenWhenOn)
        settings.onScreenWhenOn = MarkSettings.ON_SCREEN_NONE
        assertEquals(MarkSettings.ON_SCREEN_ALL, settings.onScreenWhenOn)
        settings.onScreenWhenOn = MarkSettings.ON_SCREEN_TAPPED
        assertEquals(MarkSettings.ON_SCREEN_TAPPED, settings.onScreenWhenOn)
        settings.onScreen = MarkSettings.ON_SCREEN_ALL
        settings.setOffFor("app", true)
        assertEquals(false, settings.marksOnScreen("app"))
    }

    @Test
    fun furiganaAndBracketsAreInABoxsTextByDefaultNotOnTheScreen() {
        val settings = MarkSettings(MemoryStore(), AnkiSettings(MemoryStore()))
        assertEquals(MarkSettings.FURIGANA_UNKNOWN, settings.furigana)
        assertEquals(false, settings.furiganaOnScreen)
        assertTrue(settings.furiganaInText)
        assertEquals(false, settings.wordsOnScreen)
        assertTrue(settings.wordsInText)
    }

    @Test
    fun furiganaSwitchedOffBeforeStayOffInABoxsText() {
        val store = MemoryStore()
        store.edit().putString("furigana", "off").putString("furigana_when_on", MarkSettings.FURIGANA_ALL).apply()
        val settings = MarkSettings(store, AnkiSettings(MemoryStore()))
        assertEquals(false, settings.furiganaInText)
        assertEquals(MarkSettings.FURIGANA_ALL, settings.furigana)
        // On without a mode before: the words you don't know
        val on = MarkSettings(MemoryStore().also { it.edit().putString("furigana", "off").apply() }, AnkiSettings(MemoryStore()))
        assertEquals(MarkSettings.FURIGANA_UNKNOWN, on.furigana)
        // A mode chosen before: in the box's text, as it was
        val all = MarkSettings(MemoryStore().also { it.edit().putString("furigana", MarkSettings.FURIGANA_ALL).apply() }, AnkiSettings(MemoryStore()))
        assertTrue(all.furiganaInText)
        assertEquals(MarkSettings.FURIGANA_ALL, all.furigana)
    }
}
