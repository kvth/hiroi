package io.github.kvth.hiroi

/**
 * Finds which character of a text block was tapped, from the character positions captured with
 * it (see AccessibilityCapture.characterBounds). Standard text views and most Compose text report
 * them, and so do Chrome and WebViews; for apps that don't (games, some custom views) this gives null, and the user taps
 * the word in the panel instead.
 */
object CharacterLocator {
    /** Index into [block]'s text of the character at screen point ([x], [y]) ([CharacterHit]). */
    fun characterAt(block: TextBlock, x: Int, y: Int): Int? {
        val characters = block.characters ?: return null
        val best = CharacterHit.at(characters.map { it?.boxF() }, x.toFloat(), y.toFloat()) ?: return null
        val offset = best - block.textOffset
        return offset.takeIf { it in block.text.indices }
    }
}
