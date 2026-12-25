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
}
