package io.github.kvth.hiroi.ocr

import io.github.kvth.hiroi.BoxF
import io.github.kvth.hiroi.TextLook
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sqrt

/**
 * How a line of text looks in its picture, so what OCR read can be drawn over it alike (Google
 * Lens does this): the colour of its strokes, of an outline or shadow around them, how thick they
 * are, and where each character's ink is.
 *
 * The text's colours are those far more common along the middle of the line than along its
 * edges: a busy picture (leaves behind a subtitle, the board a sign is on) is at both, the text
 * mostly in the middle. Of two such colours, the outline is the one around the other, which the
 * picture is around; a colour between the text's and the picture's is only their blend at a
 * stroke's edge. Around strokes without an outline, a ring darker (or lighter) than the picture
 * is their shadow.
 */
internal object TextLooks {
    /**
     * [crop]'s text: [mask] is where it differs from the crop's edges' usual colour, [background];
     * [neighbours] is ink of the lines beside it reaching in, left out; [cells] each character's
     * part of the crop (left, right, top, bottom; null for a space). The crop is a row's, or a
     * column's ([sides]: its neighbours are left and right of it). The glyphs' boxes are in the
     * crop's coordinates. Null without any ink.
     */
    fun measure(crop: Picture, mask: BooleanArray, neighbours: BooleanArray, background: Int, cells: List<IntArray?>, sides: Boolean): TextLook? {
        val w = crop.width
        val h = crop.height
        val pixels = crop.pixels
        val across = if (sides) w else h
        val present = cells.filterNotNull()
        if (present.isEmpty()) return null
        // Along the line, where its characters are; across it, its middle and its edges
        val from = present.minOf { if (sides) it[2] else it[0] }.coerceAtLeast(0)
        val to = present.maxOf { if (sides) it[3] else it[1] }.coerceAtMost(if (sides) h else w)
        val middle = IntArray(w * h)
        var inside = 0
        var outside = 0
        for (y in 0 until h) for (x in 0 until w) {
            val i = y * w + x
            if (neighbours[i]) continue
            val a = if (sides) x else y
            val b = if (sides) y else x
            if (a >= across * MIDDLE && a < across * (1 - MIDDLE) && b in from until to) { middle[i] = 1; inside++ }
            else if (a < across * EDGE || a >= across * (1 - EDGE)) { middle[i] = -1; outside++ }
        }
        if (inside == 0 || outside == 0) return fallback(crop, mask, background, cells)
        val within = IntArray(BINS)
        val without = IntArray(BINS)
        for (i in pixels.indices) when (middle[i]) {
            1 -> within[bin(pixels[i])]++
            -1 -> without[bin(pixels[i])]++
        }
        // The picture's usual colour at the line's edges
        val edgeBin = blur(FloatArray(BINS) { without[it].toFloat() }).let { near -> near.indices.maxBy { near[it] } }
        val around = refine(pixels, middle, -1, centre(edgeBin))
        // How much more common each colour is in the middle than at the edges
        val ratio = inside.toFloat() / outside
        val near = blur(FloatArray(BINS) { within[it] - without[it] * ratio })
        val top = near.indices.maxBy { near[it] }
        if (near[top] < inside * STANDS_OUT) return fallback(crop, mask, background, cells)
        val first = refine(pixels, middle, 1, centre(top), around)
        // Another colour of the text's, not a blend of its and the picture's
        var second: Int? = null
        var best = max(near[top] * SECOND, inside * STANDS_OUT)
        for (k in near.indices) {
            if (near[k] < best || distance(centre(k), first) < APART) continue
            best = near[k]
            second = centre(k)
        }
        second = second?.let { refine(pixels, middle, 1, it, first, around) }
            ?.takeIf { distance(it, first) >= APART && fromSegment(it, first, around) > BLEND }
        // Which is around which: the outline's around the fill, the picture around the outline
        var fill = first
        var outline: Int? = null
        if (second != null) {
            val limit = min(LABEL, distance(first, second) / 2)
            val label = ByteArray(w * h) { i ->
                val p = pixels[i]
                val d1 = distance(p, first)
                val d2 = distance(p, second)
                when {
                    neighbours[i] -> NONE
                    d1 <= limit && d1 <= d2 -> FIRST
                    d2 <= limit -> SECOND_COLOUR
                    fromSegment(p, first, second) <= BLEND -> NONE
                    else -> PICTURE
                }
            }
            val one = surrounded(label, w, h, FIRST, SECOND_COLOUR)
            val two = surrounded(label, w, h, SECOND_COLOUR, FIRST)
            val firstInside = one.share <= two.share
            val inner = if (firstInside) one else two
            val outer = if (firstInside) two else one
            if (inner.share < INNER && outer.share > inner.share + OUTER && outer.count >= inner.count * MIN_OUTLINE) {
                fill = if (firstInside) first else second
                outline = if (firstInside) second else first
            }
        }
        // Thin strokes are mostly their edges' blend with the picture: their colour is that of their middles
        if (outline == null) fill = purest(pixels, middle, fill, around)
        // The fill's strokes: the pixels at least half its colour, and more it than the picture's, in the
        // characters' cells; those of the lines beside it are told by touching the crop's edges in it
        val inCells = BooleanArray(w * h)
        for (cell in present) for (y in max(0, cell[2]) until min(h, cell[3])) for (x in max(0, cell[0]) until min(w, cell[1])) inCells[y * w + x] = true
        val half = max(MIN_HALF, distance(fill, outline ?: around) / 2)
        val strokes = BooleanArray(w * h) {
            inCells[it] && distance(pixels[it], fill).let { d -> d <= half && d < distance(pixels[it], around) }
        }
        dropTouching(strokes, w, h, sides)
        var area = 0
        var edge = 0
        for (y in 0 until h) for (x in 0 until w) {
            val i = y * w + x
            if (!strokes[i]) continue
            area++
            if (x == 0 || x == w - 1 || y == 0 || y == h - 1 || !strokes[i - 1] || !strokes[i + 1] || !strokes[i - w] || !strokes[i + w]) edge++
        }
        if (area == 0) return fallback(crop, mask, background, cells)
        // Each pixel of a stroke's edge has a stroke's width of fill beside it, halved by the edge across
        val stroke = if (edge > 0) max(1f, 2f * area / edge) else 1f
        // The outline: rings around the strokes, as many as are mostly its colour
        var width = 0f
        var text = strokes
        var shadow: Int? = null
        if (outline != null) {
            // Nearer the outline than a third of the way to the fill: dark leaves around a black outline aren't it
            val outlineHalf = distance(fill, outline) / 3
            var ring = strokes
            for (step in 1..MAX_RINGS) {
                val grown = grow(ring, w, h, diagonal = step % 2 == 0)
                var count = 0
                var coloured = 0
                for (i in grown.indices) if (grown[i] && !ring[i]) {
                    count++
                    // Next to the strokes, their blend with the outline is it too
                    if (distance(pixels[i], outline) <= outlineHalf || (step == 1 && fromSegment(pixels[i], fill, outline) <= BLEND)) coloured++
                }
                if (count == 0) break
                val share = coloured.toFloat() / count
                if (share < RING) {
                    // Part of a pixel: how much of this ring is still outline
                    width += (share / RING).coerceIn(0f, 1f) * 0.5f
                    break
                }
                width += 1f
                ring = grown
            }
            if (width < MIN_OUTLINE_WIDTH) outline = null
            else for (step in 1..width.roundToInt()) text = grow(text, w, h, diagonal = step % 2 == 0)
        }
        if (outline == null) {
            // A shadow: the ring a little way out from the strokes unlike the picture, as the fill is
            var ring = strokes
            repeat(SHADOW_FROM) { ring = grow(ring, w, h) }
            var outer = ring
            repeat(SHADOW_RINGS) { outer = grow(outer, w, h) }
            var r = 0L; var g = 0L; var b = 0L; var n = 0
            for (i in outer.indices) if (outer[i] && !ring[i] && !neighbours[i]) {
                val p = pixels[i]
                r += (p shr 16) and 0xff; g += (p shr 8) and 0xff; b += p and 0xff; n++
            }
            if (n > 0) {
                val mean = ((r / n).toInt() shl 16) or ((g / n).toInt() shl 8) or (b / n).toInt()
                val towards = lightness(mean) - lightness(around)
                val away = lightness(fill) - lightness(around)
                if (abs(towards) >= SHADOW && towards * away < 0) shadow = mean
            }
        }
        val glyphs = cells.map { cell -> cell?.let { bounds(text, w, it) }?.let { BoxF(it[0].toFloat(), it[2].toFloat(), it[1].toFloat(), it[3].toFloat()) } }
        if (glyphs.all { it == null }) return fallback(crop, mask, background, cells)
        return TextLook(
            opaque(fill), opaque(around), glyphs, stroke,
            outline?.let(::opaque), if (outline != null) width else 0f, shadow = shadow?.let(::opaque),
        )
    }

