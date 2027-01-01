package io.github.kvth.hiroi.settings

import org.json.JSONArray
import org.json.JSONObject

/** The kanji page's: the tab it was left on, the levels the kanji are by, the grid or the list, the names you gave radicals, how handwriting is recognized, and what writing practice was last set to */
class KanjiPageSettings(private val prefs: KeyValueStore) {
    /** [JLPT], [RADICALS], [WRITE] or [PRACTICE] */
    var tab: String
        get() = prefs.getString("tab", null)?.takeIf { it in TABS } ?: JLPT
        set(value) = prefs.edit().putString("tab", value).apply()

    /** The kanji by Kanken level, not by JLPT level */
    var kanken: Boolean
        get() = prefs.getBoolean("kanken", false)
        set(value) = prefs.edit().putBoolean("kanken", value).apply()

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

    /** What's practised: [KANJI] or [KANA] */
    var practiceKind: String
        get() = choice("practiceKind", listOf(KANJI, KANA))
        set(value) = prefs.edit().putString("practiceKind", value).apply()

    /** Where the kanji practised come from: [FROM_DECK], [FROM_JLPT], [FROM_KANKEN], [FROM_RECENT] or [FROM_TEXT] */
    var practiceSource: String
        get() = choice("practiceSource", listOf(FROM_DECK, FROM_JLPT, FROM_KANKEN, FROM_RECENT, FROM_TEXT))
        set(value) = prefs.edit().putString("practiceSource", value).apply()

    /** With [FROM_DECK]: the marks' rules whose words' kanji are practised, by id; none for all */
    var practiceRules: Set<String>
        get() = strings("practiceRules")
        set(value) = putStrings("practiceRules", value)

    /** With [FROM_JLPT]: the level, 5 for N5 to 1 for N1 */
    var practiceLevel: Int
        get() = prefs.getInt("practiceLevel", 5).coerceIn(1, 5)
        set(value) = prefs.edit().putInt("practiceLevel", value).apply()

    /** With [FROM_KANKEN]: the level, one of [KANKEN_LEVELS] */
    var practiceKanken: String
        get() = choice("practiceKanken", KANKEN_LEVELS)
        set(value) = prefs.edit().putString("practiceKanken", value).apply()

    /** With [FROM_TEXT]: the text whose kanji are practised */
    var practiceText: String
        get() = prefs.getString("practiceText", null).orEmpty()
        set(value) = prefs.edit().putString("practiceText", value).apply()

    /** How many characters a run has: 10, 20, or 0 for all of the set */
    var practiceCount: Int
        get() = prefs.getInt("practiceCount", 10).takeIf { it in COUNTS } ?: 10
        set(value) = prefs.edit().putInt("practiceCount", value).apply()

    /** The set in a random order, not as it comes */
    var practiceShuffle: Boolean
        get() = prefs.getBoolean("practiceShuffle", false)
        set(value) = prefs.edit().putBoolean("practiceShuffle", value).apply()

    /** How much help writing gets: [TRACE], [GUIDED] or [RECALL] */
    var practiceLevelOfHelp: String
        get() = choice("practiceHelp", listOf(GUIDED, TRACE, RECALL))
        set(value) = prefs.edit().putString("practiceHelp", value).apply()

    /** What a kanji's cue shows: [CUE_BOTH] (its meanings and the commonest words with it, it left out), [CUE_WORD] (a word with it left out) or [CUE_KANJI] (its meanings and readings) */
    var practiceCue: String
        get() = choice("practiceCue", listOf(CUE_BOTH, CUE_WORD, CUE_KANJI))
        set(value) = prefs.edit().putString("practiceCue", value).apply()

    /** Which kana are practised: [HIRAGANA], [KATAKANA] or [BOTH] */
    var kanaScript: String
        get() = choice("kanaScript", listOf(HIRAGANA, KATAKANA, BOTH))
        set(value) = prefs.edit().putString("kanaScript", value).apply()

    /** The kana table's rows practised, by id ("a", "ka", "ga", "small", "alike"); none for the plain ones */
    var kanaRows: Set<String>
        get() = strings("kanaRows")
        set(value) = putStrings("kanaRows", value)

    /** What a kana's cue shows: [CUE_ROMAJI], [CUE_OTHER] (it in the other script) or [CUE_SOUND] (only said) */
    var kanaCue: String
        get() = choice("kanaCue", listOf(CUE_ROMAJI, CUE_OTHER, CUE_SOUND))
        set(value) = prefs.edit().putString("kanaCue", value).apply()

    private fun choice(key: String, values: List<String>): String = prefs.getString(key, null)?.takeIf { it in values } ?: values[0]

    private fun strings(key: String): Set<String> =
        prefs.getString(key, null)?.let { text -> runCatching { JSONArray(text).let { a -> List(a.length()) { a.getString(it) }.toSet() } }.getOrNull() }.orEmpty()

    private fun putStrings(key: String, value: Set<String>) = prefs.edit().putString(key, JSONArray(value.toList()).toString()).apply()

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
        const val PRACTICE = "practice"
        val TABS = listOf(JLPT, RADICALS, WRITE, PRACTICE)

        const val KANJI = "kanji"
        const val KANA = "kana"
        const val FROM_DECK = "deck"
        const val FROM_JLPT = "jlpt"
        const val FROM_KANKEN = "kanken"
        const val FROM_RECENT = "recent"
        const val FROM_TEXT = "text"
        val KANKEN_LEVELS = listOf("10", "9", "8", "7", "6", "5", "4", "3", "pre-2", "2", "pre-1", "1")
        val COUNTS = listOf(10, 20, 0)
        const val TRACE = "trace"
        const val GUIDED = "guided"
        const val RECALL = "recall"
        const val CUE_BOTH = "both"
        const val CUE_WORD = "word"
        const val CUE_KANJI = "kanji"
        const val HIRAGANA = "hiragana"
        const val KATAKANA = "katakana"
        const val BOTH = "both"
        const val CUE_ROMAJI = "romaji"
        const val CUE_OTHER = "other"
        const val CUE_SOUND = "sound"

        /** Google's ML Kit, its model downloaded once */
        const val ML_KIT = "mlkit"

        /** The strokes compared with each kanji's in KanjiVG, in Hiroi's core */
        const val STROKES = "strokes"

        /** What's written read as a picture by the OCR's recognizer */
        const val OCR = "ocr"
        val RECOGNIZERS = listOf(ML_KIT, STROKES, OCR)
    }
}
