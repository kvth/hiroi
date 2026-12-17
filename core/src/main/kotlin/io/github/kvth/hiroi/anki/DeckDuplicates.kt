package io.github.kvth.hiroi.anki

/**
 * The notes in the card format's deck that duplicate each other: the same first field (its text,
 * without HTML or furigana) and, with a [CardFormat.context], the same context; of the format's
 * note type, or of any with [CardFormat.checkAllModels], as the duplicate check counts them.
 * What the home screen warns about and lists.
 */
object DeckDuplicates {
    /** The notes with [word] and [context] ("" for none), in the order Anki found them: two or more */
    data class Duplicate(val word: String, val context: String, val ids: List<Long>)

    /** Notes per notesInfo request: a deck can have thousands */
    private const val BATCH = 500

    /** The format's deck's duplicates, by word (none while the format isn't complete). Asks Anki: off the main thread. */
    fun find(anki: AnkiBackend, format: CardFormat): List<Duplicate> {
        if (!format.complete) return emptyList()
        val query = buildString {
            append(AnkiBackend.deckQuery(format.deck))
            if (!format.checkAllModels) append(" \"note:").append(AnkiBackend.escape(format.model)).append('"')
        }
        val ids = anki.findNotes(query)
        if (ids.size < 2) return emptyList()
        return of(anki.notesInfo(ids, BATCH), format)
    }

    /** [notes]' duplicates, by word, then context; a note with an empty first field duplicates none */
    fun of(notes: List<AnkiBackend.Note>, format: CardFormat): List<Duplicate> {
        val field = format.context
        return notes
            .mapNotNull { note ->
                val word = AnkiBackend.fieldText(note.fields.values.firstOrNull().orEmpty()).takeIf { it.isNotEmpty() } ?: return@mapNotNull null
                val context = field?.let { contextKey(Html.text(note.fields[it].orEmpty())) }.orEmpty()
                (word to context) to note.id
            }
            .groupBy({ it.first }, { it.second })
            .filterValues { it.size > 1 }
            .map { (key, ids) -> Duplicate(key.first, key.second, ids) }
            .sortedWith(compareBy({ it.word }, { it.context }))
    }

    /** Those of [duplicates] with a note not among [hidden]: new since the warning was hidden */
    fun unseen(duplicates: List<Duplicate>, hidden: Set<Long>): List<Duplicate> = duplicates.filter { !hidden.containsAll(it.ids) }
}
