package io.github.kvth.hiroi.settings

/**
 * The apps Hiroi was opened over last, the latest first, so the lists of apps to pick from (a
 * profile's, the marks') start with them. It keeps apps without a launcher icon too, such as the
 * system's notifications. All profiles share it, and it isn't part of the settings file.
 */
class RecentApps(private val prefs: KeyValueStore) {

    fun list(): List<String> = prefs.getString(KEY_LIST, null)?.split('\n')?.filter { it.isNotEmpty() } ?: emptyList()

    /** Puts [app] (a package name) first */
    fun add(app: String) {
        if (app.isBlank() || '\n' in app) return
        val list = list()
        if (list.firstOrNull() == app) return
        prefs.edit().putString(KEY_LIST, (listOf(app) + (list - app)).take(MAX).joinToString("\n")).apply()
    }

    companion object {
        /** The settings file it's kept in */
        const val PREFS = "recent_apps"

        /** How many apps it keeps */
        const val MAX = 20

        private const val KEY_LIST = "list"
    }
}
