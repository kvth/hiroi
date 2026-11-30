package io.github.kvth.hiroi

import io.github.kvth.hiroi.dictionary.KanjiEntry
import io.github.kvth.hiroi.dictionary.TermGroup
import io.github.kvth.hiroi.japanese.Japanese
import io.github.kvth.hiroi.japanese.KanjiParts
import org.json.JSONObject

/** What a word's kanji cards have, in the results (the Kanji ▸ tag) and on Anki cards ({kanji-glossary}) */
object KanjiCards {
    /** How many kanji built with a kanji its card shows before the others are folded */
    const val USED_IN = 24

    /**
     * The kanji of [term]'s word that get a card, in its order: those a kanji dictionary has, and
     * the others whose [parts] are known, which get a card with just those.
     */
    fun characters(term: TermGroup, parts: KanjiParts?): List<String> {
        val inDictionaries = term.kanji.mapTo(HashSet()) { it.character }
        return term.expression.filter(Japanese::isKanji).map { it.toString() }.distinct()
            .filter { it in inDictionaries || parts?.has(it) == true }
    }

    /** What a kanji dictionary's stats say that's worth a glance, as text: strokes, grade, JLPT level, frequency, Kanken level */
    fun numbers(kanji: KanjiEntry): List<String> {
        val stats = runCatching { JSONObject(kanji.stats) }.getOrNull() ?: return emptyList()
        return listOf("strokes" to "%s strokes", "grade" to "grade %s", "jlpt" to "old JLPT %s", "freq" to "frequency %s", "漢字検定" to "Kanken %s")
            .mapNotNull { (key, format) -> stats.optString(key).takeIf { it.isNotEmpty() }?.let { format.format(it) } }
    }
}
