package io.github.kvth.hiroi.desktop

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files

/** The example dictionary in and out (the tests' own XDG folders, the build's test task) */
class DictionaryImportTest {
    @Test
    fun aYomitanZipAndACollectionAreImported() {
        val example = File(System.getProperty("hiroi.exampleDictionary"))
        assertTrue(DictionaryImport.import(example) {}.startsWith("Imported "))
        val title = Desktop.dictionaries.dictionaries().single().title

        val collection = Files.createTempDirectory("hiroi-collection").resolve("hiroi-dictionaries.zip").toFile()
        assertEquals(1, DictionaryImport.export(collection) {})
        assertEquals("Already here: $title", DictionaryImport.import(collection) {})
        Desktop.dictionaries.delete(Desktop.dictionaries.dictionaries().single().id)
        assertEquals("Added 1 dictionaries from hiroi-dictionaries.zip", DictionaryImport.import(collection) {})
        assertEquals(listOf(title), Desktop.dictionaries.dictionaries().map { it.title })
    }
}
