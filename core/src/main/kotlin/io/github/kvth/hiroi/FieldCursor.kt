package io.github.kvth.hiroi

import io.github.kvth.hiroi.japanese.Japanese

/** Where the overlay starts in the field being typed in: the word the cursor is in */
object FieldCursor {
    /**
     * The character of [text] the [cursor] is at: the one after it, as a cursor put at a word's
     * start or in it is; at the end of the text, or before what isn't Japanese, the one before it,
     * as when typing. Null if neither is Japanese.
     */
    fun character(text: String, cursor: Int): Int? {
        if (cursor < 0 || cursor > text.length) return null
        if (cursor < text.length && Japanese.isJapanese(text[cursor])) return cursor
        if (cursor > 0 && Japanese.isJapanese(text[cursor - 1])) return cursor - 1
        return null
    }

    /** Where the word [character] is in starts, of [words] (as [ScreenWords] has them); [character] if it's in none */
    fun wordStart(words: List<IntRange>, character: Int): Int = words.firstOrNull { character in it }?.first ?: character
}
