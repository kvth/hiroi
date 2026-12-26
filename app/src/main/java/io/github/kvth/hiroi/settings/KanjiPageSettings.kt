package io.github.kvth.hiroi.settings

import org.json.JSONArray
import org.json.JSONObject

/** The kanji page's: the tab it was left on, the grid or the list, the names you gave radicals, and how handwriting is recognized */
class KanjiPageSettings(private val prefs: KeyValueStore) {
    /** [JLPT], [RADICALS] or [WRITE] */
    var tab: String
        get() = prefs.getString("tab", null)?.takeIf { it in TABS } ?: JLPT
        set(value) = prefs.edit().putString("tab", value).apply()

    /** The kanji by level as a list with words, not a grid */
    var list: Boolean
        get() = prefs.getBoolean("list", false)
        set(value) = prefs.edit().putBoolean("list", value).apply()

    /** What recognizes the kanji written on the Write tab: [ML_KIT], [STROKES] or [OCR] */
    var handwriting: String
        get() = prefs.getString("handwriting", null)?.takeIf { it in RECOGNIZERS } ?: ML_KIT
        set(value) = prefs.edit().putString("handwriting", value).apply()

    /** With [STROKES]: kanji written in their stroke order, each stroke the right way round, come first, and a kanji tapped says which strokes weren't */
    var strictStrokeOrder: Boolean
        get() = prefs.getBoolean("strictStrokeOrder", false)
        set(value) = prefs.edit().putBoolean("strictStrokeOrder", value).apply()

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

        /** Google's ML Kit, its model downloaded once */
        const val ML_KIT = "mlkit"

        /** The strokes compared with each kanji's in KanjiVG, in Hiroi's core */
        const val STROKES = "strokes"

        /** What's written read as a picture by the OCR's recognizer */
        const val OCR = "ocr"
        val RECOGNIZERS = listOf(ML_KIT, STROKES, OCR)
    }
}
