package io.github.kvth.hiroi.dictionary

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

/** What a zip says it is, which tells whether its dictionary is already here */
class DictionaryIndexTest {
    @get:Rule
    val folder = TemporaryFolder()

    private fun zip(name: String, content: String): File = folder.newFile().apply {
        ZipOutputStream(outputStream()).use {
            it.putNextEntry(ZipEntry(name))
            it.write(content.toByteArray())
            it.closeEntry()
        }
    }

    @Test
    fun `title and revision`() {
        val index = DictionaryIndex.of(zip("index.json", """{"title":"大辞泉","revision":"2.1","format":3}"""))!!
        assertEquals("大辞泉", index.title)
        assertEquals("2.1", index.revision)
    }

    @Test
    fun `a byte order mark is skipped`() {
        assertEquals("A", DictionaryIndex.of(zip("index.json", "﻿{\"title\":\"A\"}"))!!.title)
    }

    @Test
    fun `none without an index or a title, or in what is no zip`() {
        assertNull(DictionaryIndex.of(zip("term_bank_1.json", "[]")))
        assertNull(DictionaryIndex.of(zip("index.json", """{"revision":"1"}""")))
        assertNull(DictionaryIndex.of(folder.newFile().apply { writeText("text") }))
    }
}
