package io.github.kvth.hiroi.settings

/**
 * Whether the overlay comes back when you switch to another app and then back to the one it was
 * open over: in every app, only in [apps], or never (switching away closes it, as Back does), and
 * for how long you may be away ([minutes]).
 */
class KeepOpenSettings(private val prefs: KeyValueStore) {
    /** [OFF], [ALL] or [APPS] */
    var mode: String
        get() = prefs.getString(KEY_MODE, null)?.takeIf { it in MODES } ?: OFF
        set(value) = prefs.edit().putString(KEY_MODE, value).apply()

    /** The apps it's on in, with [APPS] */
    var apps: Set<String>
        get() = prefs.getStringSet(KEY_APPS, null)?.toSet().orEmpty()
        set(value) = prefs.edit().putStringSet(KEY_APPS, value).apply()

    /** How long you may be away for it to come back, one of [MINUTES]; [NO_LIMIT] for as long as Hiroi stays in memory */
    var minutes: Int
        get() = prefs.getInt(KEY_MINUTES, DEFAULT_MINUTES).takeIf { it in MINUTES } ?: DEFAULT_MINUTES
        set(value) = prefs.edit().putInt(KEY_MINUTES, value).apply()

    /** Whether the overlay open over [app] comes back to it */
    fun isOnFor(app: String?): Boolean = app != null && when (mode) {
        ALL -> true
        APPS -> app in apps
        else -> false
    }

    /** How long you may be away, in milliseconds; null without a limit */
    val limitMillis: Long?
        get() = minutes.takeIf { it != NO_LIMIT }?.let { it * 60_000L }

    companion object {
        const val OFF = "off"
        const val ALL = "all"
        const val APPS = "apps"
        val MODES = listOf(OFF, ALL, APPS)

        const val NO_LIMIT = 0
        val MINUTES = listOf(1, 5, 15, 60, NO_LIMIT)
        const val DEFAULT_MINUTES = 5

        // In the overlay's settings file (LookupActivity.PREFS), so each profile has its own
        const val KEY_MODE = "keep_open"
        const val KEY_APPS = "keep_open_apps"
        const val KEY_MINUTES = "keep_open_minutes"
    }
}
