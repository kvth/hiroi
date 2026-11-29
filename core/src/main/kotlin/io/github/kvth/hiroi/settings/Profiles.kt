package io.github.kvth.hiroi.settings

import org.json.JSONArray
import org.json.JSONObject

/** A profile: a set of Hiroi's settings of its own, as Yomitan's; [apps] are the packages it's used for. */
data class Profile(val id: Int, val name: String, val apps: Set<String> = emptySet())

/**
 * Settings profiles, as Yomitan's: each has its own copy of every settings file
 * ([SettingsBackup.FILES]: Anki, audio, marks, translation, sharing, results) and its own order
 * and switches of the dictionaries, which are shared. Lookups use the [default] one, or the one
 * an app is listed in, as Yomitan's profile conditions choose one by the page's address; the
 * settings pages show the one being [edited].
 *
 * Profile 0 has the settings files' own names, so the settings from before there were profiles
 * are its; the others' have their id after them ([file]). Ids aren't used again.
 */
class Profiles(private val prefs: KeyValueStore) {

    /** The profiles, in the order they were added; read for every settings file opened, so parsed once per change */
    fun list(): List<Profile> {
        val json = prefs.getString(KEY_LIST, null) ?: return listOf(Profile(0, DEFAULT_NAME))
        parsed?.let { (of, list) -> if (of == json) return list }
        val array = runCatching { JSONArray(json) }.getOrNull() ?: return listOf(Profile(0, DEFAULT_NAME))
        return List(array.length()) { array.getJSONObject(it) }.map { o ->
            val apps = o.optJSONArray("apps")
            Profile(o.getInt("id"), o.getString("name"), if (apps == null) emptySet() else List(apps.length()) { apps.getString(it) }.toSet())
        }.ifEmpty { listOf(Profile(0, DEFAULT_NAME)) }.also { parsed = json to it }
    }

    private fun save(list: List<Profile>) {
        val json = JSONArray(list.map { p -> JSONObject().put("id", p.id).put("name", p.name).put("apps", JSONArray(p.apps.sorted())) })
        prefs.edit().putString(KEY_LIST, json.toString()).apply()
    }

    fun get(id: Int): Profile? = list().firstOrNull { it.id == id }

    /** The profile lookups use, unless the app they're in is listed in another's [Profile.apps] */
    var default: Int
        get() = prefs.getInt(KEY_DEFAULT, 0).takeIf { id -> list().any { it.id == id } } ?: list().first().id
        set(value) = prefs.edit().putInt(KEY_DEFAULT, value).apply()

    /** The profile the settings pages show, as Yomitan's "Configuring profile" */
    var edited: Int
        get() = prefs.getInt(KEY_EDITED, 0).takeIf { id -> list().any { it.id == id } } ?: default
        set(value) = prefs.edit().putInt(KEY_EDITED, value).apply()

    /** The profile for a lookup in app [app] (a package name): the first one listing it, else the [default] one */
    fun forApp(app: String?): Int = app?.let { a -> list().firstOrNull { a in it.apps }?.id } ?: default

    /** Adds a profile called [name]; its settings are copied by the caller. */
    fun add(name: String): Profile {
        val list = list()
        val id = maxOf(prefs.getInt(KEY_NEXT, 1), (list.maxOfOrNull { it.id } ?: 0) + 1)
        prefs.edit().putInt(KEY_NEXT, id + 1).apply()
        return Profile(id, uniqueName(name.trim().ifEmpty { DEFAULT_NAME }, list)).also { save(list + it) }
    }

    fun rename(id: Int, name: String) {
        val list = list()
        val clean = name.trim().ifEmpty { return }
        save(list.map { if (it.id == id) it.copy(name = uniqueName(clean, list.filter { p -> p.id != id })) else it })
    }

    /** Lists [apps] for profile [id]; an app is in one profile at most, so other profiles lose it. */
    fun setApps(id: Int, apps: Set<String>) =
        save(list().map { if (it.id == id) it.copy(apps = apps) else it.copy(apps = it.apps - apps) })

    /** Removes profile [id], unless it's the only one; its settings files are cleared by the caller. Returns whether it was removed. */
    fun remove(id: Int): Boolean {
        val list = list()
        if (list.size < 2 || list.none { it.id == id }) return false
        val rest = list.filter { it.id != id }
        save(rest)
        if (prefs.getInt(KEY_DEFAULT, 0) == id) default = rest.first().id
        if (prefs.getInt(KEY_EDITED, 0) == id) edited = default
        return true
    }

    /** Puts [profiles] in place of all profiles, the first the default one and the one edited; ids are taken as they are. */
    fun replaceAll(profiles: List<Profile>) {
        require(profiles.isNotEmpty())
        save(profiles)
        prefs.edit().putInt(KEY_NEXT, maxOf(prefs.getInt(KEY_NEXT, 1), profiles.maxOf { it.id } + 1)).apply()
        default = profiles.first().id
        edited = profiles.first().id
    }

    /** A free id for [replaceAll], counting from the ones given out before */
    fun newId(taken: Collection<Int> = emptyList()): Int {
        val id = maxOf(prefs.getInt(KEY_NEXT, 1), (list().map { it.id } + taken).max() + 1)
        prefs.edit().putInt(KEY_NEXT, id + 1).apply()
        return id
    }

    companion object {
        /** The settings file profiles are kept in; it isn't a profile's own */
        const val PREFS = "profiles"
        const val DEFAULT_NAME = "Default"

        private const val KEY_LIST = "list"
        private const val KEY_DEFAULT = "default"
        private const val KEY_EDITED = "edited"
        private const val KEY_NEXT = "next_id"

        /** The list last parsed, and the JSON it's from */
        @Volatile
        private var parsed: Pair<String, List<Profile>>? = null

        /** The name of settings file [name] of profile [id]: profile 0's is the file's own name */
        fun file(name: String, id: Int): String = if (id == 0) name else "$name.profile$id"

        /** [name], or [name] 2, 3… if another profile has it */
        fun uniqueName(name: String, others: List<Profile>): String {
            val names = others.mapTo(HashSet()) { it.name }
            if (name !in names) return name
            return generateSequence(2) { it + 1 }.map { "$name $it" }.first { it !in names }
        }
    }
}

/**
 * The profile settings are read for: the one of the screen in front last that's still showing
 * (the overlay's, for the app it's over; the settings pages', the one edited), else the default
 * one. Each screen [use]s its profile when it's made, [Use.resume]s it each time it's in front
 * and [Use.release]s it once it's hidden.
 */
object ActiveProfile {
    private val uses = ArrayList<Use>()

    class Use internal constructor(val profile: Int) {
        /** Puts [profile] in use again, before those used since (its screen is in front again) */
        fun resume() = synchronized(uses) {
            uses.remove(this)
            uses += this
        }

        /** Stops using [profile]; settings are then read for the one used before. */
        fun release() = synchronized(uses) { uses.remove(this) }
    }

    fun use(profile: Int): Use = Use(profile).also { synchronized(uses) { uses += it } }

    /** The profile in use, or [default] if none is */
    fun current(default: () -> Int): Int = synchronized(uses) { uses.lastOrNull()?.profile } ?: default()
}
