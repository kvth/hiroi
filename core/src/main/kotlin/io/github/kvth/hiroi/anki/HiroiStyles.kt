package io.github.kvth.hiroi.anki

/**
 * How Hiroi's own card markup is styled: {kanji-glossary} and {conjugations}. Each style is
 * written once, for both ways a card can have it: inline on its element (the default, so the
 * card looks right with nothing in the note type), or, with the dictionaries' styles in the note
 * type ([StyleDedup], [NoteTypeStyles]), as a rule of [SHEET], which goes into that section of the
 * note type's Styling under [KEY], the cards' elements keeping only their classes.
 */
object HiroiStyles {
    /** The key [SHEET] has among the note type's stylesheets ([StyleDedup.section]) */
    const val KEY = "hiroi"

    /** The markers whose fields are styled by [SHEET] */
    val MARKERS = setOf("kanji-glossary", "conjugations")

    /** A style for the elements [selector] matches: [css] inline on them, or a rule of [SHEET] */
    class Style(val selector: String, val css: String) {
        /** The element's style attribute (with a space before it) if [inline], else nothing */
        fun attribute(inline: Boolean) = if (inline) " style=\"$css\"" else ""
    }

    private const val SMALL = "font-size: 0.8em; opacity: 0.7;"

    // {kanji-glossary}
    val KANJI_CARD = Style(".kanji-card", "display: flex; gap: 10px; margin: 6px 0; padding: 6px 8px; border-radius: 6px; background: rgba(128, 128, 128, 0.1); text-align: left;")
    val KANJI_CHARACTER = Style(".kanji-card .kanji-character", "font-size: 2.2em; line-height: 1.1;")
    val KANJI_FREQUENCIES = Style(".kanji-card .kanji-frequencies", SMALL)
    val KANJI_DICTIONARY = Style(".kanji-card .kanji-dictionary", "margin-top: 2px;")
    val KANJI_MEANINGS = Style(".kanji-card .kanji-meanings", "font-size: 0.9em;")
    val KANJI_SOURCE = Style(".kanji-card .kanji-source", "padding: 0 6px; border-radius: 4px; background: #9057ad; color: white; font-size: 0.85em; font-weight: bold; white-space: nowrap;")
    val KANJI_READINGS = Style(".kanji-card .kanji-readings", SMALL)
    val KANJI_NUMBERS = Style(".kanji-card .kanji-numbers", SMALL)
    val KANJI_WORDS = Style(".kanji-card .kanji-words", SMALL)
    val KANJI_NOTE = Style(".kanji-card .kanji-note", SMALL)
    val KANJI_PARTS = Style(".kanji-card .kanji-parts", "margin-top: 4px; font-size: 0.9em; line-height: 1.7;")
    val KANJI_PARTS_LABEL = Style(".kanji-card .kanji-parts > div > b", "font-size: 0.85em; opacity: 0.7; margin-right: 4px;")
    val KANJI_PARTS_MORE = Style(".kanji-card .kanji-parts details", "display: inline;")
    val KANJI_PARTS_MORE_SUMMARY = Style(".kanji-card .kanji-parts summary", "display: inline; cursor: pointer; opacity: 0.7;")

    // {conjugations}
    val CONJUGATION_KIND = Style(".conjugation-kind", "margin-top: 0.5em; opacity: 0.65;")
    val VERB_PAIR = Style(".verb-pair", "margin-bottom: 0.3em; opacity: 0.8;")
    val GUESSED = Style(".verb-pair .guessed, .conjugation-table .guessed", "opacity: 0.65; font-size: 0.85em;")
    val CONJUGATION_TABLE = Style(".conjugation-table", "border-collapse: collapse;")
    val CONJUGATION_CELL = Style(".conjugation-table td", "padding: 1px 12px 1px 0; vertical-align: top; text-align: left;")
    val CONJUGATION_NAME = Style(".conjugation-table th", "padding: 1px 12px 1px 0; vertical-align: top; text-align: left; font-weight: normal; opacity: 0.65;")
    val POLITE = Style(".conjugation-table .polite", "opacity: 0.65;")

    private val ALL = listOf(
        KANJI_CARD, KANJI_CHARACTER, KANJI_FREQUENCIES, KANJI_DICTIONARY, KANJI_MEANINGS, KANJI_SOURCE, KANJI_READINGS,
        KANJI_NUMBERS, KANJI_WORDS, KANJI_NOTE, KANJI_PARTS, KANJI_PARTS_LABEL, KANJI_PARTS_MORE, KANJI_PARTS_MORE_SUMMARY,
        CONJUGATION_KIND, VERB_PAIR, GUESSED, CONJUGATION_TABLE, CONJUGATION_CELL, CONJUGATION_NAME, POLITE,
    )

    /** Every style as a rule, for the note type's Styling */
    val SHEET: String = ALL.joinToString("\n") { "${it.selector} { ${it.css} }" }

    /** Whether a card format's [fields] have a marker [SHEET] styles */
    fun used(fields: Collection<String>) = fields.any { field -> MARKERS.any { "{$it}" in field } }
}