    /**
     * [fill] as the middle's pixels most like it have it, the further from [around] the more: of
     * the pixels on the way from the picture's colour to the text's and beyond it, the fifth
     * furthest along, as its strokes' middles are.
     */
    private fun purest(pixels: IntArray, middle: IntArray, fill: Int, around: Int): Int {
        val dr = ((fill shr 16) and 0xff) - ((around shr 16) and 0xff).toFloat()
        val dg = ((fill shr 8) and 0xff) - ((around shr 8) and 0xff).toFloat()
        val db = (fill and 0xff) - (around and 0xff).toFloat()
        val length = dr * dr + dg * dg + db * db
        if (length < MIN_HALF * MIN_HALF * 4) return fill
        val steps = IntArray(PURE_STEPS)
        val along = FloatArray(pixels.size) { -1f }
        var count = 0
        for (i in pixels.indices) {
            if (middle[i] != 1) continue
            val p = pixels[i]
            val pr = ((p shr 16) and 0xff) - ((around shr 16) and 0xff).toFloat()
            val pg = ((p shr 8) and 0xff) - ((around shr 8) and 0xff).toFloat()
            val pb = (p and 0xff) - (around and 0xff).toFloat()
            val t = (pr * dr + pg * dg + pb * db) / length
            if (t < 0.5f || t >= PURE_MAX) continue
            val er = pr - t * dr; val eg = pg - t * dg; val eb = pb - t * db
            // On the way, not off it (another colour of the picture's)
            if (er * er + eg * eg + eb * eb > length * PURE_OFF * PURE_OFF + BLEND * BLEND) continue
            along[i] = t
            steps[(t / PURE_MAX * PURE_STEPS).toInt().coerceIn(0, PURE_STEPS - 1)]++
            count++
        }
        if (count < PURE_COUNT) return fill
        var from = PURE_STEPS - 1
        var seen = 0
        while (from > 0 && seen + steps[from] < count * PURE_SHARE) seen += steps[from--]
        val threshold = from * PURE_MAX / PURE_STEPS
        var r = 0L; var g = 0L; var b = 0L; var n = 0
        for (i in pixels.indices) if (along[i] >= threshold) {
            val p = pixels[i]
            r += (p shr 16) and 0xff; g += (p shr 8) and 0xff; b += p and 0xff; n++
        }
        return if (n == 0) fill else ((r / n).toInt() shl 16) or ((g / n).toInt() shl 8) or (b / n).toInt()
    }

