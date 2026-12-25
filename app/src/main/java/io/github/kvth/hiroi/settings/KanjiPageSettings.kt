package io.github.kvth.hiroi.settings

import org.json.JSONArray
import org.json.JSONObject

/** The kanji page's: the tab it was left on, the grid or the list, and the names you gave radicals */
class KanjiPageSettings(private val prefs: KeyValueStore) {
    /** [JLPT], [RADICALS] or [WRITE] */
    var tab: String
        get() = prefs.getString("tab", null)?.takeIf { it in TABS } ?: JLPT
        set(value) = prefs.edit().putString("tab", value).apply()

    /** The kanji by level as a list with words, not a grid */
    var list: Boolean
        get() = prefs.getBoolean("list", false)
        set(value) = prefs.edit().putBoolean("list", value).apply()

    /** Your names for radicals ("box" for 口), to find them by, by radical */
    var nicknames: Map<String, List<String>>
        get() = prefs.getString("nicknames", null)?.let { text ->
            runCatching {
                val json = JSONObject(text)
                json.keys().asSequence().associateWith { key -> json.getJSONArray(key).let { a -> List(a.length()) { a.getString(it) } } }
            }.getOrNull()
        }.orEmpty()
        set(value) = prefs.edit().putString("nicknames", JSONObject(value.filterValues { it.isNotEmpty() }.mapValues { JSONArray(it.value) }).toString()).apply()

    companion object {
        const val JLPT = "jlpt"
        const val RADICALS = "radicals"
        const val WRITE = "write"
        val TABS = listOf(JLPT, RADICALS, WRITE)
    }
}
