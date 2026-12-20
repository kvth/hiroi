package io.github.kvth.hiroi.marks

import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.settings.MemoryStore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class MarkSettingsTest {
    @Test
    fun importsAnAnkiMarkExport() {
        val file = """
            {
              "ankimark": "0.5.0",
              "baseQuery": "\"deck:kaishi\"",
              "rules": [
                { "id": "mature", "name": "Mature", "query": "prop:ivl>=21", "color": "#28C85A", "enabled": true },
                { "id": "mature", "name": "", "query": "is:new", "color": "blue", "enabled": false }
              ],
              "fields": ["Word"],
              "fieldScript": "return [];",
              "style": "underline",
              "opacity": 95,
              "conjugations": false,
              "kanaVariants": true,
              "kanaMinLen": 1,
              "enabled": true,
              "excludedHosts": ["example.com"],
              "syncMinutes": 15
            }
        """.trimIndent()
        val parsed = MarkSettings.parseImport(file)
        assertEquals("\"deck:kaishi\"", parsed.baseQuery)
        val rules = parsed.rules!!
        assertEquals(MarkRule("mature", "Mature", "prop:ivl>=21", "#28c85a", true), rules[0])
        // A repeated id gets a new one; a bad colour turns grey, a blank name gets a number.
        assertTrue(rules[1].id != "mature")
        assertEquals("Rule 2", rules[1].name)
        assertEquals("#888888", rules[1].color)
        assertEquals(false, rules[1].enabled)
        assertEquals(listOf("Word"), parsed.fields)
        assertEquals("underline", parsed.style)
        assertEquals(80, parsed.opacity)
        assertEquals(false, parsed.conjugations)
        assertEquals(1, parsed.kanaMinLen)
        assertEquals(15, parsed.syncMinutes)
        // Sites don't apply to apps.
        assertNull(parsed.excludedApps)
    }

    @Test
    fun importsTheLookedUpMarkWhichAnkiMarkDoesntHave() {
        val parsed = MarkSettings.parseImport("""{"lookedUp": false, "lookedUpMin": 50, "lookedUpColor": "#ABCDEF"}""")
        assertEquals(false, parsed.lookedUp)
        assertEquals(20, parsed.lookedUpMin)
        assertEquals("#abcdef", parsed.lookedUpColor)
        assertNull(MarkSettings.parseImport("""{"lookedUpColor": "pink", "enabled": true}""").lookedUpColor)
    }

    @Test
    fun rejectsFilesWithoutSettings() {
        assertThrows(IllegalArgumentException::class.java) { MarkSettings.parseImport("[]") }
        assertThrows(IllegalArgumentException::class.java) { MarkSettings.parseImport("{\"other\": 1}") }
        assertEquals("Rule 1 needs a \"query\" text.", assertThrows(IllegalArgumentException::class.java) {
            MarkSettings.parseImport("{\"rules\": [{\"name\": \"x\"}]}")
        }.message)
    }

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
    fun memoryLevelsAreOnByDefaultAndTravelWithTheSettings() {
        val settings = MarkSettings(MemoryStore(), AnkiSettings(MemoryStore()))
        assertTrue(settings.memoryLevels)
        settings.memoryLevels = false
        assertEquals(false, MarkSettings.parseImport(settings.export("1.0.0").toString()).memoryLevels)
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