    /** How many pixels of [own] there are, and what share of what's just around them (a few pixels out) is picture rather than [other] */
    private data class Surround(val count: Int, val share: Float)

    private fun surrounded(label: ByteArray, w: Int, h: Int, own: Byte, other: Byte): Surround {
        val mine = BooleanArray(label.size) { label[it] == own }
        val count = mine.count { it }
        var grown = mine
        repeat(AROUND) { grown = grow(grown, w, h) }
        var picture = 0
        var theirs = 0
        for (i in label.indices) if (grown[i] && !mine[i]) {
            if (label[i] == PICTURE) picture++ else if (label[i] == other) theirs++
        }
        return Surround(count, picture.toFloat() / max(1, picture + theirs))
    }

    /** Each bin's count with its neighbours', so a colour on a bin's edge counts as one */
    private fun blur(counts: FloatArray): FloatArray {
        val out = FloatArray(BINS)
        for (r in 0 until LEVELS) for (g in 0 until LEVELS) for (b in 0 until LEVELS) {
            var sum = 0f
            for (dr in -1..1) for (dg in -1..1) for (db in -1..1) {
                val rr = r + dr; val gg = g + dg; val bb = b + db
                if (rr in 0 until LEVELS && gg in 0 until LEVELS && bb in 0 until LEVELS) sum += counts[(rr * LEVELS + gg) * LEVELS + bb]
            }
            out[(r * LEVELS + g) * LEVELS + b] = sum
        }
        return out
    }

    private fun lightness(c: Int) = (((c shr 16) and 0xff) * 299 + ((c shr 8) and 0xff) * 587 + (c and 0xff) * 114) / 1000

