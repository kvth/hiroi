package io.github.kvth.hiroi

/** A rectangle on the screen, in pixels; its operations work as Android's Rect's */
data class Box(val left: Int, val top: Int, val right: Int, val bottom: Int) {
    val width get() = right - left
    val height get() = bottom - top
    val area get() = maxOf(0, width).toLong() * maxOf(0, height)

    val isEmpty get() = left >= right || top >= bottom

    fun contains(x: Int, y: Int) = x in left until right && y in top until bottom

    fun contains(x: Float, y: Float) = x >= left && x < right && y >= top && y < bottom

    /** Whether [other] is inside this box; an empty box has nothing inside */
    fun contains(other: Box) = !isEmpty && left <= other.left && top <= other.top && right >= other.right && bottom >= other.bottom

    /** Whether the two overlap; touching edges don't */
    fun intersects(other: Box) = left < other.right && other.left < right && top < other.bottom && other.top < bottom

    /** The box around both; an empty one adds nothing */
    fun union(other: Box): Box = when {
        other.isEmpty -> this
        isEmpty -> other
        else -> Box(minOf(left, other.left), minOf(top, other.top), maxOf(right, other.right), maxOf(bottom, other.bottom))
    }

    fun toBoxF() = BoxF(left.toFloat(), top.toFloat(), right.toFloat(), bottom.toFloat())
}

/** A rectangle on the screen in fractional pixels, as apps say where their characters are; as Android's RectF */
data class BoxF(val left: Float, val top: Float, val right: Float, val bottom: Float) {
    val width get() = right - left
    val height get() = bottom - top
    val centerX get() = (left + right) / 2
    val centerY get() = (top + bottom) / 2

    /** Whether the two overlap; touching edges don't */
    fun intersects(other: BoxF) = left < other.right && other.left < right && top < other.bottom && other.top < bottom

    /** [by] bigger on every side */
    fun outset(by: Float) = BoxF(left - by, top - by, right + by, bottom + by)
}

/**
 * What the screen showed about where its text is from, besides the text: the page or book's
 * [title] for {document-title}, the page's [url] read off the address bar for {url}, where the
 * [pictures] are for {screenshot-picture}, and where a video was ([playbackTime]) for {playback-time}.
 */
data class ScreenSource(
    val title: String? = null,
    val url: String? = null,
    val pictures: List<Box> = emptyList(),
    val playbackTime: String? = null,
) {
    /**
     * The picture the text in [area] is on (the manga page, a panel): the smallest one around its
     * middle that's no smaller than it, so not an icon next to it. Without an area (all boxes),
     * the biggest picture. Null if there's none.
     */
    fun pictureAround(area: Box?): Box? {
        if (area == null) return pictures.maxByOrNull { it.area }
        val x = (area.left + area.right) / 2
        val y = (area.top + area.bottom) / 2
        return pictures.filter { it.contains(x, y) && it.area >= area.area }.minByOrNull { it.area }
    }
}
