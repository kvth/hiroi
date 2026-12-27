package io.github.kvth.hiroi.audio

/** A text in parts short enough for the text-to-speech engine, which refuses longer ones */
object SpeechParts {
    private const val ENDS = "。！？!?\n"

    /** [text] in parts of at most [max] characters, each ending with a sentence where one does */
    fun of(text: String, max: Int): List<String> {
        val parts = mutableListOf<String>()
        var rest = text
        while (rest.length > max) {
            val sentence = rest.lastIndexOfAny(ENDS.toCharArray(), max - 1) + 1
            // Not between the two halves of a character outside the BMP (𠮟)
            val end = if (sentence > 0) sentence else if (max > 1 && rest[max - 1].isHighSurrogate()) max - 1 else max
            parts += rest.substring(0, end)
            rest = rest.substring(end)
        }
        return (parts + rest).filter { it.isNotBlank() }
    }
}
