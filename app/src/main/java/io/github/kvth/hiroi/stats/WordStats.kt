package io.github.kvth.hiroi.stats

/**
 * A word of the lookup history (the Rust core's): how often it was looked up, when first and last, and how many
 * cards were added for it. A word cards were added for but that was never looked up has the
 * time of its first card as [first] and [last].
 */
data class WordStats(val word: String, val reading: String, val lookups: Int, val first: Long, val last: Long, val cards: Int)

/** Lookups, the different words looked up and the cards added in a period */
data class PeriodStats(val lookups: Int, val words: Int, val cards: Int)
