package io.github.kvth.hiroi

import io.github.kvth.hiroi.anki.Furigana
import io.github.kvth.hiroi.japanese.Japanese

/**
 * A text on screen in words, as the dictionaries split it ([Furigana.forText]), for the
 * overlay's and the panel's furigana and their words underlined one by one: [rubies] are the
 * readings over each word's kanji (食 of 食べた), [words] where each word is.
 */
class ScreenWords(val rubies: List<Ruby>, val words: List<IntRange>) {
    companion object {
        /**
         * [segments]: the text's words, each in runs of kana and of kanji with their readings,
         * which together are the whole text. No reading for a word in [known] (the words you
         * have in Anki), nor over text the page reads already ([given]: a web page's <ruby>,
         * which it shows). Only words with Japanese in them count as words: the text no word
         * starts in (Latin, punctuation) doesn't.
         */
        fun of(segments: List<List<Furigana.Segment>>, known: List<IntRange> = emptyList(), given: List<Ruby> = emptyList()): ScreenWords {
            val rubies = mutableListOf<Ruby>()
            val words = mutableListOf<IntRange>()
            var offset = 0
            for (word in segments) {
                val start = offset
                val text = word.joinToString("") { it.text }
                val end = start + text.length
                if (text.any(Japanese::isJapanese)) words += start until end
                val isKnown = known.any { start >= it.first && end <= it.last + 1 }
                for (segment in word) {
                    val reading = segment.reading
                    val segmentEnd = offset + segment.text.length
                    val read = given.any { it.start < segmentEnd && offset < it.end }
                    if (reading != null && !isKnown && !read) rubies += Ruby(offset, segmentEnd, reading)
                    offset = segmentEnd
                }
            }
            return ScreenWords(rubies, words)
        }
    }
}
