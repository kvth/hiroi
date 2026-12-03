package io.github.kvth.hiroi.settings

import org.json.JSONArray
import org.json.JSONObject

/**
 * Hiroi's settings as one JSON file, to move them to another phone or keep a copy: every
 * settings file (see [FILES]) with its values, and the dictionaries' order and on/off switches
 * by title (the dictionaries themselves go in a collection), for each profile ([Profiles]). API
 * keys are only in it if asked for; importing a file without them keeps the keys this phone has.
 *
 * The default profile's settings are at the top, as before there were profiles; "profiles" lists
 * every profile, the default one first, each with its name and apps and the others with their
 * settings. A file without it has one profile's settings.
 *
 * Values are JSON's own: text, true/false, whole numbers (Android's int settings), lists of text
 * (string sets).
 */
object SettingsBackup {
    const val FORMAT = "hiroi-settings"
    const val VERSION = 1

    /** The settings files, by their SharedPreferences name; each profile has its own ([Profiles.file]). */
    val FILES = listOf("hiroi", "dictionaries", "audio", "translation", "share", "anki", "marks", "kanji")

    /** A dictionary's place in the order (the list's) and whether it's on */
    data class DictionaryState(val title: String, val enabled: Boolean)

    /** A profile's settings: its name, the apps it's for, its settings files and its dictionaries' order and switches */
    class ProfileSettings(
        val name: String,
        val apps: Set<String>,
        val preferences: Map<String, Map<String, Any?>>,
        val dictionaries: List<DictionaryState>,
    )

    /** A settings file read: the default profile's [preferences] and [dictionaries], and all [profiles] (none in a file of one profile's settings) */
    class Backup(
        val preferences: Map<String, Map<String, Any>>,
        val dictionaries: List<DictionaryState>,
        val includesKeys: Boolean,
        val app: String,
        val exported: String,
        val profiles: List<ProfileSettings> = emptyList(),
    )

    /** The settings file of [profiles], the default one first */
    fun toJson(profiles: List<ProfileSettings>, includeKeys: Boolean, app: String, exported: String): JSONObject {
        val default = profiles.first()
        return JSONObject()
            .put("format", FORMAT)
            .put("version", VERSION)
            .put("app", app)
            .put("exported", exported)
            .put("includesKeys", includeKeys)
            .put("preferences", filesJson(default.preferences, includeKeys))
            .put("dictionaries", dictionariesJson(default.dictionaries))
            .put("profiles", JSONArray(profiles.mapIndexed { i, profile ->
                JSONObject().put("name", profile.name).put("apps", JSONArray(profile.apps.sorted())).also {
                    if (i > 0) it.put("preferences", filesJson(profile.preferences, includeKeys)).put("dictionaries", dictionariesJson(profile.dictionaries))
                }
            }))
    }

    private fun filesJson(preferences: Map<String, Map<String, Any?>>, includeKeys: Boolean): JSONObject {
        val files = JSONObject()
        for (name in FILES) {
            val values = preferences[name] ?: continue
            val file = JSONObject()
            for ((key, value) in (if (includeKeys) values else withoutKeys(name, values)).toSortedMap()) {
                encode(value)?.let { file.put(key, it) }
            }
            files.put(name, file)
        }
        return files
    }

    private fun dictionariesJson(dictionaries: List<DictionaryState>) =
        JSONArray(dictionaries.map { JSONObject().put("title", it.title).put("enabled", it.enabled) })

    /** Reads a settings file; throws [IllegalArgumentException] for anything else. */
    fun parse(text: String): Backup {
        val json = runCatching { JSONObject(text) }.getOrElse { throw IllegalArgumentException("Not a Hiroi settings file") }
        require(json.optString("format") == FORMAT) { "Not a Hiroi settings file" }
        require(json.optInt("version") in 1..VERSION) { "Made by a newer Hiroi (settings version ${json.optInt("version")})" }
        val preferences = parseFiles(json)
        val dictionaries = parseDictionaries(json)
        val list = json.optJSONArray("profiles") ?: JSONArray()
        val profiles = List(list.length()) { list.getJSONObject(it) }.mapIndexed { i, o ->
            val apps = o.optJSONArray("apps") ?: JSONArray()
            ProfileSettings(
                o.optString("name").ifBlank { Profiles.DEFAULT_NAME },
                List(apps.length()) { apps.getString(it) }.toSet(),
                if (i == 0) preferences else parseFiles(o),
                if (i == 0) dictionaries else parseDictionaries(o),
            )
        }
        return Backup(preferences, dictionaries, json.optBoolean("includesKeys"), json.optString("app"), json.optString("exported"), profiles)
    }

