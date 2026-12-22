package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.settings.Profile
import io.github.kvth.hiroi.settings.Profiles
import io.github.kvth.hiroi.settings.SettingsArchive
import io.github.kvth.hiroi.settings.SettingsBackup
import io.github.kvth.hiroi.stats.WordComments
import java.io.File
import java.time.OffsetDateTime
import java.time.format.DateTimeFormatter

/**
 * A settings backup from the phone (hiroi-settings-….zip, the app's Settings backup → Export)
 * taken in as the app takes it in ([SettingsBackup]): every profile's settings (Anki's card
 * format, the dictionaries' order and switches, audio, translation…), the comments and the lookups.
 * And one written here, for the phone or another computer, as the app writes it.
 */
object SettingsImport {
    /** Writes every profile's settings (the one in use first), API keys if [includeKeys], the comments and the lookups, to [file] */
    fun export(file: File, includeKeys: Boolean) {
        val profiles = Desktop.profiles
        val list = profiles.list().sortedByDescending { it.id == profiles.default }
        val settings = list.map { profile ->
            SettingsBackup.ProfileSettings(
                profile.name,
                profile.apps,
                SettingsBackup.FILES.associateWith { name -> Desktop.profileStore(name, profile.id).all },
                Desktop.dictionaries.dictionaries(profile.id).map { SettingsBackup.DictionaryState(it.title, it.enabled) },
            )
        }
        val json = SettingsBackup.toJson(settings, includeKeys, "${Desktop.version} (Linux)", OffsetDateTime.now().format(DateTimeFormatter.ISO_OFFSET_DATE_TIME))
        val part = File(file.path + ".part")
        part.outputStream().use { SettingsArchive.write(it, SettingsArchive.Contents(json.toString(2), Desktop.comments.json(), Desktop.history.text())) }
        check(part.renameTo(file)) { "Can't write ${file.name}" }
    }

    class Result(val missing: List<String>, val comments: Int, val lookups: Int, val includesKeys: Boolean, val profiles: List<String>)

    fun import(file: File): Result {
        val contents = file.inputStream().use(SettingsArchive::read)
        val backup = SettingsBackup.parse(contents.settings)
        val missing = apply(backup)
        val comments = contents.comments?.let(WordComments::parse)?.takeIf { it.isNotEmpty() }?.let { Desktop.comments.merge(it) } ?: 0
        val lookups = contents.lookups?.takeIf { it.isNotBlank() }?.let { Desktop.history.merge(it) } ?: 0
        return Result(missing, comments, lookups, backup.includesKeys, backup.profiles.map { it.name })
    }

    /**
     * A file with profiles replaces all of them, the first being the default one; one of a single
     * profile's settings replaces the default profile's. Each settings file is replaced as a whole,
     * keeping the API keys a file without them lacks. Returns the dictionaries it names that aren't here.
     */
    private fun apply(backup: SettingsBackup.Backup): List<String> {
        val profiles = Desktop.profiles
        if (backup.profiles.isEmpty()) return applyTo(profiles.default, profiles.default, backup.preferences, backup.dictionaries)
        val old = profiles.list()
        val defaultBefore = profiles.default
        val ids = mutableListOf<Int>()
        for (i in backup.profiles.indices) ids += old.getOrNull(i)?.id ?: profiles.newId(ids)
        val missing = LinkedHashSet<String>()
        for ((i, imported) in backup.profiles.withIndex()) {
            val preferences = imported.preferences.mapValues { (_, values) -> values.filterValues { it != null }.mapValues { it.value!! } }
            missing += applyTo(ids[i], if (old.getOrNull(i) != null) ids[i] else defaultBefore, preferences, imported.dictionaries)
        }
        for (gone in old.drop(backup.profiles.size)) {
            for (name in SettingsBackup.FILES) Desktop.profileStore(name, gone.id).edit().clear().apply()
            Desktop.dictionaries.removeProfile(gone.id)
        }
        profiles.replaceAll(backup.profiles.mapIndexed { i, p -> Profile(ids[i], Profiles.uniqueName(p.name, backup.profiles.take(i).mapIndexed { j, q -> Profile(ids[j], q.name) }), p.apps) })
        return missing.toList()
    }

    private fun applyTo(id: Int, keysFrom: Int, preferences: Map<String, Map<String, Any>>, dictionaries: List<SettingsBackup.DictionaryState>): List<String> {
        for ((name, imported) in preferences) {
            val values = SettingsBackup.merged(name, imported, Desktop.profileStore(name, keysFrom).all)
            Desktop.profileStore(name, id).edit().clear().putAll(values).apply()
        }
        return Desktop.dictionaries.applyOrder(dictionaries, id)
    }
}
