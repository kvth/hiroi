package io.github.kvth.hiroi

/** Whether two boxes are in the same place, as a saved screen's comparison (the Rust core's) takes it */
object BoxComparison {
    /** How much two boxes have to overlap (of the area they cover together) to be in the same place */
    const val SAME_PLACE = 0.5

    /** The area [a] and [b] share, of the area they cover together */
    fun overlap(a: Box, b: Box): Double {
        val width = minOf(a.right, b.right) - maxOf(a.left, b.left)
        val height = minOf(a.bottom, b.bottom) - maxOf(a.top, b.top)
        if (width <= 0 || height <= 0) return if (a == b) 1.0 else 0.0
        val shared = width.toLong() * height
        return shared.toDouble() / (a.area + b.area - shared)
    }
}
