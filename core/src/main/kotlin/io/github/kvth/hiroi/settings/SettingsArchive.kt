package io.github.kvth.hiroi.settings

import io.github.kvth.hiroi.share.ZipStart
import java.io.InputStream
import java.io.OutputStream
import java.util.zip.ZipEntry
import java.util.zip.ZipInputStream
import java.util.zip.ZipOutputStream

/**
 * The settings export: a zip of [SETTINGS] first (the settings, [SettingsBackup]), then
 * [COMMENTS], the comments written on words (WordComments.json), and [LOOKUPS], the lookups and
 * cards added (LookupHistory.text), which all profiles share. Its first entry says what it is.
 */
object SettingsArchive {
    const val SETTINGS = "hiroi-settings.json"
    const val COMMENTS = "comments.json"
    const val LOOKUPS = "lookups.tsv"

    /** The files' texts; a file read without comments or lookups has null for them */
    class Contents(val settings: String, val comments: String?, val lookups: String?)

    /** The name an export made on [date] (as 2026-01-31) is offered under */
    fun fileName(date: String) = "hiroi-settings-$date.zip"

    fun write(out: OutputStream, contents: Contents) {
        ZipOutputStream(out).use { zip ->
            fun entry(name: String, text: String?) {
                if (text == null) return
                zip.putNextEntry(ZipEntry(name))
                zip.write(text.toByteArray())
                zip.closeEntry()
            }
            entry(SETTINGS, contents.settings)
            entry(COMMENTS, contents.comments)
            entry(LOOKUPS, contents.lookups)
        }
    }

    /** Reads a settings export; throws [IllegalArgumentException] for anything else. */
    fun read(input: InputStream): Contents {
        val texts = HashMap<String, String>()
        ZipInputStream(input).use { zip ->
            var first = true
            while (true) {
                val entry = runCatching { zip.nextEntry }.getOrNull() ?: break
                require(!first || entry.name == SETTINGS) { NOT_SETTINGS }
                first = false
                if (entry.name in listOf(SETTINGS, COMMENTS, LOOKUPS)) texts[entry.name] = zip.readBytes().toString(Charsets.UTF_8)
            }
        }
        return Contents(texts[SETTINGS] ?: throw IllegalArgumentException(NOT_SETTINGS), texts[COMMENTS], texts[LOOKUPS])
    }

    /** Whether the zip [input] gives is a settings export; [input] is reset to where it was, and must support mark */
    fun isSettings(input: InputStream) = ZipStart.firstEntry(input) == SETTINGS

    private const val NOT_SETTINGS = "Not a Hiroi settings file"
}
