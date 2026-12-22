package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.anki.CardFormat
import io.github.kvth.hiroi.settings.SettingsArchive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.file.Files

/** A backup written here and read again, as the phone reads it (the tests' own XDG folders, the build's test task) */
class SettingsImportTest {
    @Test
    fun aBackupComesBackAsItWas() {
        val file = Files.createTempDirectory("hiroi-backup").resolve("hiroi-settings.zip").toFile()
        val anki = Desktop.anki()
        anki.url = "http://127.0.0.1:8765"
        anki.apiKey = "secret"
        anki.cardFormat = CardFormat(deck = "Japanese", model = "Hiroi", fields = mapOf("Word" to "{expression}"))
        Desktop.comments.set("猫", "ねこ", "a cat")
        SettingsImport.export(file, includeKeys = false)
        assertTrue(file.inputStream().buffered().use(SettingsArchive::isSettings))

        anki.cardFormat = CardFormat(deck = "Other")
        val result = SettingsImport.import(file)
        assertEquals("Japanese", Desktop.anki().cardFormat.deck)
        assertEquals(mapOf("Word" to "{expression}"), Desktop.anki().cardFormat.fields)
        // Without keys in the file, the one here stays
        assertEquals(false, result.includesKeys)
        assertEquals("secret", Desktop.anki().apiKey)
        assertEquals("a cat", Desktop.comments.get("猫", "ねこ"))
    }
}
