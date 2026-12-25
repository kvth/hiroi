package io.github.kvth.hiroi.dictionary

/**
 * What a dictionary file says about its dictionary: its index.json ([index], verbatim, for its
 * update links), its styles.css, and how many rows of each kind it has.
 */
data class DictionaryFacts(
    val title: String,
    val revision: String,
    val frequencyMode: String?,
    val index: String?,
    val styles: String?,
    val terms: Int = 0,
    val meta: Int = 0,
    val kanji: Int = 0,
    val frequencies: Int = 0,
    val images: Int = 0,
    /** How many terms are forms of other words ([Yomitan.FormOf]); null if the file is older than this count */
    val forms: Int? = null,
    /** How many of [meta] are kanji meta rows, and how many tags it explains; null if the file is older than these counts */
    val kanjiMeta: Int? = null,
    val tags: Int? = null,
)
