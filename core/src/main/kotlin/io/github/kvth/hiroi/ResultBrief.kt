package io.github.kvth.hiroi

import io.github.kvth.hiroi.dictionary.DictionaryDb
import io.github.kvth.hiroi.dictionary.DictionarySettings
import io.github.kvth.hiroi.dictionary.FrequencySort
import io.github.kvth.hiroi.dictionary.LookupResult
import io.github.kvth.hiroi.dictionary.Meanings
import io.github.kvth.hiroi.dictionary.ResultTabs
import io.github.kvth.hiroi.dictionary.TermGroup
import io.github.kvth.hiroi.dictionary.Yomitan
import io.github.kvth.hiroi.japanese.Japanese

/**
 * A lookup's first result in a line or two, for the panel while a finger slides over the text:
 * its [headword], its [reading] (empty when it's the headword's own, or none), and its first
 * [meanings] in each language ([meaningsOf]), or of its kanji when only kanji were found; its
 * frequency [rank], if a list ranks it.
 */
data class ResultBrief(val headword: String, val reading: String, val meanings: List<Meaning>, val rank: Int? = null) {
    /**
     * A line of meanings: the first glosses of the first entry in a [language] (its code: en, de),
     * null where it isn't known or doesn't need saying (definitions in Japanese, a kanji's)
     */
    data class Meaning(val text: String, val language: String? = null) {
        /**
         * What goes before the line: nothing for English, the language's [flag] (🇩🇪) if it has
         * one ([ResultTabs.flag]), else its code (DE)
         */
        fun label(flag: Boolean): String? {
            val code = language?.takeUnless { it == "en" }?.uppercase() ?: return null
            return if (flag) ResultTabs.flag(code)?.emoji ?: code else code
        }
    }

    companion object {
        /** How many glosses a line of meanings lists */
        const val GLOSSES = 3

        /**
         * [occurrenceBased]: the frequency lists that count occurrences, which aren't ranks;
         * [languages]: the dictionaries' languages ([languages]), for [meaningsOf]
         */
        fun of(result: LookupResult, occurrenceBased: Set<String> = emptySet(), languages: Map<String, String> = emptyMap()): ResultBrief? {
            result.terms.firstOrNull()?.let { term ->
                return ResultBrief(term.expression, term.reading.takeIf { it != term.expression }.orEmpty(), meaningsOf(term, languages), rank(term, occurrenceBased))
            }
            val kanji = result.kanji.firstOrNull() ?: return null
            val readings = (kanji.onyomi.split(' ') + kanji.kunyomi.split(' ')).filter { it.isNotBlank() }
            val meanings = kanji.meanings.take(GLOSSES).joinToString("; ")
            return ResultBrief(kanji.character, readings.joinToString("、"), listOfNotNull(Meaning(meanings).takeIf { meanings.isNotEmpty() }))
        }

        /**
         * Each term dictionary's language by title, for [meaningsOf]: that of the language's tab it
         * was put in ([DictionarySettings.tabOverrides]: DE, 国語), else of its tab by language
         * ([DictionaryDb.languageTabs]); ja for 国語
         */
        fun languages(db: DictionaryDb, settings: DictionarySettings): Map<String, String> {
            fun language(tab: String) = if (tab == ResultTabs.JAPANESE) "ja" else tab.takeIf { it.length in 2..3 && it.all { c -> c in 'A'..'Z' } }?.lowercase()
            val chosen = settings.tabOverrides
            return db.languageTabs().mapValues { (title, tab) -> chosen[title]?.let(::language) ?: language(tab) ?: "en" }
        }

        /**
         * [term]'s meanings in short: a line for each language its entries are in (English and
         * German), in the dictionaries' order, with the first glosses of its first entry with any
         * in that language. Japanese definitions only if there are no others, being long. A
         * dictionary not in [languages] counts as English.
         */
        fun meaningsOf(term: TermGroup, languages: Map<String, String>): List<Meaning> {
            val first = LinkedHashMap<String, List<String>>()
            for (entry in term.entries) {
                val language = languages[entry.dictionary] ?: "en"
                if (language in first) continue
                Meanings.glosses(entry.glossary).takeIf { it.isNotEmpty() }?.let { first[language] = it }
            }
            fun line(glosses: List<String>, language: String?) = Meaning(glosses.take(GLOSSES).joinToString("; "), language)
            return first.filterKeys { it != "ja" }.map { (language, glosses) -> line(glosses, language) }
                .ifEmpty { listOfNotNull(first["ja"]?.let { line(it, null) }) }
        }

        /**
         * The word's rank: its lowest in each list of ranks, or with several lists their harmonic
         * mean, as the results' average rank tag has it; null if no list ranks it. Found from text
         * with kanji, its spelling's ranks only, not those in kana (㋕), as results are sorted
         * ([FrequencySort.written]).
         */
        private fun rank(term: TermGroup, occurrenceBased: Set<String>): Int? {
            val written = FrequencySort.written(term.source) && term.expression.any(Japanese::isKanji)
            val ranks = term.meta.filter { it.expression == term.expression && it.dictionary !in occurrenceBased }
                .groupBy { it.dictionary }.values
                .mapNotNull { metas ->
                    metas.mapNotNull { Yomitan.frequency(it, term.reading)?.takeUnless { f -> written && f.inKana }?.value?.takeIf { v -> v > 0 } }.minOrNull()
                }
            return when (ranks.size) {
                0 -> null
                1 -> ranks.single()
                else -> Yomitan.harmonicMean(ranks)
            }
        }
    }
}
