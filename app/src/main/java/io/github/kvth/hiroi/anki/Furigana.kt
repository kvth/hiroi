package io.github.kvth.hiroi.anki

/** Readings for the kanji parts of a word, as the Rust core splits them (like Yomitan's distributeFurigana) */
object Furigana {
    /** A run of text with its reading; [reading] is null for kana (no ruby needed). */
    data class Segment(val text: String, val reading: String?)
}
