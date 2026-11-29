package io.github.kvth.hiroi.dictionary

import io.github.kvth.hiroi.settings.SettingsBackup.DictionaryState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class DictionaryDbTest {
    @get:Rule
    val temp = TemporaryFolder()

    private val folder by lazy { File(temp.root, "dictionaries") }
    private val list by lazy { File(temp.root, "dictionaries.json") }

    /** The profile in use, for [db] */
    private var profile = 0

    private fun db() = DictionaryDb(folder, list, { profile }) { null }

    /** A Yomitan dictionary zip with [terms] (expression to definition) */
    private fun zip(title: String, vararg terms: Pair<String, String>, styles: String? = null): File {
        val file = temp.newFile("$title.zip")
        ZipOutputStream(file.outputStream()).use { zip ->
            fun put(name: String, text: String) {
                zip.putNextEntry(ZipEntry(name))
                zip.write(text.toByteArray())
                zip.closeEntry()
            }
            put("index.json", """{"title":"$title","revision":"1","format":3}""")
            put("term_bank_1.json", terms.joinToString(",", "[", "]") { (expression, definition) -> """["$expression","","","",0,["$definition"],0,""]""" })
            if (styles != null) put("styles.css", styles)
        }
        return file
    }

    private fun DictionaryDb.titles() = dictionaries().map { it.title }

    @Test
    fun keepsTheListInItsFile() {
        val db = db()
        val a = db.import(zip("A", "犬" to "dog", styles = ".a{}")) {}
        val b = db.import(zip("B", "猫" to "cat")) {}
        db.import(zip("C", "鳥" to "bird")) {}
        db.moveTo(b.id, 0)
        db.setEnabled(a.id, false)

        // As another start of the app reads it
        val again = db()
        assertEquals(listOf("B", "A", "C"), again.titles())
        assertEquals(listOf("B", "C"), again.enabledDictionaries().map { it.title })
        assertEquals(mapOf("A" to ".a{}"), again.styles())
        assertTrue(again.summary(a.id)!!.contains("\"title\":\"A\""))
        assertEquals(1, again.dictionaries().first { it.title == "A" }.terms)
        assertEquals(listOf("cat"), again.findTerms(listOf("猫")).let(again::withGlossaries).map { it.glossary.removeSurrounding("[\"", "\"]") })
        // A dictionary that's off isn't searched
        assertTrue(again.findTerms(listOf("犬")).isEmpty())
    }

    @Test
    fun deletesADictionaryAndItsFile() {
        val db = db()
        val a = db.import(zip("A", "犬" to "dog")) {}
        db.import(zip("B", "猫" to "cat")) {}
        assertEquals(2, folder.list()!!.size)
        db.delete(a.id)
        assertEquals(listOf("B"), db().titles())
        assertEquals(1, folder.list()!!.size)
    }

    @Test
    fun anUpdateTakesTheOldOnesPlaceAndSwitch() {
        val db = db()
        db.import(zip("A", "犬" to "dog")) {}
        val old = db.import(zip("Jitendex 1", "猫" to "cat")) {}
        db.import(zip("C", "鳥" to "bird")) {}
        db.setEnabled(old.id, false)
        val new = db.replace(old.id, zip("Jitendex 2", "猫" to "a cat")) {}
        assertEquals(listOf("A", "Jitendex 2", "C"), db().titles())
        assertFalse(new.enabled)
        assertNull(db().dictionaries().firstOrNull { it.id == old.id })
    }

    @Test
    fun aFailedUpdateLeavesTheOldOne() {
        val db = db()
        val old = db.import(zip("A", "犬" to "dog")) {}
        val broken = temp.newFile("broken.zip").apply { writeText("not a zip") }
        assertTrue(runCatching { db.replace(old.id, broken) {} }.isFailure)
        assertEquals(listOf("A"), db().titles())
    }

    @Test
    fun aDictionaryIsImportedOnce() {
        val db = db()
        db.import(zip("A", "犬" to "dog")) {}
        assertTrue(runCatching { db.import(zip("A", "猫" to "cat")) {} }.isFailure)
        assertEquals(listOf("A"), db().titles())
    }

    @Test
    fun filesNoDictionaryHasAreDeletedOnFirstUse() {
        db().import(zip("A", "犬" to "dog")) {}
        File(folder, "left-by-an-import.hd.importing").writeText("")
        assertEquals(listOf("A"), db().titles())
        assertEquals(1, folder.list()!!.size)
    }

    @Test
    fun eachProfileHasItsOwnOrderAndSwitches() {
        val db = db()
        val a = db.import(zip("A", "犬" to "dog")) {}
        val b = db.import(zip("B", "猫" to "cat")) {}
        db.setEnabled(b.id, false)
        db.copyProfile(0, 2)
        profile = 2
        // A copy starts as the profile it's of
        assertEquals(listOf("A", "B"), db.titles())
        assertEquals(listOf("A"), db.enabledDictionaries().map { it.title })
        db.moveTo(b.id, 0)
        db.setEnabled(b.id, true)
        db.setEnabled(a.id, false)
        assertEquals(listOf("B", "A"), db().titles())
        assertEquals(listOf("cat"), db().findTerms(listOf("猫")).let(db::withGlossaries).map { it.glossary.removeSurrounding("[\"", "\"]") })
        assertTrue(db().findTerms(listOf("犬")).isEmpty())
        // Profile 0 is as it was
        profile = 0
        assertEquals(listOf("A", "B"), db().titles())
        assertEquals(listOf("A"), db().enabledDictionaries().map { it.title })
        assertTrue(db().findTerms(listOf("猫")).isEmpty())
    }

    @Test
    fun newDictionariesGoLastInEveryProfile() {
        val db = db()
        val a = db.import(zip("A", "犬" to "dog")) {}
        db.import(zip("B", "猫" to "cat")) {}
        db.copyProfile(0, 2)
        profile = 2
        db.moveTo(a.id, 1)
        db.import(zip("C", "鳥" to "bird")) {}
        assertEquals(listOf("B", "A", "C"), db().titles())
        assertTrue(db().dictionaries().all { it.enabled })
        profile = 0
        assertEquals(listOf("A", "B", "C"), db().titles())
    }

    @Test
    fun anUpdateTakesTheOldOnesPlaceAndSwitchInEveryProfile() {
        val db = db()
        db.import(zip("A", "犬" to "dog")) {}
        val old = db.import(zip("Jitendex 1", "猫" to "cat")) {}
        db.import(zip("C", "鳥" to "bird")) {}
        db.copyProfile(0, 2)
        profile = 2
        db.moveTo(old.id, 2)
        db.setEnabled(old.id, false)
        profile = 0
        db.replace(old.id, zip("Jitendex 2", "猫" to "a cat")) {}
        assertEquals(listOf("A", "Jitendex 2", "C"), db().titles())
        assertTrue(db().dictionaries().all { it.enabled })
        profile = 2
        assertEquals(listOf("A", "C", "Jitendex 2"), db().titles())
        assertFalse(db().dictionaries().last().enabled)
    }

    @Test
    fun aDeletedDictionaryLeavesNoTraceInProfiles() {
        val db = db()
        db.import(zip("A", "犬" to "dog")) {}
        val b = db.import(zip("B", "猫" to "cat")) {}
        db.copyProfile(0, 2)
        profile = 2
        db.setEnabled(b.id, false)
        db.delete(b.id)
        // Its id is given out again, to a dictionary that's on
        val c = db.import(zip("C", "鳥" to "bird")) {}
        assertEquals(b.id, c.id)
        assertTrue(db().dictionaries().all { it.enabled })
    }

    @Test
    fun aRemovedProfileForgetsItsOrder() {
        val db = db()
        val a = db.import(zip("A", "犬" to "dog")) {}
        db.import(zip("B", "猫" to "cat")) {}
        profile = 2
        db.moveTo(a.id, 1)
        assertEquals(listOf("B", "A"), db().titles())
        db.removeProfile(2)
        // A profile without an order of its own has profile 0's
        assertEquals(listOf("A", "B"), db().titles())
    }

    @Test
    fun aSettingsFilePutsTheOrderOfTheProfileItsFor() {
        val db = db()
        db.import(zip("A", "犬" to "dog")) {}
        db.import(zip("B", "猫" to "cat")) {}
        assertEquals(listOf("X"), db.applyOrder(listOf(DictionaryState("B", false), DictionaryState("X", true)), profile = 3))
        profile = 3
        assertEquals(listOf("B", "A"), db().titles())
        assertEquals(listOf("A"), db().enabledDictionaries().map { it.title })
        assertEquals(listOf("A", "B"), db().dictionaries(0).map { it.title })
    }
}
