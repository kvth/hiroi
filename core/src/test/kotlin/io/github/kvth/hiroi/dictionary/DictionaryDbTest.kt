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

    /** A Yomitan dictionary zip with [terms] (expression to definition), the [sequence] its index gives each */
    private fun zip(title: String, vararg terms: Pair<String, String>, styles: String? = null, sequence: (Int) -> Int = { 0 }): File {
        val file = temp.newFile("$title.zip")
        ZipOutputStream(file.outputStream()).use { zip ->
            fun put(name: String, text: String) {
                zip.putNextEntry(ZipEntry(name))
                zip.write(text.toByteArray())
                zip.closeEntry()
            }
            put("index.json", """{"title":"$title","revision":"1","format":3}""")
            put("term_bank_1.json", terms.withIndex().joinToString(",", "[", "]") { (i, term) -> """["${term.first}","","","",0,["${term.second}"],${sequence(i)},""]""" })
            if (styles != null) put("styles.css", styles)
        }
        return file
    }

    private fun DictionaryDb.titles() = dictionaries().map { it.title }

    /** A frequency list zip: 犬's [value], of the [mode] its index says (none if null) */
    private fun frequencyZip(title: String, value: Int, mode: String?): File {
        val file = temp.newFile("$title.zip")
        ZipOutputStream(file.outputStream()).use { zip ->
            zip.putNextEntry(ZipEntry("index.json"))
            zip.write(("""{"title":"$title","revision":"1","format":3""" + (mode?.let { ""","frequencyMode":"$it"""" } ?: "") + "}").toByteArray())
            zip.putNextEntry(ZipEntry("term_meta_bank_1.json"))
            zip.write("""[["犬","freq",$value]]""".toByteArray())
            zip.closeEntry()
        }
        return file
    }

    @Test
    fun resultsAreSortedByTheListsAverageUntilOneIsChosen() {
        val db = db()
        db.import(zip("Words", "犬" to "dog")) {}
        db.import(frequencyZip("JPDB", 100, "rank-based")) {}
        db.import(frequencyZip("Counts", 5000, "occurrence-based")) {}
        db.import(frequencyZip("BCCWJ", 300, null)) {}
        val store = io.github.kvth.hiroi.settings.MemoryStore()
        val settings = DictionarySettings(store)
        // The lists of ranks, counts left out
        assertEquals(FrequencySort(listOf("JPDB", "BCCWJ"), ascending = true, average = true), settings.frequencySort(db))
        settings.choose(db, "Counts")
        assertEquals(FrequencySort("Counts", ascending = false), settings.frequencySort(db))
        settings.choose(db, DictionarySettings.AVERAGE)
        assertTrue(settings.frequencySort(db)!!.average)
        settings.choose(db, "")
        assertNull(settings.frequencySort(db))
        // A chosen list that's removed: the average again
        settings.choose(db, "BCCWJ")
        db.delete(db.dictionaries().first { it.title == "BCCWJ" }.id)
        assertEquals(FrequencySort(listOf("JPDB"), ascending = true, average = true), settings.frequencySort(db))

        // The first list, which was chosen for you before there was an average, becomes the average, once
        val before = io.github.kvth.hiroi.settings.MemoryStore()
        DictionarySettings(before).sortDictionary = "JPDB"
        assertTrue(DictionarySettings(before).frequencySort(db)!!.average)
        DictionarySettings(before).choose(db, "JPDB")
        assertEquals(FrequencySort("JPDB", ascending = true), DictionarySettings(before).frequencySort(db))
        // Another list chosen stays chosen
        val chosen = io.github.kvth.hiroi.settings.MemoryStore()
        DictionarySettings(chosen).sortDictionary = "Counts"
        assertEquals(listOf("Counts"), DictionarySettings(chosen).frequencySort(db)!!.dictionaries)
    }

    /** A name dictionary zip, as JMnedict: its terms have tags of category "name" */
    private fun namesZip(title: String): File {
        val file = temp.newFile("$title.zip")
        ZipOutputStream(file.outputStream()).use { zip ->
            fun put(name: String, text: String) {
                zip.putNextEntry(ZipEntry(name))
                zip.write(text.toByteArray())
                zip.closeEntry()
            }
            put("index.json", """{"title":"$title","revision":"1","format":3}""")
            put("tag_bank_1.json", """[["fem","name",4,"female given name",0],["surname","name",4,"family or surname",0]]""")
            put("term_bank_1.json", """[["春","はる","fem","",0,["Haru"],0,""],["田中","たなか","surname","",0,["Tanaka"],0,""]]""")
        }
        return file
    }

    @Test
    fun theWordInShortTellsTheDictionariesLanguages() {
        val db = db()
        db.import(zip("Jitendex", "犬" to "dog")) {}
        db.import(zip("和独大辞典", "犬" to "Hund")) {}
        db.import(zip("Mine", "犬" to "chien")) {}
        db.import(zip("Notes", "犬" to "dog")) {}
        val settings = DictionarySettings(io.github.kvth.hiroi.settings.MemoryStore())
        // Wadoku by its title (its index.json doesn't say); a dictionary put in a language's tab is in that language, not in another tab
        settings.setTab("Mine", "FR", "EN")
        settings.setTab("Notes", "Mine", "EN")
        assertEquals(mapOf("Jitendex" to "en", "和独大辞典" to "de", "Mine" to "fr", "Notes" to "en"), io.github.kvth.hiroi.ResultBrief.languages(db, settings))
    }

    @Test
    fun kindsAreDetectedAndCanBeSet() {
        val db = db()
        db.import(zip("Words", "犬" to "dog")) {}
        db.import(namesZip("Personal")) {}
        db.import(zip("日本語文型辞典", "ばかりに" to "just because")) {}
        assertEquals(
            mapOf("Words" to DictionaryKind.WORDS, "Personal" to DictionaryKind.NAMES, "日本語文型辞典" to DictionaryKind.GRAMMAR),
            db.detectedKinds(),
        )

        val settings = DictionarySettings(io.github.kvth.hiroi.settings.MemoryStore())
        // A kind has its own tab, before the language's
        assertEquals(mapOf("Words" to "EN", "Personal" to "名前", "日本語文型辞典" to "文法"), settings.tabs(db))
        settings.setKind("Personal", DictionaryKind.WORDS, DictionaryKind.NAMES)
        assertEquals(DictionaryKind.WORDS, settings.kinds(db)["Personal"])
        assertEquals("EN", settings.tabs(db)["Personal"])
        // A tab chosen for it wins over its kind's
        settings.setTab("日本語文型辞典", "JJ", "文法")
        assertEquals("JJ", settings.tabs(db)["日本語文型辞典"])
        // Setting the detected kind goes back to detecting it, and a new title keeps what was set
        settings.setKind("Personal", DictionaryKind.NAMES, DictionaryKind.NAMES)
        assertEquals(emptyMap<String, String>(), settings.kindOverrides)
        settings.setKind("Words", DictionaryKind.ENCYCLOPEDIA, DictionaryKind.WORDS)
        settings.rename("Words", "Words 2")
        assertEquals(mapOf("Words 2" to "encyclopedia"), settings.kindOverrides)
    }

    @Test
    fun tellsWhichDictionariesGiveAllTermsOneSequence() {
        val db = db()
        db.import(zip("Numbered", "為る" to "to do", "擦る" to "to rub", "する" to "to do") { listOf(1157170, 1595910, 1157170)[it] }) {}
        db.import(zip("Zero", "為る" to "tun", "擦る" to "reiben")) {}
        db.import(zip("Ones", "する" to "do", "擦る" to "rub") { 1 }) {}
        db.import(zip("Single", "為る" to "to do") { 5 }) {}
        assertEquals(setOf("Zero", "Ones", "Single"), db.unnumberedDictionaries())
    }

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

    @Test
    fun aScopedViewSearchesOnlyTheDictionariesChosen() {
        val db = db()
        db.import(zip("A", "犬" to "dog", "犬小" to "small dog", "犬小屋" to "kennel")) {}
        db.import(zip("B", "犬" to "Hund", "犬小屋番" to "Hundehüttenwächter")) {}
        val b = db.scoped(setOf("B"))
        assertEquals(listOf("A", "B"), db.findTerms(listOf("犬")).map { it.dictionary })
        assertEquals(listOf("B"), b.findTerms(listOf("犬")).map { it.dictionary })
        // The limit is filled from the dictionaries chosen alone, which A's shorter words would take otherwise
        assertFalse(db.findTermsByAffix("犬小", suffix = false, limit = 2).any { it.dictionary == "B" })
        assertEquals(listOf("犬小屋番"), b.findTermsByAffix("犬小", suffix = false, limit = 2).map { it.expression })
        assertEquals(listOf("犬小屋番"), b.findTermsMatching(Wildcard("*屋*"), 10).map { it.expression })
        assertEquals(setOf("犬"), b.existingForms(listOf("犬", "犬小")))
        assertEquals(setOf("A"), db.scoped(setOf("A")).findTermsByMeaning("kennel", 10).map { it.first.dictionary }.toSet())
        assertTrue(b.findTermsByMeaning("kennel", 10).isEmpty())
        assertTrue(db.meaningSearchAvailable(setOf("B")))
        // One turned off isn't searched, chosen or not
        db.setEnabled(db.dictionaries().first { it.title == "B" }.id, false)
        assertTrue(b.findTerms(listOf("犬")).isEmpty())
    }

    @Test
    fun namesShowWhenOnlyTheyAreSearched() {
        val db = db()
        db.import(zip("Words", "春" to "spring")) {}
        db.import(namesZip("Personal")) {}
        val settings = DictionarySettings(io.github.kvth.hiroi.settings.MemoryStore())
        fun dictionaries(store: DictionaryStore) =
            Translator(store, kinds = { settings.kinds(db) }).lookUp("春", 0)?.terms.orEmpty().flatMap { it.definitions.map { d -> d.entry.dictionary } }
        // A word matches, so the name isn't shown…
        assertEquals(listOf("Words"), dictionaries(db))
        // …unless only names are searched
        assertEquals(listOf("Personal"), dictionaries(db.scoped(setOf("Personal"))))
    }
}
