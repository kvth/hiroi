package io.github.kvth.hiroi.desktop

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test
import java.nio.file.Files

class JsonStoreTest {
    private val file = Files.createTempDirectory("hiroi-store").resolve("anki.json").toFile()

    @Test
    fun valuesAreKeptInTheFileAndReadAgain() {
        JsonStore(file).edit().putString("url", "http://127.0.0.1:8765").putBoolean("on", true).putInt("quality", 92).putStringSet("tags", setOf("b", "a")).apply()
        val again = JsonStore(file)
        assertEquals("http://127.0.0.1:8765", again.getString("url", null))
        assertEquals(true, again.getBoolean("on", false))
        assertEquals(92, again.getInt("quality", 0))
        assertEquals(setOf("a", "b"), again.getStringSet("tags", null))
        assertEquals("x", again.getString("missing", "x"))
    }

    @Test
    fun removingAndClearing() {
        val store = JsonStore(file)
        store.edit().putString("a", "1").putString("b", "2").apply()
        store.edit().remove("a").apply()
        assertNull(JsonStore(file).getString("a", null))
        store.edit().clear().putString("c", "3").apply()
        assertEquals(mapOf("c" to "3"), JsonStore(file).all)
    }

    @Test
    fun aBackupsValuesGoInWithTheirTypes() {
        // As SettingsBackup reads them: numbers may be longs, sets of strings
        JsonStore(file).edit().putAll(mapOf("volume" to 80L, "sources" to setOf("jpod101"), "on" to false, "skip" to listOf(1))).apply()
        val again = JsonStore(file)
        assertEquals(80, again.getInt("volume", 0))
        assertEquals(setOf("jpod101"), again.getStringSet("sources", null))
        assertEquals(false, again.getBoolean("on", true))
        assertFalse("skip" in again.all)
    }
}
