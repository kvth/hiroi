package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.dictionary.DictionaryDb
import io.github.kvth.hiroi.dictionary.HiroiCollection
import io.github.kvth.hiroi.share.ZipStart
import java.io.File

/** Dictionaries in and out of the Dictionaries page: Yomitan zips, and Hiroi's collection (all of them in one file, as the phone exports it) */
object DictionaryImport {
    /** Imports [file], a Yomitan dictionary or a collection (told by its first entry); what was done, to show */
    fun import(file: File, onProgress: (DictionaryDb.Progress) -> Unit): String {
        val collection = file.inputStream().buffered().use(ZipStart::firstEntry) == HiroiCollection.MANIFEST
        if (!collection) return "Imported " + Desktop.dictionaries.import(file, onProgress).title
        val size = file.length()
        val imported = file.inputStream().buffered().use { input ->
            Desktop.dictionaries.importCollection(input) { done -> onProgress(DictionaryDb.Progress(file.name, done, size)) }
        }
        return listOfNotNull(
            "Added ${imported.added.size} dictionaries from ${file.name}".takeIf { imported.added.isNotEmpty() },
            "Already here: ${imported.skipped.joinToString(", ")}".takeIf { imported.skipped.isNotEmpty() },
        ).joinToString(". ").ifEmpty { "Nothing new in ${file.name}" }
    }

    /** Writes all dictionaries, in their order and with their switches, to [file] as a collection; how many */
    fun export(file: File, onProgress: (DictionaryDb.Progress) -> Unit): Int {
        val part = File(file.path + ".part")
        val count = part.outputStream().buffered().use { out ->
            Desktop.dictionaries.exportCollection(out) { done, total -> onProgress(DictionaryDb.Progress("Exporting", done, total)) }
        }
        check(part.renameTo(file)) { "Can't write ${file.name}" }
        return count
    }
}
