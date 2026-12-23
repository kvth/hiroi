package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.anki.NoteTypeStyles
import io.github.kvth.hiroi.audio.AudioSettings
import io.github.kvth.hiroi.dictionary.DictionaryDb
import io.github.kvth.hiroi.dictionary.DictionarySettings
import io.github.kvth.hiroi.settings.ActiveProfile
import io.github.kvth.hiroi.settings.KeyValueStore
import io.github.kvth.hiroi.settings.Profiles
import io.github.kvth.hiroi.settings.SettingsBackup
import io.github.kvth.hiroi.stats.LookupHistory
import io.github.kvth.hiroi.stats.WordComments
import io.github.kvth.hiroi.translation.TranslationSettings
import java.io.File
import javax.imageio.ImageIO
import javax.imageio.stream.MemoryCacheImageInputStream

/**
 * What the desktop's windows share: the settings (a [JsonStore] per group and profile, named as
 * the app's SharedPreferences files are, so a backup from the phone fits), the dictionaries, the
 * lookups and comments. An overlay uses the profile of the app it's over ([ActiveApp]), the
 * window the default one.
 */
object Desktop {
    private val stores = HashMap<String, JsonStore>()

    fun store(file: String): JsonStore = synchronized(stores) { stores.getOrPut(file) { JsonStore(File(Paths.config, "$file.json")) } }

    val profiles: Profiles get() = Profiles(store(Profiles.PREFS))

    /** The profile settings are read for: the overlay's in front (the app it's over), else the default one */
    fun activeProfile(): Int = ActiveProfile.current { profiles.default }

    /** Settings group [name] of [profile], as the app's Context.preferences */
    fun preferences(name: String, profile: Int = activeProfile()): KeyValueStore = profileStore(name, profile)

    fun profileStore(name: String, profile: Int = activeProfile()): JsonStore =
        store(if (name in SettingsBackup.FILES) Profiles.file(name, profile) else name)

    val dictionaries: DictionaryDb by lazy {
        DictionaryDb(File(Paths.data, "dictionaries"), File(Paths.data, "dictionaries.json"), ::activeProfile, ::rasterSize)
    }

    val history: LookupHistory by lazy { LookupHistory(File(Paths.data, "lookups.tsv")) }

    val comments: WordComments by lazy { WordComments(File(Paths.data, "comments.json")) }

    val noteTypeStyles: NoteTypeStyles by lazy { NoteTypeStyles(File(Paths.data, "note-type-styles.json")) }

    fun anki() = AnkiSettings(preferences("anki"))

    fun dictionarySettings() = DictionarySettings(preferences("dictionaries"))

    fun audio() = AudioSettings(preferences("audio"))

    fun translation() = TranslationSettings(preferences("translation"))

    /** The desktop's own settings: how screenshots are taken */
    val desktop: JsonStore get() = store("desktop")

    val version: String by lazy {
        Desktop::class.java.getResourceAsStream("version.txt")?.use { it.readBytes().decodeToString().trim() } ?: "?"
    }

    /** A PNG's, JPEG's… width and height, from its header */
    private fun rasterSize(bytes: ByteArray): Pair<Int, Int>? = runCatching {
        MemoryCacheImageInputStream(bytes.inputStream()).use { input ->
            val reader = ImageIO.getImageReaders(input).asSequence().firstOrNull() ?: return null
            try {
                reader.input = input
                reader.getWidth(0) to reader.getHeight(0)
            } finally {
                reader.dispose()
            }
        }
    }.getOrNull()
}
