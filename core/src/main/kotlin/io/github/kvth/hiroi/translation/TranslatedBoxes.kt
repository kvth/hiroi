package io.github.kvth.hiroi.translation

/**
 * Which of the overlay's boxes show their translation over them: with Translate on ([all]) every
 * box but those held back to their text, with it off only those held to their translation. A
 * box is held with a long press, and a long press again lets it go. By the box's text, as the
 * translations are kept, so a box read again or switched back to is held still.
 */
class TranslatedBoxes {
    var all = false
    private val held = HashSet<String>()

    /** The texts held the other way from [all] */
    val heldTexts: Set<String> get() = held

    fun shows(text: String) = all != (text in held)

    /** Whether any box may show its translation: Translate is on, or one is held to it */
    fun any() = all || held.isNotEmpty()

    /** [text]'s box held the other way, or let go */
    fun hold(text: String) {
        if (!held.remove(text)) held += text
    }

    /** Translate on the round button: every box translated, or none, whatever was held */
    fun toggleAll() {
        all = !all
        held.clear()
    }

    /** Nothing translated */
    fun clear() {
        all = false
        held.clear()
    }

    /** [texts] held, as they were in the overlay before it read the screen again */
    fun restore(texts: Collection<String>) {
        held.clear()
        held += texts
    }

    /** A box made from others (joined, or its text corrected) as [made]: translated if any of [parts] was */
    fun madeFrom(made: String, parts: List<String>) {
        if (shows(made) != parts.any(::shows)) hold(made)
    }
}
