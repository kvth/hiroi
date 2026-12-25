package io.github.kvth.hiroi.settings

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.util.zip.ZipEntry
import java.util.zip.ZipInputStream
import java.util.zip.ZipOutputStream

class SettingsArchiveTest {
    private fun written(contents: SettingsArchive.Contents) = ByteArrayOutputStream().also { SettingsArchive.write(it, contents) }.toByteArray()

    @Test
    fun theSettingsComeFirstThenTheCommentsAndLookups() {
        val bytes = written(SettingsArchive.Contents("""{"format":"hiroi-settings"}""", """{"猫\tねこ":"cat"}""", "1\tL\t猫\tねこ\n"))
        val names = ZipInputStream(ByteArrayInputStream(bytes)).use { zip -> generateSequence { zip.nextEntry?.name }.toList() }
        assertEquals(listOf(SettingsArchive.SETTINGS, SettingsArchive.COMMENTS, SettingsArchive.LOOKUPS), names)
        val read = SettingsArchive.read(ByteArrayInputStream(bytes))
        assertEquals("""{"format":"hiroi-settings"}""", read.settings)
        assertEquals("""{"猫\tねこ":"cat"}""", read.comments)
        assertEquals("1\tL\t猫\tねこ\n", read.lookups)
        assertEquals("hiroi-settings-2026-01-31.zip", SettingsArchive.fileName("2026-01-31"))
    }

    @Test
    fun withoutCommentsOrLookupsTheyreNull() {
        val read = SettingsArchive.read(ByteArrayInputStream(written(SettingsArchive.Contents("{}", null, null))))
        assertNull(read.comments)
        assertNull(read.lookups)
    }

    @Test
    fun itsToldByItsFirstEntryAndOtherFilesAreRefused() {
        val settings = ByteArrayInputStream(written(SettingsArchive.Contents("{}", "{}", "")))
        assertTrue(SettingsArchive.isSettings(settings))
        // Still at the start
        assertEquals(SettingsArchive.SETTINGS, ZipInputStream(settings).nextEntry?.name)
        // A collection of dictionaries (its manifest first)
        assertFalse(SettingsArchive.isSettings(ByteArrayInputStream(zip("hiroi-dictionaries.json"))))
        assertFalse(SettingsArchive.isSettings(ByteArrayInputStream(zip("index.json", SettingsArchive.SETTINGS))))
        assertThrows(IllegalArgumentException::class.java) { SettingsArchive.read(ByteArrayInputStream(zip("index.json", SettingsArchive.SETTINGS))) }
        assertThrows(IllegalArgumentException::class.java) { SettingsArchive.read(ByteArrayInputStream("""{"format":"hiroi-settings"}""".toByteArray())) }
    }

    private fun zip(vararg names: String): ByteArray = ByteArrayOutputStream().also { out ->
        ZipOutputStream(out).use { zip ->
            for (name in names) {
                zip.putNextEntry(ZipEntry(name))
                zip.write("{}".toByteArray())
                zip.closeEntry()
            }
        }
    }.toByteArray()
}