    /**
     * When no colour stands out in the glyphs: the ink is the median, channel by channel, of the
     * half of [mask]'s pixels least like the [background] (not those blending into it at a
     * stroke's edge), and the glyphs the mask's ink in each cell.
     */
    private fun fallback(crop: Picture, mask: BooleanArray, background: Int, cells: List<IntArray?>): TextLook? {
        val glyphs = cells.map { cell -> cell?.let { bounds(mask, crop.width, it) }?.let { BoxF(it[0].toFloat(), it[2].toFloat(), it[1].toFloat(), it[3].toFloat()) } }
        if (glyphs.all { it == null }) return null
        val pixels = crop.pixels
        val distances = IntArray(256)
        var inked = 0
        for (i in mask.indices) if (mask[i]) { distances[distance(pixels[i], background)]++; inked++ }
        if (inked == 0) return null
        var threshold = distances.size - 1
        var count = 0
        while (threshold > 0 && count + distances[threshold] <= inked / 2) count += distances[threshold--]
        val channels = Array(3) { IntArray(256) }
        var strong = 0
        for (i in mask.indices) {
            if (!mask[i] || distance(pixels[i], background) < threshold) continue
            val p = pixels[i]
            channels[0][(p shr 16) and 0xff]++
            channels[1][(p shr 8) and 0xff]++
            channels[2][p and 0xff]++
            strong++
        }
        fun median(histogram: IntArray): Int {
            var seen = 0
            for (v in histogram.indices) { seen += histogram[v]; if (seen > strong / 2) return v }
            return 255
        }
        val ink = (0xff shl 24) or (median(channels[0]) shl 16) or (median(channels[1]) shl 8) or median(channels[2])
        return TextLook(ink, opaque(background), glyphs)
    }

    /** The mean of the pixels in [region] [part] of it near [colour] (and nearer it than the colours [not]), again from there, till it settles */
    private fun refine(pixels: IntArray, region: IntArray, part: Int, colour: Int, vararg not: Int): Int {
        var c = colour
        repeat(4) {
            var r = 0L; var g = 0L; var b = 0L; var n = 0
            for (i in pixels.indices) {
                if (region[i] != part) continue
                val p = pixels[i]
                val d = distance(p, c)
                if (d > LABEL || not.any { distance(p, it) < d }) continue
                r += (p shr 16) and 0xff; g += (p shr 8) and 0xff; b += p and 0xff; n++
            }
            if (n == 0) return c
            val next = ((r / n).toInt() shl 16) or ((g / n).toInt() shl 8) or (b / n).toInt()
            if (distance(next, c) <= 1) return next
            c = next
        }
        return c
    }

    /** The bounds (left, right, top, bottom, ends excluded) of [mask]'s pixels in [cell]; null if there are none */
    private fun bounds(mask: BooleanArray, w: Int, cell: IntArray): IntArray? {
        val h = mask.size / w
        var left = Int.MAX_VALUE; var top = Int.MAX_VALUE; var right = -1; var bottom = -1
        for (y in max(0, cell[2]) until min(h, cell[3])) for (x in max(0, cell[0]) until min(w, cell[1])) {
            if (!mask[y * w + x]) continue
            left = min(left, x); right = max(right, x); top = min(top, y); bottom = max(bottom, y)
        }
        return if (right < 0) null else intArrayOf(left, right + 1, top, bottom + 1)
    }

    /** [mask] a pixel bigger all round: its four neighbours, or its eight ([diagonal]); taking turns, it grows round */
    private fun grow(mask: BooleanArray, w: Int, h: Int, diagonal: Boolean = false) = BooleanArray(mask.size) { i ->
        val x = i % w
        val left = x > 0
        val right = x < w - 1
        val up = i >= w
        val down = i < (h - 1) * w
        mask[i] || (left && mask[i - 1]) || (right && mask[i + 1]) || (up && mask[i - w]) || (down && mask[i + w]) ||
            (diagonal && ((left && up && mask[i - w - 1]) || (right && up && mask[i - w + 1]) || (left && down && mask[i + w - 1]) || (right && down && mask[i + w + 1])))
    }

    /** Leaves out of [mask] what touches the crop's top or bottom, or its sides */
    private fun dropTouching(mask: BooleanArray, w: Int, h: Int, sides: Boolean) {
        val starts = if (sides) (0 until h).flatMap { y -> listOf(y * w, y * w + w - 1) } else (0 until w).flatMap { x -> listOf(x, (h - 1) * w + x) }
        val stack = IntArray(mask.size)
        for (start in starts) {
            if (!mask[start]) continue
            var top = 0
            stack[top++] = start
            mask[start] = false
            while (top > 0) {
                val i = stack[--top]
                val cx = i % w
                val cy = i / w
                for (dy in -1..1) for (dx in -1..1) {
                    val nx = cx + dx
                    val ny = cy + dy
                    if (nx < 0 || ny < 0 || nx >= w || ny >= h) continue
                    val j = ny * w + nx
                    if (mask[j]) { mask[j] = false; stack[top++] = j }
                }
            }
        }
    }