    private fun parseFiles(json: JSONObject): Map<String, Map<String, Any>> {
        val files = json.optJSONObject("preferences") ?: JSONObject()
        return FILES.filter { files.has(it) }.associateWith { name ->
            val file = files.getJSONObject(name)
            file.keys().asSequence().mapNotNull { key -> decode(file.get(key))?.let { key to it } }.toMap()
        }
    }

    private fun parseDictionaries(json: JSONObject): List<DictionaryState> {
        val list = json.optJSONArray("dictionaries") ?: JSONArray()
        return List(list.length()) { list.getJSONObject(it) }.map { DictionaryState(it.getString("title"), it.optBoolean("enabled", true)) }
    }

    /** [values] of settings file [name] without API keys: AnkiConnect's, and each translation service's. */
    fun withoutKeys(name: String, values: Map<String, Any?>): Map<String, Any?> = when (name) {
        "anki" -> values - "key"
        "translation" -> values.mapValues { (key, value) -> if (key == "services" && value is String) servicesWithKeys(value) { _, _ -> "" } else value }
        else -> values
    }

    /**
     * What settings file [name] becomes when [imported] replaces [current]: the imported values,
     * except that keys the file doesn't have stay as they are here (a translation service's, if
     * the same service is here with one).
     */
    fun merged(name: String, imported: Map<String, Any>, current: Map<String, Any?>): Map<String, Any> = when (name) {
        "anki" -> {
            val key = current["key"]
            if (imported["key"].let { it == null || it == "" } && key is String && key.isNotEmpty()) imported + ("key" to key) else imported
        }
        "translation" -> {
            val here = (current["services"] as? String)?.let(::services).orEmpty()
            imported.mapValues { (key, value) ->
                if (key != "services" || value !is String) value
                else servicesWithKeys(value) { service, ownKey ->
                    ownKey.ifEmpty { here.firstOrNull { it.optString("type") == service.optString("type") && it.optString("url") == service.optString("url") }?.optString("key").orEmpty() }
                }
            }
        }
        else -> imported
    }

    private fun services(json: String): List<JSONObject> =
        runCatching { JSONArray(json).let { a -> List(a.length()) { a.getJSONObject(it) } } }.getOrDefault(emptyList())

    /** The services list [json] with each service's key replaced by [key] (given the service and its key). */
    private fun servicesWithKeys(json: String, key: (JSONObject, String) -> String): String {
        val list = runCatching { JSONArray(json) }.getOrNull() ?: return json
        for (i in 0 until list.length()) {
            val service = list.optJSONObject(i) ?: continue
            service.put("key", key(service, service.optString("key")))
        }
        return list.toString()
    }

    private fun encode(value: Any?): Any? = when (value) {
        is String, is Boolean, is Int, is Long -> value
        is Float -> value.toDouble()
        is Set<*> -> JSONArray(value.filterIsInstance<String>().sorted())
        else -> null
    }

    private fun decode(value: Any?): Any? = when (value) {
        is String, is Boolean -> value
        is Int -> value
        is Long -> if (value in Int.MIN_VALUE..Int.MAX_VALUE) value.toInt() else value
        is Number -> value.toDouble().let { if (it % 1.0 == 0.0 && it in Int.MIN_VALUE.toDouble()..Int.MAX_VALUE.toDouble()) it.toInt() else it.toFloat() }
        is JSONArray -> List(value.length()) { value.optString(it) }.toSet()
        else -> null
    }
}
