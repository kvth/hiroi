package io.github.kvth.hiroi

import io.github.kvth.hiroi.dictionary.LookupResult
import io.github.kvth.hiroi.dictionary.Meanings

/**
 * A lookup's first result in a line or two, for the panel while a finger slides over the text:
 * its [headword], its [reading] (empty when it's the headword's own, or none), and the first
 * [meaning]s of its first entry with any, or of its kanji when only kanji were found.
 */
data class ResultBrief(val headword: String, val reading: String, val meaning: String) {
    companion object {
        /** How many glosses the meaning lists */
        const val GLOSSES = 3

        fun of(result: LookupResult): ResultBrief? {
            result.terms.firstOrNull()?.let { term ->
                val glosses = term.entries.asSequence().map { Meanings.glosses(it.glossary) }.firstOrNull { it.isNotEmpty() }.orEmpty()
                return ResultBrief(term.expression, term.reading.takeIf { it != term.expression }.orEmpty(), glosses.take(GLOSSES).joinToString("; "))
            }
            val kanji = result.kanji.firstOrNull() ?: return null
            val readings = (kanji.onyomi.split(' ') + kanji.kunyomi.split(' ')).filter { it.isNotBlank() }
            return ResultBrief(kanji.character, readings.joinToString("、"), kanji.meanings.take(GLOSSES).joinToString("; "))
        }
    }
}
