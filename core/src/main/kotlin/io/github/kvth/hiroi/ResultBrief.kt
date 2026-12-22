package io.github.kvth.hiroi

import io.github.kvth.hiroi.dictionary.FrequencySort
import io.github.kvth.hiroi.dictionary.LookupResult
import io.github.kvth.hiroi.dictionary.Meanings
import io.github.kvth.hiroi.dictionary.TermGroup
import io.github.kvth.hiroi.dictionary.Yomitan
import io.github.kvth.hiroi.japanese.Japanese

/**
 * A lookup's first result in a line or two, for the panel while a finger slides over the text:
 * its [headword], its [reading] (empty when it's the headword's own, or none), and the first
 * [meaning]s of its first entry with any, or of its kanji when only kanji were found; its
 * frequency [rank], if a list ranks it.
 */
data class ResultBrief(val headword: String, val reading: String, val meaning: String, val rank: Int? = null) {
    companion object {
        /** How many glosses the meaning lists */
        const val GLOSSES = 3

        /** [occurrenceBased]: the frequency lists that count occurrences, which aren't ranks */
        fun of(result: LookupResult, occurrenceBased: Set<String> = emptySet()): ResultBrief? {
            result.terms.firstOrNull()?.let { term ->
                val glosses = term.entries.asSequence().map { Meanings.glosses(it.glossary) }.firstOrNull { it.isNotEmpty() }.orEmpty()
                return ResultBrief(term.expression, term.reading.takeIf { it != term.expression }.orEmpty(), glosses.take(GLOSSES).joinToString("; "), rank(term, occurrenceBased))
            }
            val kanji = result.kanji.firstOrNull() ?: return null
            val readings = (kanji.onyomi.split(' ') + kanji.kunyomi.split(' ')).filter { it.isNotBlank() }
            return ResultBrief(kanji.character, readings.joinToString("、"), kanji.meanings.take(GLOSSES).joinToString("; "))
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
