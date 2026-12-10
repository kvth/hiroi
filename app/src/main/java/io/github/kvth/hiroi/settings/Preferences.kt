package io.github.kvth.hiroi.settings

import android.content.Context
import android.content.SharedPreferences
import io.github.kvth.hiroi.translation.TranslationHistory

/** The settings group [name] of [profile] (the one in use by default), kept in its SharedPreferences file ([Profiles.file]) */
fun Context.preferences(name: String, profile: Int = activeProfile()): KeyValueStore = PreferencesStore(profilePreferences(name, profile))

/**
 * Settings file [name] of [profile] (the one in use by default). Files that aren't a profile's
 * ([SettingsBackup.FILES] has those that are), such as the updates found for the dictionaries,
 * which all profiles share, are kept once.
 */
fun Context.profilePreferences(name: String, profile: Int = activeProfile()): SharedPreferences =
    getSharedPreferences(if (name in SettingsBackup.FILES) Profiles.file(name, profile) else name, Context.MODE_PRIVATE)

/** The settings profiles, kept in a settings file of their own */
fun Profiles(context: Context) = Profiles(PreferencesStore(context.getSharedPreferences(Profiles.PREFS, Context.MODE_PRIVATE)))

/** The apps Hiroi was opened over last, kept in a settings file of their own */
fun RecentApps(context: Context) = RecentApps(PreferencesStore(context.getSharedPreferences(RecentApps.PREFS, Context.MODE_PRIVATE)))

/** The searches made on the search page, kept in a settings file of their own */
fun SearchHistory(context: Context) = SearchHistory(PreferencesStore(context.getSharedPreferences(SearchHistory.PREFS, Context.MODE_PRIVATE)))

/** What was translated on the Translate page, kept in a settings file of its own */
fun TranslationHistory(context: Context) = TranslationHistory(PreferencesStore(context.getSharedPreferences(TranslationHistory.PREFS, Context.MODE_PRIVATE)))

/** The profile settings are read for now: the overlay's, the settings pages', else the default one ([ActiveProfile]) */
fun Context.activeProfile(): Int = ActiveProfile.current { Profiles(this).default }

/** Puts [values] (as SharedPreferences' all gives them) in this editor */
fun SharedPreferences.Editor.putAll(values: Map<String, Any?>): SharedPreferences.Editor = apply {
    for ((key, value) in values) {
        when (value) {
            is String -> putString(key, value)
            is Boolean -> putBoolean(key, value)
            is Int -> putInt(key, value)
            is Long -> putLong(key, value)
            is Float -> putFloat(key, value)
            is Set<*> -> putStringSet(key, value.filterIsInstance<String>().toSet())
        }
    }
}

private class PreferencesStore(private val prefs: SharedPreferences) : KeyValueStore {
    override fun getString(key: String, default: String?): String? = prefs.getString(key, default)

    override fun getStringSet(key: String, default: Set<String>?): Set<String>? = prefs.getStringSet(key, default)

    override fun getBoolean(key: String, default: Boolean) = prefs.getBoolean(key, default)

    override fun getInt(key: String, default: Int) = prefs.getInt(key, default)

    override fun edit(): KeyValueStore.Editor = Editor(prefs.edit())

    private class Editor(private val editor: SharedPreferences.Editor) : KeyValueStore.Editor {
        override fun putString(key: String, value: String?): KeyValueStore.Editor = also { editor.putString(key, value) }

        override fun putStringSet(key: String, value: Set<String>?): KeyValueStore.Editor = also { editor.putStringSet(key, value) }

        override fun putBoolean(key: String, value: Boolean): KeyValueStore.Editor = also { editor.putBoolean(key, value) }

        override fun putInt(key: String, value: Int): KeyValueStore.Editor = also { editor.putInt(key, value) }

        override fun remove(key: String): KeyValueStore.Editor = also { editor.remove(key) }

        override fun apply() = editor.apply()
    }
}