    private fun bin(p: Int) = ((((p shr 16) and 0xff) shr SHIFT) * LEVELS + (((p shr 8) and 0xff) shr SHIFT)) * LEVELS + ((p and 0xff) shr SHIFT)

    private fun centre(bin: Int): Int {
        val half = (1 shl SHIFT) / 2
        val r = bin / (LEVELS * LEVELS)
        val g = bin / LEVELS % LEVELS
        val b = bin % LEVELS
        return ((r shl SHIFT) + half shl 16) or ((g shl SHIFT) + half shl 8) or (b shl SHIFT) + half
    }

    /** How unlike two colours are: by the channel they differ most in */
    private fun distance(a: Int, b: Int) = max(abs(((a shr 16) and 0xff) - ((b shr 16) and 0xff)), max(abs(((a shr 8) and 0xff) - ((b shr 8) and 0xff)), abs((a and 0xff) - (b and 0xff))))

    /** How far [p] is from the colours between [a] and [b] (a blend of the two) */
    private fun fromSegment(p: Int, a: Int, b: Int): Float {
        val ar = ((a shr 16) and 0xff).toFloat(); val ag = ((a shr 8) and 0xff).toFloat(); val ab = (a and 0xff).toFloat()
        val dr = ((b shr 16) and 0xff) - ar; val dg = ((b shr 8) and 0xff) - ag; val db = (b and 0xff) - ab
        val pr = ((p shr 16) and 0xff) - ar; val pg = ((p shr 8) and 0xff) - ag; val pb = (p and 0xff) - ab
        val length = dr * dr + dg * dg + db * db
        val t = if (length > 0) ((pr * dr + pg * dg + pb * db) / length).coerceIn(0f, 1f) else 0f
        val er = pr - t * dr; val eg = pg - t * dg; val eb = pb - t * db
        return sqrt(er * er + eg * eg + eb * eb)
    }

    private fun opaque(c: Int) = c or 0xFF000000.toInt()

    /** Colours counted in bins of 16 levels a channel */
    private const val SHIFT = 4
    private const val LEVELS = 256 shr SHIFT
    private const val BINS = LEVELS * LEVELS * LEVELS

    /** The middle of a line: from this share of its thickness to as much from the other side; its edges this much from either */
    private const val MIDDLE = 0.3f
    private const val EDGE = 0.12f

    private const val NONE: Byte = 3
    private const val FIRST: Byte = 1
    private const val SECOND_COLOUR: Byte = 2
    private const val PICTURE: Byte = 0

    /** How far around a colour's pixels to look for what it's surrounded by */
    private const val AROUND = 3

    /** A shadow's ring: from this many pixels out from the strokes, this many wide, and this much lighter or darker than the picture */
    private const val SHADOW_FROM = 1
    private const val SHADOW_RINGS = 3
    private const val SHADOW = 40

    /** A text colour is at least this share of the glyphs' pixels more than the picture around has */
    private const val STANDS_OUT = 0.03f

    /** A second text colour stands out at least this much of the first */
    private const val SECOND = 0.2f

    /** Two colours of the text at least this unlike */
    private const val APART = 80

    /** A colour this near a blend of two is that blend */
    private const val BLEND = 28f

    /** A pixel this near a colour is it, when telling which borders which */
    private const val LABEL = 48

    /** The fill has the picture around it at most this share; the outline this much more */
    private const val INNER = 0.5f
    private const val OUTER = 0.2f

    /** An outline has at least this many pixels for the fill's */
    private const val MIN_OUTLINE = 0.1f

    /** A ring around the strokes this much of the outline's colour is outline */
    private const val RING = 0.5f
    private const val MAX_RINGS = 16
    private const val MIN_OUTLINE_WIDTH = 1f

    /** A text colour taken from the fifth of its pixels furthest from the picture's, of those up to this many times as far as it is, and this far off the way at most */
    private const val PURE_SHARE = 0.2f
    private const val PURE_MAX = 4f
    private const val PURE_STEPS = 80
    private const val PURE_OFF = 0.3f
    private const val PURE_COUNT = 20

    /** Half a colour's difference from what's around it, at least this */
    private const val MIN_HALF = 16
}
