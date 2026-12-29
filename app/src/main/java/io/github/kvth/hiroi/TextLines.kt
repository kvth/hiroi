package io.github.kvth.hiroi

/** Characters' boxes on screen as the lines of text they're in. */
object TextLines {
    /**
     * One box around each line's characters in [boxes] (those without one left out): a character
     * whose middle is level with the line so far goes on it, one below it (or, in [vertical] text,
     * manga's, beside its column) starts the next. A box per character would show the gaps
     * between OCR's boxes, which hold only the ink, in a highlight or a mark.
     */
    fun of(boxes: List<BoxF?>, vertical: Boolean): List<BoxF> {
        val lines = mutableListOf<BoxF>()
        for (box in boxes) {
            if (box == null) continue
            val last = lines.lastOrNull()
            val onIt = last != null && if (vertical) box.centerX in last.left..last.right else box.centerY in last.top..last.bottom
            if (onIt) {
                lines[lines.lastIndex] = BoxF(minOf(last!!.left, box.left), minOf(last.top, box.top), maxOf(last.right, box.right), maxOf(last.bottom, box.bottom))
            } else {
                lines += box
            }
        }
        return lines
    }

    /**
     * Where the word in [before] ends and the next one, in [after], starts, if they're on the same
     * line and overlap: the middle of the overlap. An app rounds its characters' boxes up, so
     * neighbours' can lie over each other by a few pixels.
     */
    fun border(before: BoxF, after: BoxF, vertical: Boolean): Float? = if (vertical) {
        ((before.bottom + after.top) / 2).takeIf { after.centerX in before.left..before.right && after.top < before.bottom && after.centerY > before.centerY }
    } else {
        ((before.right + after.left) / 2).takeIf { after.centerY in before.top..before.bottom && after.left < before.right && after.centerX > before.centerX }
    }
}
