package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.anki.Furigana
import io.github.kvth.hiroi.japanese.Japanese

/** A block's words, as the dictionaries split its text ([io.github.kvth.hiroi.LookupSession.parse]), for stepping through them */
object BlockWords {
    /**
     * Where each word with Japanese in it starts and ends in [text], punctuation and the like left
     * out; null without any (no dictionaries to split it with).
     */
    fun of(text: String, segments: List<List<Furigana.Segment>>): List<Pair<Int, Int>>? {
        var at = 0
        val words = mutableListOf<Pair<Int, Int>>()
        for (word in segments) {
            val written = word.joinToString("") { it.text }
            if (written.isEmpty()) continue
            val start = text.indexOf(written, at).takeIf { it >= 0 } ?: continue
            at = start + written.length
            if (written.any(Japanese::isJapanese)) words += start to at
        }
        return words.takeIf { it.isNotEmpty() }
    }
}
