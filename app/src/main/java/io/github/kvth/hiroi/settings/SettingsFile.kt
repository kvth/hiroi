package io.github.kvth.hiroi.settings

import android.content.Context
import io.github.kvth.hiroi.dictionary.RustDictionaries
import io.github.kvth.hiroi.marks.MarkSettings
import io.github.kvth.hiroi.stats.RustHistory
import java.io.InputStream
import java.io.OutputStream
import java.time.OffsetDateTime
import java.time.format.DateTimeFormatter

/**
 * Exports Hiroi's settings to a file and imports them from one: every profile's settings
 * ([SettingsBackup]), the comments written on words and the lookups and cards, in a zip
 * ([SettingsArchive]). The dictionaries' order, the comments and the lookups are the Rust core's
 * ([RustDictionaries], [RustHistory]).
 */
object SettingsFile {
    /**
     * A settings file read: the settings, and the comments (their file's JSON, null if it has
     * none) and lookups in it, with how many of each ([words])
     */
    class Read(val backup: SettingsBackup.Backup, val comments: String?, val lookups: String, val words: RustHistory.Summary) {

        /** Whether a profile's marks have a field script of their own (which runs when the marks sync) */
        val fieldScript: Boolean
            get() = (listOf(backup.preferences) + backup.profiles.map { it.preferences }).any { prefs ->
                (prefs["marks"]?.get("field_script") as? String)?.let { it.isNotBlank() && it != MarkSettings.FORMS_SCRIPT } == true
            }
    }

    /** Writes every profile's settings, the default one's first, then the comments and lookups */
    fun export(context: Context, out: OutputStream, includeKeys: Boolean) {
        val profiles = Profiles(context)
        val db = RustDictionaries.get(context)
        val list = profiles.list().sortedByDescending { it.id == profiles.default }
        val settings = list.map { profile ->
            SettingsBackup.ProfileSettings(
                profile.name,
                profile.apps,
                SettingsBackup.FILES.associateWith { name -> context.profilePreferences(name, profile.id).all },
                db.dictionaries(profile.id).map { SettingsBackup.DictionaryState(it.title, it.enabled) },
            )
        }
        val json = SettingsBackup.toJson(settings, includeKeys, version(context), OffsetDateTime.now().format(DateTimeFormatter.ISO_OFFSET_DATE_TIME))
        val contents = SettingsArchive.Contents(json.toString(2), RustHistory.comments(context), RustHistory.text(context))
        SettingsArchive.write(out, contents)
    }

    fun read(context: Context, input: InputStream): Read {
        val contents = SettingsArchive.read(input)
        val lookups = contents.lookups.orEmpty()
        return Read(SettingsBackup.parse(contents.settings), contents.comments, lookups, RustHistory.summary(context, contents.comments, lookups))
    }

    /** The comments and lookups of [read] added to those here; how many comments and lookups were new */
    fun addWords(context: Context, read: Read): Pair<Int, Int> {
        val comments = if (read.words.comments == 0) 0 else RustHistory.mergeComments(context, read.comments!!)
        val lookups = if (read.lookups.isBlank()) 0 else RustHistory.merge(context, read.lookups)
        return comments to lookups
    }

    /**
     * Replaces the settings with [backup]'s. A file with profiles replaces all of them, the
     * first being the default one; a file of one profile's settings replaces profile [edited]'s.
     * Each settings file is replaced as a whole (keys it lacks stay as they are), and so are the
     * order and switches of the dictionaries installed here that it names. Dictionaries it names
     * that aren't here are returned.
     */
    fun apply(context: Context, backup: SettingsBackup.Backup, edited: Int): List<String> {
        val profiles = Profiles(context)
        if (backup.profiles.isEmpty()) return applyTo(context, edited, edited, backup.preferences, backup.dictionaries)
        // Profiles keep their ids in order, so the first stays 0 if it was, and those left over go.
        val old = profiles.list()
        val defaultBefore = profiles.default
        val ids = backup.profiles.indices.map { i -> old.getOrNull(i)?.id ?: profiles.newId() }
        val missing = LinkedHashSet<String>()
        for ((i, imported) in backup.profiles.withIndex()) {
            val preferences = imported.preferences.mapValues { (_, values) -> values.filterValues { it != null }.mapValues { it.value!! } }
            // A new profile keeps the API keys the default one had.
            missing += applyTo(context, ids[i], if (old.getOrNull(i) != null) ids[i] else defaultBefore, preferences, imported.dictionaries)
        }
        for (gone in old.drop(backup.profiles.size)) Profiles.clear(context, gone.id)
        profiles.replaceAll(backup.profiles.mapIndexed { i, p -> Profile(ids[i], Profiles.uniqueName(p.name, backup.profiles.take(i).mapIndexed { j, q -> Profile(ids[j], q.name) }), p.apps) })
        return missing.toList()
    }

    /** Puts [preferences] and the dictionaries' order and switches [dictionaries] in profile [id]; API keys the file lacks are kept from profile [keysFrom]. */
    private fun applyTo(
        context: Context,
        id: Int,
        keysFrom: Int,
        preferences: Map<String, Map<String, Any>>,
        dictionaries: List<SettingsBackup.DictionaryState>,
    ): List<String> {
        for ((name, imported) in preferences) {
            val prefs = context.profilePreferences(name, id)
            val values = SettingsBackup.merged(name, imported, context.profilePreferences(name, keysFrom).all)
            prefs.edit().clear().putAll(values).commit()
        }
        return RustDictionaries.get(context).applyOrder(dictionaries.map { it.title to it.enabled }, id)
    }

    private fun version(context: Context): String =
        runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }.getOrNull().orEmpty()
}
