package io.github.kvth.hiroi.translation

import io.github.kvth.hiroi.settings.KeyValueStore
import org.json.JSONArray
import org.json.JSONObject

/**
 * The Translate page translates between Japanese and one other language, either way: which way
 * comes from the text typed, as DeepL's app tells the language as you type.
 */
object TranslateDirection {
    /**
     * The language [text] is in, Japanese or [other]: Japanese with kana in it, or kanji
     * without kana unless [other] is Chinese; text in neither (none yet) counts as Japanese.
     */
    fun sourceOf(text: String, other: String): String = when {
        text.any(::isKana) -> TargetLanguage.JAPANESE
        text.any(::isHan) -> if (other == "zh") other else TargetLanguage.JAPANESE
        text.any(Char::isLetter) -> other
        else -> TargetLanguage.JAPANESE
    }

    private fun isKana(c: Char) = c in 'ぁ'..'ヿ' && c != '・' || c in 'ㇰ'..'ㇿ' || c in 'ｦ'..'ﾝ'

    private fun isHan(c: Char) = c in '一'..'鿿' || c in '㐀'..'䶿' || c in '豈'..'﫿' || c == '々'
}

/**
 * What was translated on the Translate page, newest first, to go back to: kept on the phone
 * only, at most [MAX] of them, each text once.
 */
class TranslationHistory(private val prefs: KeyValueStore) {
    data class Entry(val text: String, val translation: String, val source: String, val target: String) {
        fun toJson(): JSONObject = JSONObject().put("text", text).put("translation", translation).put("source", source).put("target", target)

        companion object {
            fun fromJson(o: JSONObject) = Entry(o.getString("text"), o.getString("translation"), o.getString("source"), o.getString("target"))
        }
    }

    fun entries(): List<Entry> = prefs.getString(KEY, null)
        ?.let { runCatching { JSONArray(it).let { a -> List(a.length()) { i -> Entry.fromJson(a.getJSONObject(i)) } } }.getOrNull() }
        .orEmpty()

    /** [entry] first; it takes the place of the same text's and of [replacing]'s (the text it was typed on from) */
    fun add(entry: Entry, replacing: String? = null) =
        save(listOf(entry) + entries().filter { it.text != entry.text && it.text != replacing })

    fun remove(text: String) = save(entries().filter { it.text != text })

    fun clear() = save(emptyList())

    private fun save(entries: List<Entry>) = prefs.edit().putString(KEY, JSONArray(entries.take(MAX).map { it.toJson() }).toString()).apply()

    companion object {
        const val PREFS = "translate_history"
        const val MAX = 100
        private const val KEY = "entries"
    }
}
