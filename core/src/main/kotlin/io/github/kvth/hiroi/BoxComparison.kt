package io.github.kvth.hiroi

/**
 * How a screen's boxes now differ from those saved with it, box by box: the [same] text in the
 * same place, [changed] text in the same place (saved to now), and boxes [gone] since or [added].
 * The app's boxes and OCR's are only matched with their own kind.
 */
class BoxComparison(
    val same: List<ScreenBlock>,
    val changed: List<Pair<ScreenBlock, ScreenBlock>>,
    val gone: List<ScreenBlock>,
    val added: List<ScreenBlock>,
) {
    val unchanged get() = changed.isEmpty() && gone.isEmpty() && added.isEmpty()

    companion object {
        /** How much two boxes have to overlap (of the area they cover together) to be in the same place */
        const val SAME_PLACE = 0.5

        /**
         * Pairs [saved] and [now] boxes: those with the same text first, the most overlapping
         * first, then those in the same place with another text; each box at most once.
         */
        fun of(saved: List<ScreenBlock>, now: List<ScreenBlock>): BoxComparison {
            val pairs = saved.indices.flatMap { s ->
                now.indices.mapNotNull { n ->
                    if (saved[s].ocr != now[n].ocr) return@mapNotNull null
                    val overlap = overlap(saved[s].bounds, now[n].bounds)
                    if (overlap >= SAME_PLACE) Triple(s, n, overlap) else null
                }
            }.sortedByDescending { it.third }
            val savedMatched = HashMap<Int, Int>() // saved box → now box
            val nowMatched = HashMap<Int, Int>()
            fun match(sameText: Boolean) {
                for ((s, n) in pairs) {
                    if (s in savedMatched || n in nowMatched || (saved[s].text == now[n].text) != sameText) continue
                    savedMatched[s] = n
                    nowMatched[n] = s
                }
            }
            match(sameText = true)
            match(sameText = false)
            return BoxComparison(
                same = now.indices.filter { n -> nowMatched[n]?.let { saved[it].text == now[n].text } == true }.map(now::get),
                changed = now.indices.mapNotNull { n -> nowMatched[n]?.takeIf { saved[it].text != now[n].text }?.let { saved[it] to now[n] } },
                gone = saved.indices.filter { it !in savedMatched }.map(saved::get),
                added = now.indices.filter { it !in nowMatched }.map(now::get),
            )
        }

        /** The area [a] and [b] share, of the area they cover together */
        fun overlap(a: Box, b: Box): Double {
            val width = minOf(a.right, b.right) - maxOf(a.left, b.left)
            val height = minOf(a.bottom, b.bottom) - maxOf(a.top, b.top)
            if (width <= 0 || height <= 0) return if (a == b) 1.0 else 0.0
            val shared = width.toLong() * height
            return shared.toDouble() / (a.area + b.area - shared)
        }
    }
}
