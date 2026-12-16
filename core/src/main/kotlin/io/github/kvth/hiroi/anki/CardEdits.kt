package io.github.kvth.hiroi.anki


/**
 * What was chosen by hand for one card, in the dialog of a long-pressed ＋ Anki: the [sentence]
 * (null: the one around the word; empty: none), its [translation] for {sentence-translation} (null: translated
 * when the card is made), the [hint] for {hint}, the [picture] the screenshot markers get, [tags]
 * besides the format's, another [deck] (null: the format's), [fields] whose text replaces
 * what the format puts in them, by field name, the note's [context] for the format's
 * [CardFormat.contextField] ("": none), and what to do about the notes it duplicates
 * ([duplicate]; null: what the format says).
 */
data class CardEdits(
    val sentence: CardSentence? = null,
    val translation: String? = null,
    val hint: String = "",
    val picture: Picture = Picture.FORMAT,
    val tags: List<String> = emptyList(),
    val deck: String? = null,
    val fields: Map<String, String> = emptyMap(),
    val context: String = "",
    val duplicate: Duplicate? = null,
) {
    /** What a card does to the notes it duplicates: takes the place of one not studied yet, is another note, or overwrites one by the fields' overwrite modes */
    enum class Duplicate { REPLACE, NEW, OVERWRITE }

    /**
     * Which screenshot every screenshot marker gets ({screenshot}, {screenshot-region},
     * {screenshot-picture} and the boxes on them): each its own ([FORMAT]), the whole [SCREEN],
     * the box or [REGION], the [PICTURE] the text is on, or [NONE].
     */
    enum class Picture { FORMAT, SCREEN, REGION, PICTURE, NONE }

    companion object {
        /** A field's text as typed in the dialog, as HTML for the field: its line breaks kept */
        fun fieldHtml(text: String) = Html.escape(text).replace("\n", "<br>")
    }
}

/**
 * These screenshots as [choice] says: each marker its own, or all the same one. Where the one asked
 * for is missing (no box or region, or no picture under the text), the whole screen.
 */
fun Screenshots.chosen(choice: CardEdits.Picture): Screenshots = when (choice) {
    CardEdits.Picture.FORMAT -> this
    CardEdits.Picture.NONE -> Screenshots()
    CardEdits.Picture.SCREEN -> Screenshots(full, full, full, box, box)
    // The box is all of the region, so there's no box to show on it
    CardEdits.Picture.REGION -> region?.let { Screenshots(it, it, it) } ?: Screenshots(full, full, full, box, box)
    CardEdits.Picture.PICTURE -> picture?.let { Screenshots(it, it, it, pictureBox, pictureBox) } ?: Screenshots(full, full, full, box, box)
}

/**
 * What the dialog of a long-pressed ＋ Anki starts from: the [text] the word was found in, the
 * [sentence] around the [word] in it (each a start and end in [text]), and the card [format],
 * whose [CardFormat.edits] say what More offers. [translate] translates a sentence, [decks]
 * asks Anki for its decks and [notes] for the word's notes, all away from the main thread,
 * calling back on it.
 */
class CardEditing(
    val text: String,
    val sentence: Pair<Int, Int>,
    val word: Pair<Int, Int>,
    val format: CardFormat,
    val translate: (sentence: String, done: (Result<String>) -> Unit) -> Unit,
    val decks: (done: (Result<List<String>>) -> Unit) -> Unit,
    val notes: (done: (Result<List<WordNote>>) -> Unit) -> Unit = { it(Result.success(emptyList())) },
) {
    val wordText: String get() = text.substring(word.first, word.second)
}

/**
 * A note in Anki with the card's first field, as the card's dialog shows it: its [context] (""
 * for none, and without a [CardFormat.context]) and whether one of its cards is [studied].
 */
data class WordNote(val id: Long, val context: String, val studied: Boolean)

/** Those of [notes] a card with [context] would duplicate: with that context ("" for none) */
fun duplicatesOf(notes: List<WordNote>, context: String): List<WordNote> = contextKey(context).let { key -> notes.filter { it.context == key } }

/** A context as contexts are compared: its spaces one, none around it */
fun contextKey(text: String) = text.replace(Regex("\\s+"), " ").trim()
