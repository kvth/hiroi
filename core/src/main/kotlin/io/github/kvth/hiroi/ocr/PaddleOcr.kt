package io.github.kvth.hiroi.ocr

import io.github.kvth.hiroi.Box
import io.github.kvth.hiroi.BoxF
import io.github.kvth.hiroi.TextLook
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin

/**
 * How the text in [picture] (a box of it cut out of the screen) looks, as OCR finds it for what it
 * reads: the colour of its ink and of the background around it, with no glyphs. Null without any
 * ink (a box of one colour).
 */
fun textColors(picture: Picture): TextLook? = PaddleOcr.colors(picture)?.let { (ink, background) -> TextLook(ink, background, emptyList()) }

/** A picture as ARGB pixels, row by row */
class Picture(val width: Int, val height: Int, val pixels: IntArray) {
    init {
        require(width > 0 && height > 0 && pixels.size == width * height) { "${width}x$height with ${pixels.size} pixels" }
    }

    operator fun get(x: Int, y: Int) = pixels[y * width + x]

    fun crop(box: Box): Picture {
        val out = IntArray(box.width * box.height)
        for (y in 0 until box.height) System.arraycopy(pixels, (box.top + y) * width + box.left, out, y * box.width, box.width)
        return Picture(box.width, box.height, out)
    }

    /** Scaled to [w] by [h], each pixel mixed from the four nearest (bilinear, pixel centres aligned, as OpenCV's resize) */
    fun scaled(w: Int, h: Int): Picture {
        if (w == width && h == height) return this
        val out = IntArray(w * h)
        val sx = width / w.toFloat()
        val sy = height / h.toFloat()
        for (y in 0 until h) {
            val fy = ((y + 0.5f) * sy - 0.5f).coerceIn(0f, height - 1f)
            val y0 = fy.toInt()
            val y1 = min(y0 + 1, height - 1)
            val wy = fy - y0
            for (x in 0 until w) {
                val fx = ((x + 0.5f) * sx - 0.5f).coerceIn(0f, width - 1f)
                val x0 = fx.toInt()
                val x1 = min(x0 + 1, width - 1)
                val wx = fx - x0
                val a = pixels[y0 * width + x0]
                val b = pixels[y0 * width + x1]
                val c = pixels[y1 * width + x0]
                val d = pixels[y1 * width + x1]
                val wa = (1 - wx) * (1 - wy)
                val wb = wx * (1 - wy)
                val wc = (1 - wx) * wy
                val wd = wx * wy
                val red = ((a shr 16) and 0xff) * wa + ((b shr 16) and 0xff) * wb + ((c shr 16) and 0xff) * wc + ((d shr 16) and 0xff) * wd
                val green = ((a shr 8) and 0xff) * wa + ((b shr 8) and 0xff) * wb + ((c shr 8) and 0xff) * wc + ((d shr 8) and 0xff) * wd
                val blue = (a and 0xff) * wa + (b and 0xff) * wb + (c and 0xff) * wc + (d and 0xff) * wd
                val pixel = (0xff shl 24) or ((red + 0.5f).toInt().coerceIn(0, 255) shl 16) or
                    ((green + 0.5f).toInt().coerceIn(0, 255) shl 8) or (blue + 0.5f).toInt().coerceIn(0, 255)
                out[y * w + x] = pixel
            }
        }
        return Picture(w, h, out)
    }

    /** The colour at ([x], [y]) between pixels, mixed from the four nearest; beyond the edges, the edge's */
    fun at(x: Float, y: Float): Int {
        val fx = (x - 0.5f).coerceIn(0f, width - 1f)
        val fy = (y - 0.5f).coerceIn(0f, height - 1f)
        val x0 = fx.toInt()
        val y0 = fy.toInt()
        val x1 = min(x0 + 1, width - 1)
        val y1 = min(y0 + 1, height - 1)
        val wx = fx - x0
        val wy = fy - y0
        val a = pixels[y0 * width + x0]
        val b = pixels[y0 * width + x1]
        val c = pixels[y1 * width + x0]
        val d = pixels[y1 * width + x1]
        fun mix(shift: Int): Int {
            val top = ((a shr shift) and 0xff) * (1 - wx) + ((b shr shift) and 0xff) * wx
            val bottom = ((c shr shift) and 0xff) * (1 - wx) + ((d shr shift) and 0xff) * wx
            return (top * (1 - wy) + bottom * wy + 0.5f).toInt().coerceIn(0, 255)
        }
        return (0xff shl 24) or (mix(16) shl 16) or (mix(8) shl 8) or mix(0)
    }

    /** Turned a quarter to the left (counter-clockwise): the top row becomes the left column, read upwards */
    fun turnedLeft(): Picture {
        val out = IntArray(width * height)
        for (y in 0 until height) for (x in 0 until width) out[(width - 1 - x) * height + y] = pixels[y * width + x]
        return Picture(height, width, out)
    }
}

/**
 * Where a line's picture is cut from: its pixel (x, y) is the screenshot's at ([x0], [y0]) plus
 * x along the line and y across it, the line turned by [angle] (radians, clockwise on the screen),
 * [width] by [height] pixels. How the text looks is measured [inset] pixels in from its edges.
 */
internal class Frame(val x0: Float, val y0: Float, val angle: Double, val width: Int, val height: Int, val inset: Int = 0) {
    private val cos = cos(angle).toFloat()
    private val sin = sin(angle).toFloat()

    fun x(x: Float, y: Float) = x0 + x * cos - y * sin
    fun y(x: Float, y: Float) = y0 + x * sin + y * cos

    /** The screenshot's box around the part of the line's picture from ([left], [top]) to ([right], [bottom]) */
    fun bounds(left: Float, top: Float, right: Float, bottom: Float): BoxF {
        val xs = floatArrayOf(x(left, top), x(right, top), x(left, bottom), x(right, bottom))
        val ys = floatArrayOf(y(left, top), y(right, top), y(left, bottom), y(right, bottom))
        return BoxF(xs.min(), ys.min(), xs.max(), ys.max())
    }

    /** [box] of the line's picture on the screenshot: as it is upright, centred where it is */
    fun upright(box: BoxF): BoxF {
        val cx = x(box.centerX, box.centerY)
        val cy = y(box.centerX, box.centerY)
        return BoxF(cx - box.width / 2, cy - box.height / 2, cx + box.width / 2, cy + box.height / 2)
    }

    /** The line's picture, cut out of [picture] */
    fun cut(picture: Picture): Picture {
        if (angle == 0.0 && x0 == floor(x0) && y0 == floor(y0)) return picture.crop(Box(x0.toInt(), y0.toInt(), x0.toInt() + width, y0.toInt() + height))
        val out = IntArray(width * height)
        for (y in 0 until height) for (x in 0 until width) out[y * width + x] = picture.at(x(x + 0.5f, y + 0.5f), y(x + 0.5f, y + 0.5f))
        return Picture(width, height, out)
    }

    companion object {
        fun of(box: Box) = Frame(box.left.toFloat(), box.top.toFloat(), 0.0, box.width, box.height)
    }
}

/** A model's output: its values, row by row, and its shape */
class Tensor(val values: FloatArray, val shape: LongArray)

/** A model to run on [input], floats in [shape] (batch, channels, height, width); its first output */
fun interface OcrModel {
    fun run(input: FloatArray, shape: LongArray): Tensor
}

/**
 * A line OCR read: its [text], where it is, each of its characters' positions (a box for each
 * UTF-16 char of [text], null for spaces) and whether it's a column of [vertical] text.
 * [confidence]: the model's, 0 to 1, of its characters on average. [look]: its colours and its
 * characters' ink, null if it has none.
 */
class OcrLine(val text: String, val bounds: Box, val characters: List<BoxF?>, val vertical: Boolean, val confidence: Float, val look: TextLook? = null) {
    /** The same line in a picture where this one's is [scale] times as big, its top left at ([dx], [dy]) */
    fun mapped(scale: Float, dx: Float, dy: Float): OcrLine {
        fun x(v: Float) = v * scale + dx
        fun y(v: Float) = v * scale + dy
        fun box(b: BoxF) = BoxF(x(b.left), y(b.top), x(b.right), y(b.bottom))
        return OcrLine(
            text,
            Box(floor(x(bounds.left.toFloat())).toInt(), floor(y(bounds.top.toFloat())).toInt(), ceil(x(bounds.right.toFloat())).toInt(), ceil(y(bounds.bottom.toFloat())).toInt()),
            characters.map { it?.let(::box) },
            vertical,
            confidence,
            look?.let { it.copy(glyphs = it.glyphs.map { glyph -> glyph?.let(::box) }, stroke = it.stroke * scale, outlineWidth = it.outlineWidth * scale) },
        )
    }
}

/**
 * PaddleOCR's PP-OCRv5 mobile models read a picture: [detector] finds the lines, as a map of how
 * likely each pixel is text, and [recognizer] reads each line, as which character is at each step
 * along it (CTC). Plain Kotlin, so the app (ONNX Runtime on Android) and core's tests (ONNX
 * Runtime on the JVM) run the same thing.
 *
 * Unlike ML Kit's, the detector finds a character standing alone (犇 as a picture's title), and
 * the recognizer knows rarer kanji (its 18,000 characters are Chinese and Japanese ones). What
 * Hiroi adds to PaddleOCR's own pipeline:
 * - The kanji only Chinese has can't be read ([characters]: 魉 is read as its next likeliest).
 * - A big glyph found in parts (a lone kanji's top and bottom) is one line ([merge]).
 * - A column of vertical text is read as the glyphs in it, cut apart at the gaps between them and
 *   laid out side by side as a line ([readColumn]): turned on its side as PaddleOCR does, it loses
 *   its small kana and punctuation (待って read as 待て, no 、。). Its glyphs' boxes are the
 *   characters' positions.
 * - A line's characters' positions are where the recognizer read them, between them where the
 *   picture has least ink ([readRow]).
 * - A row or column at a slant (a sign in a photo) is read from a picture of it turned upright,
 *   as PaddleOCR's own pipeline does for rows; its look ([TextLooks]) says how far it's turned.
 *   Whether it's turned enough for that is by how far its far end strays across it, so a long
 *   line is turned upright at a slighter slant than a short one.
 *
 * [characters] is the build's ocr/characters.txt (the root build.gradle.kts): the recognizer's
 * characters in its order, one a line, "+" before those it may read, "-" before the others.
 * [side]: how long the picture's longer side is for the detector (its own default is 960).
 */
class PaddleOcr(private val detector: OcrModel, private val recognizer: OcrModel, characters: String, private val side: Int = SIDE) {
    /** The recognizer's classes: 0 is the CTC blank, then the characters, then a space */
    private val classes: List<String>
    private val allowed: BooleanArray

    init {
        val lines = characters.split('\n').filter { it.length >= 2 }
        classes = listOf("") + lines.map { it.substring(1) } + listOf(" ")
        allowed = BooleanArray(classes.size) { i -> i == 0 || i == classes.size - 1 || lines[i - 1][0] == '+' }
    }

    /** [onFound]: where the lines are, as soon as they're found, before they're read (for what shows meanwhile) */
    fun read(picture: Picture, onFound: (List<Box>) -> Unit = {}): List<OcrLine> {
        val found = detect(picture)
        onFound(found.map { it.box })
        val slanted = found.filter { it.slant != null }
        val patches = found.filter { it.slant == null && it.patch != null }.associate { it.box to it.patch }
        val upright = merge(found.filter { it.slant == null }.map { it.box }).map { Found(it, null, patch = patches[it]) }
        val read = (upright + slanted).sortedWith(compareBy({ it.box.top }, { it.box.left })).map { found ->
            val (box, slant, column) = found
            found to when {
                slant != null && column -> readColumn(picture, slant)
                slant != null -> readRow(picture, slant)
                box.height >= box.width * VERTICAL -> readColumn(picture, Frame.of(box))
                else -> readRow(picture, Frame.of(box))
            }
        }
        // The lines long enough to say how far they're turned, for the short ones near them
        val guides = read.mapNotNull { (found, line) -> line?.takeIf { !short(found) && it.confidence >= MIN_CONFIDENCE && it.text.isNotBlank() } }
        return read.mapNotNull { (found, line) -> if (short(found)) readShort(picture, found, line, guides) else line }
            .filter { it.confidence >= MIN_CONFIDENCE && it.text.isNotBlank() }
    }

    /** Whether [found] is a word too short for its patch to say how far it's turned ([LONG], [LONG_COLUMN]) */
    private fun short(found: Found): Boolean {
        val box = found.box
        return found.patch != null && found.slant == null &&
            if (box.height > box.width) box.height < box.width * LONG_COLUMN else box.width < box.height * LONG
    }

    /**
     * A short word ([short]), read as the recognizer is surest of: upright ([line], as read), as
     * far turned as the lines nearest it ([guides], [NEAR] times its size away at most: a sign's
     * or a photo's lines are turned alike), which it's read as unless upright is surer by
     * [NEAR_MARGIN]; or, with no lines near it (a sticker on a photo), as far turned as its own
     * patch, if that's read about as surely as upright ([OWN_MARGIN]), and only if it's
     * [OWN_LONG] times as long as it's thick (a lone glyph's axis says nothing). Turned upright, it's a column if it's taller than wide ([VERTICAL]),
     * or taller and its patch's axis is upright.
     */
    private fun readShort(picture: Picture, found: Found, line: OcrLine?, guides: List<OcrLine>): OcrLine? {
        val patch = found.patch ?: return line
        val box = found.box
        val cx = (box.left + box.right) / 2.0
        val cy = (box.top + box.bottom) / 2.0
        val reach = NEAR * max(box.width, box.height)
        fun distance(other: OcrLine) = kotlin.math.hypot((other.bounds.left + other.bounds.right) / 2.0 - cx, (other.bounds.top + other.bounds.bottom) / 2.0 - cy)
        val near = guides.filter { distance(it) <= reach }.sortedBy(::distance).take(NEAR_LINES).map { (it.look?.angle ?: 0f).toDouble() }.sorted()
        val candidates = mutableListOf<Pair<Double, Float>>()
        near.getOrNull(near.size / 2)?.takeIf { abs(it) >= MIN_SLANT }?.let { candidates += Math.toRadians(it) to NEAR_MARGIN }
        // Its own axis only with no lines near it, which say better (a drawing's window read 口 turned
        // among upright speech bubbles), and if it's longer than wide: a lone glyph's says nothing
        // (猫 read surer turned 12°)
        val own = patch.slant
        val (across, down) = patch.extent(own)
        val long = if (patch.column) down >= across * OWN_LONG else across >= down * OWN_LONG
        if (near.isEmpty() && long && Math.toDegrees(abs(own)) in MIN_OWN_SLANT..MAX_SLANT) candidates += own to OWN_MARGIN
        var best = line
        var bestScore = line?.takeIf { it.text.isNotBlank() }?.confidence ?: 0f
        for ((angle, margin) in candidates) {
            val frame = patch.frame(angle) ?: continue
            // A column if it's clearly taller than wide, or taller and its patch's axis is upright (入口, short and grown)
            val column = frame.height >= frame.width * VERTICAL || patch.column && frame.height > frame.width
            val turned = (if (column) readColumn(picture, frame) else readRow(picture, frame)) ?: continue
            if (turned.text.isBlank()) continue
            val score = turned.confidence + margin
            if (score > bestScore) { best = turned; bestScore = score }
        }
        return best
    }

    /**
     * The lines in [area] of [picture] (an area marked by hand), read from it alone. The detector
     * looks for text in a picture at most [side] pixels long, so in a whole phone screen at 40%
     * of its size, where small text is too small to find; an area is read as it is and made
     * bigger ([zooms], as long as [MAX_AREA_SIDE] at most), and the reading the recognizer is
     * surest of kept. A margin around it shows the detector the edges of the text in it; lines
     * whose middle is outside it are left out. Where they are in [picture].
     */
    fun readArea(picture: Picture, area: Box, zooms: List<Float> = AREA_ZOOMS): List<OcrLine> {
        val inside = Box(max(0, area.left), max(0, area.top), min(picture.width, area.right), min(picture.height, area.bottom))
        if (inside.width < MIN_AREA || inside.height < MIN_AREA) return emptyList()
        val margin = max(MIN_AREA_MARGIN, min(inside.width, inside.height) / AREA_MARGIN)
        val around = Box(max(0, inside.left - margin), max(0, inside.top - margin), min(picture.width, inside.right + margin), min(picture.height, inside.bottom + margin))
        val cut = picture.crop(around)
        fun read(zoom: Float): List<OcrLine> {
            val bigger = if (zoom > 1f) cut.scaled((cut.width * zoom).roundToInt(), (cut.height * zoom).roundToInt()) else cut
            // Its own size over the zoom's rounded one, so the lines' edges land where they were
            val back = cut.width.toFloat() / bigger.width
            return read(bigger).map { it.mapped(back, around.left.toFloat(), around.top.toFloat()) }
                .filter { inside.contains((it.bounds.left + it.bounds.right) / 2, (it.bounds.top + it.bounds.bottom) / 2) }
        }
        val most = MAX_AREA_SIDE.toFloat() / max(cut.width, cut.height)
        // How sure the recognizer is of a reading, by its characters; nothing read, least of all
        fun sureness(lines: List<OcrLine>) =
            if (lines.isEmpty()) -1.0 else lines.sumOf { it.confidence.toDouble() * it.text.length } / max(1, lines.sumOf { it.text.length })
        return zooms.filter { it <= 1f || it <= most }.ifEmpty { listOf(1f) }.map(::read).maxBy(::sureness)
    }

    /**
     * A line the detector found: the [box] around it, and if it's at a slant, the picture of it
     * turned upright, a row's or a [column]'s (its picture's y down the column); else its [patch],
     * to turn it as other lines are, if it's too short to say ([readShort])
     */
    internal data class Found(val box: Box, val slant: Frame?, val column: Boolean = false, val patch: Patch? = null)

    /**
     * A patch of the detector's: its [members] (indexes into a map [w] wide), each [sx] by [sy] of
     * the picture's pixels; where its middle is, and its main [axis] (radians, clockwise from
     * across, -90° to 90°)
     */
    internal class Patch(private val members: IntArray, private val w: Int, private val sx: Double, private val sy: Double) {
        private val mx: Double
        private val my: Double
        val axis: Double

        init {
            var x = 0.0; var y = 0.0
            for (m in members) { x += (m % w + 0.5) * sx; y += (m / w + 0.5) * sy }
            mx = x / members.size; my = y / members.size
            var xx = 0.0; var yy = 0.0; var xy = 0.0
            for (m in members) {
                val dx = (m % w + 0.5) * sx - mx
                val dy = (m / w + 0.5) * sy - my
                xx += dx * dx; yy += dy * dy; xy += dx * dy
            }
            axis = 0.5 * atan2(2 * xy, xx - yy)
        }

        /** Whether its main axis is nearer upright than across */
        val column get() = abs(axis) > Math.PI / 4

        /** How far it's turned (radians, clockwise): a row's axis, or how far a column's is from pointing down */
        val slant get() = if (!column) axis else if (axis > 0) axis - Math.PI / 2 else axis + Math.PI / 2

        /** Where it reaches, turned upright by [angle] about its middle: from u0 to u1 across, v0 to v1 down */
        private fun reach(angle: Double): DoubleArray {
            val c = cos(angle)
            val s = sin(angle)
            var u0 = Double.MAX_VALUE; var u1 = -Double.MAX_VALUE; var v0 = Double.MAX_VALUE; var v1 = -Double.MAX_VALUE
            for (m in members) {
                val dx = (m % w + 0.5) * sx - mx
                val dy = (m / w + 0.5) * sy - my
                val u = dx * c + dy * s
                val v = -dx * s + dy * c
                u0 = min(u0, u); u1 = max(u1, u); v0 = min(v0, v); v1 = max(v1, v)
            }
            return doubleArrayOf(u0, u1, v0, v1)
        }

        /** How far it reaches across and down when turned upright by [angle] */
        fun extent(angle: Double): Pair<Double, Double> = reach(angle).let { (u0, u1, v0, v1) -> (u1 - u0 + sx) to (v1 - v0 + sy) }

        /** Turned upright by [angle], grown as PaddleOCR grows a line; null if that's too small to read */
        fun frame(angle: Double): Frame? {
            val c = cos(angle)
            val s = sin(angle)
            val (u0, u1, v0, v1) = reach(angle)
            val across = u1 - u0 + sx
            val down = v1 - v0 + sy
            val grow = across * down * UNCLIP / (2.0 * (across + down))
            val left = u0 - sx / 2 - grow
            val top = v0 - sy / 2 - grow
            val width = (across + 2 * grow).roundToInt()
            val height = (down + 2 * grow).roundToInt()
            if (width < 5 || height < 5) return null
            // How it looks is measured nearer the text: grown as much, a short word's picture
            // reaches past the sign it's on (a sign's frame, a light sign taken for a shadow)
            return Frame((mx + left * c - top * s).toFloat(), (my + left * s + top * c).toFloat(), angle, width, height, (grow * LOOK_INSET).toInt())
        }
    }

    /**
     * The lines: the pixels the detector takes for text, by the patches they make, grown as
     * PaddleOCR grows them. A patch much longer than thick, at a slant (its pixels' main axis),
     * is a row or column turned by that much.
     */
    internal fun detect(picture: Picture): List<Found> {
        val scale = min(1.0, side / max(picture.width, picture.height).toDouble())
        val w = max(32, (picture.width * scale / 32).roundToInt() * 32)
        val h = max(32, (picture.height * scale / 32).roundToInt() * 32)
        val scaled = picture.scaled(w, h)
        val input = FloatArray(3 * w * h)
        // Blue, green, red, as PaddleOCR reads pictures (OpenCV), with ImageNet's mean and deviation in that order
        for (c in 0 until 3) {
            val shift = c * 8
            val mean = MEAN[c]
            val std = STD[c]
            for (i in 0 until w * h) input[c * w * h + i] = (((scaled.pixels[i] shr shift) and 0xff) / 255f - mean) / std
        }
        val probability = detector.run(input, longArrayOf(1, 3, h.toLong(), w.toLong())).values
        val seen = BooleanArray(w * h)
        val stack = IntArray(w * h)
        val members = IntArray(w * h)
        val boxes = mutableListOf<Found>()
        val sx = picture.width / w.toDouble()
        val sy = picture.height / h.toDouble()
        for (start in 0 until w * h) {
            if (seen[start] || probability[start] <= TEXT) continue
            var top = 0
            stack[top++] = start
            seen[start] = true
            var left = w; var up = h; var right = 0; var down = 0
            var sum = 0.0
            var count = 0
            while (top > 0) {
                val i = stack[--top]
                members[count] = i
                val x = i % w
                val y = i / w
                left = min(left, x); right = max(right, x); up = min(up, y); down = max(down, y)
                sum += probability[i]
                count++
                if (x > 0 && !seen[i - 1] && probability[i - 1] > TEXT) { seen[i - 1] = true; stack[top++] = i - 1 }
                if (x < w - 1 && !seen[i + 1] && probability[i + 1] > TEXT) { seen[i + 1] = true; stack[top++] = i + 1 }
                if (y > 0 && !seen[i - w] && probability[i - w] > TEXT) { seen[i - w] = true; stack[top++] = i - w }
                if (y < h - 1 && !seen[i + w] && probability[i + w] > TEXT) { seen[i + w] = true; stack[top++] = i + w }
            }
            val bw = right - left + 1
            val bh = down - up + 1
            if (min(bw, bh) < 3 || sum / count < BOX_SCORE) continue
            // The detector marks a line's middle; PaddleOCR grows it by area × 1.5 / perimeter
            val grow = bw * bh * UNCLIP / (2.0 * (bw + bh))
            val box = Box(
                ((left - grow) * sx).toInt().coerceAtLeast(0),
                ((up - grow) * sy).toInt().coerceAtLeast(0),
                ((right + 1 + grow) * sx).toInt().coerceAtMost(picture.width),
                ((down + 1 + grow) * sy).toInt().coerceAtMost(picture.height),
            )
            if (box.width < 5 || box.height < 5) continue
            val patch = if (count >= 20) Patch(members.copyOf(count), w, sx, sy) else null
            boxes += patch?.let { slant(picture, it) }?.let { (frame, column) -> Found(box, frame, column) } ?: Found(box, null, patch = patch)
        }
        return boxes
    }

    /**
     * The row or column [patch] is, turned upright, and whether it's a column, if
     * it's at a slant: much longer than thick ([LONG], [LONG_COLUMN]), turned by [MAX_SLANT] at
     * most, and enough that its far end strays across it by [DRIFT] of its thickness (and by
     * [MIN_SLANT] at least). Grown as PaddleOCR grows a line. A column's main axis is near
     * upright: it's turned by that axis's slant from upright, its picture's x across it, or by
     * as much as the gaps between its glyphs in [picture] say ([columnSlant]).
     */
    private fun slant(picture: Picture, patch: Patch): Pair<Frame, Boolean>? {
        val column = patch.column
        /** The patch turned upright by [angle], if it's a line turned enough to read so */
        fun frame(angle: Double): Frame? {
            val degrees = Math.toDegrees(abs(angle))
            if (degrees < MIN_SLANT || degrees > MAX_SLANT) return null
            val (across, down) = patch.extent(angle)
            val length = if (column) down else across
            val thickness = if (column) across else down
            if (length < thickness * (if (column) LONG_COLUMN else LONG)) return null
            if (length * abs(sin(angle)) < thickness * DRIFT) return null
            return patch.frame(angle)
        }
        val estimate = frame(patch.slant) ?: return null
        if (!column) return estimate to false
        val angle = columnSlant(picture, estimate)
        return (if (angle == estimate.angle) estimate else frame(angle))?.let { it to true }
    }

    /**
     * How far the column of text in [estimate] (its patch turned upright by its main axis) of
     * [picture] is turned (radians, clockwise): as much as [estimate] or near it, where its ink is
     * sharpest, both along it (clear gaps between its glyphs, rows without ink) and across it
     * (straight sides), if that's clearly sharper than upright ([COLUMN_GAIN]); else upright. A
     * patch's axis is no sure guide to a column's slant: a column of kana narrower than its
     * kanji, or ending in 、 or ……, which sit to one side, has a patch at a slant.
     */
    private fun columnSlant(picture: Picture, estimate: Frame): Double {
        // Wider than the column, so its glyphs aren't cut off where [estimate] is off
        val pad = estimate.width * COLUMN_PAD
        val crop = Frame(
            estimate.x0 - pad * cos(estimate.angle).toFloat(), estimate.y0 - pad * sin(estimate.angle).toFloat(),
            estimate.angle, (estimate.width + 2 * pad).roundToInt(), estimate.height,
        ).cut(picture)
        val ink = Ink(crop)
        ink.dropTouchingSides()
        val xs = ArrayList<Float>()
        val ys = ArrayList<Float>()
        for (i in ink.mask.indices) if (ink.mask[i]) { xs += i % crop.width + 0.5f - crop.width / 2f; ys += i / crop.width + 0.5f - crop.height / 2f }
        if (xs.isEmpty()) return 0.0
        // How sharp the ink is turned by [turn] more: the sums of the squares of how much of it is in each row along the column and each across it
        val half = (crop.width + crop.height) / 2 + 1
        val rows = IntArray(2 * half)
        val across = IntArray(2 * half)
        fun sharpness(turn: Double): Double {
            rows.fill(0)
            across.fill(0)
            val c = cos(turn).toFloat()
            val s = sin(turn).toFloat()
            for (k in xs.indices) {
                rows[(half - xs[k] * s + ys[k] * c).toInt().coerceIn(0, rows.size - 1)]++
                across[(half + xs[k] * c + ys[k] * s).toInt().coerceIn(0, across.size - 1)]++
            }
            return rows.sumOf { it.toDouble() * it } * across.sumOf { it.toDouble() * it }
        }
        val step = Math.toRadians(COLUMN_STEP)
        val best = (-COLUMN_STEPS..COLUMN_STEPS).map { estimate.angle + it * step }.filter { Math.toDegrees(abs(it)) <= MAX_SLANT }
            .maxByOrNull { sharpness(it - estimate.angle) } ?: return 0.0
        return if (sharpness(best - estimate.angle) >= sharpness(-estimate.angle) * COLUMN_GAIN) best else 0.0
    }

    /** One line of horizontal text, cut out of [picture] as [frame] says: its characters where the recognizer read them */
    private fun readRow(picture: Picture, frame: Frame): OcrLine? {
        val crop = frame.cut(picture)
        val (read, steps) = recognize(crop)
        if (read.isEmpty()) return null
        val ink = Ink(crop)
        val profile = IntArray(crop.width) { x -> (0 until crop.height).count { y -> ink.mask[y * crop.width + x] } }
        val firstInk = profile.indexOfFirst { it > 0 }.takeIf { it >= 0 } ?: 0
        val lastInk = profile.indexOfLast { it > 0 }.takeIf { it >= 0 } ?: (crop.width - 1)
        val centres = read.map { (it.first + it.last + 1) / 2f * crop.width / steps }
        val pitch = if (centres.size > 1) (centres.last() - centres.first()) / (centres.size - 1) else crop.height.toFloat()
        // Between two characters, the column with least ink, the one nearest the middle of those
        val edges = FloatArray(read.size + 1)
        edges[0] = max(firstInk.toFloat(), centres.first() - pitch).coerceAtMost(centres.first())
        edges[read.size] = min(lastInk + 1f, centres.last() + pitch).coerceAtLeast(centres.last())
        for (i in 1 until read.size) {
            val from = centres[i - 1].toInt()
            val to = max(from, centres[i].toInt())
            val middle = (centres[i - 1] + centres[i]) / 2
            var best = middle
            var bestCost = Float.MAX_VALUE
            for (x in from..min(to, crop.width - 1)) {
                val cost = profile[x] + abs(x + 0.5f - middle) / max(1f, pitch) * 0.5f
                if (cost < bestCost) { bestCost = cost; best = x + 0.5f }
            }
            edges[i] = best
        }
        // Each character's ink, not a neighbouring line's strokes reaching into the box from above or below
        ink.dropTouchingTopAndBottom()
        val text = StringBuilder()
        val characters = mutableListOf<BoxF?>()
        val cells = mutableListOf<IntArray?>()
        val alternatives = mutableListOf<List<String>>()
        read.forEachIndexed { i, character ->
            text.append(character.text)
            val position = if (character.text.isBlank()) null else frame.bounds(edges[i], 0f, edges[i + 1], crop.height.toFloat())
            val cell = if (position == null) null else intArrayOf(edges[i].toInt(), ceil(edges[i + 1]).toInt(), 0, crop.height)
            repeat(character.text.length) { characters += position; cells += cell; alternatives += character.alternatives }
        }
        val look = looks(ink, cells, sides = false, frame.inset)?.let { look ->
            look.copy(glyphs = look.glyphs.map { it?.let(frame::upright) }, angle = Math.toDegrees(frame.angle).toFloat(), alternatives = alternatives)
        }
        return OcrLine(text.toString(), bounds(picture, frame), characters, vertical = false, read.map { it.probability }.average().toFloat(), look)
    }

    /**
     * How the text whose [ink] it is looks ([TextLooks]), its characters in [cells], measured
     * [inset] pixels in from its picture's edges; its glyphs where they are in the picture
     */
    private fun looks(ink: Ink, cells: List<IntArray?>, sides: Boolean, inset: Int): TextLook? {
        val picture = ink.forLooks()
        val others = ink.othersForLooks()
        val w = picture.width
        if (inset <= 0 || w <= 4 * inset || picture.height <= 4 * inset) return TextLooks.measure(picture, ink.mask, others, ink.background, cells, sides)
        val box = Box(inset, inset, w - inset, picture.height - inset)
        fun inner(a: BooleanArray) = BooleanArray(box.width * box.height) { i -> a[(inset + i / box.width) * w + inset + i % box.width] }
        val moved = cells.map { cell ->
            cell?.let {
                intArrayOf(
                    (it[0] - inset).coerceIn(0, box.width), (it[1] - inset).coerceIn(0, box.width),
                    (it[2] - inset).coerceIn(0, box.height), (it[3] - inset).coerceIn(0, box.height),
                )
            }
        }
        return TextLooks.measure(picture.crop(box), inner(ink.mask), inner(others), ink.background, moved, sides)?.let { look ->
            look.copy(glyphs = look.glyphs.map { g -> g?.let { BoxF(it.left + inset, it.top + inset, it.right + inset, it.bottom + inset) } })
        }
    }

    /** The box around [frame]'s line, inside [picture] */
    private fun bounds(picture: Picture, frame: Frame): Box {
        val all = frame.bounds(0f, 0f, frame.width.toFloat(), frame.height.toFloat())
        return Box(
            all.left.toInt().coerceAtLeast(0), all.top.toInt().coerceAtLeast(0),
            ceil(all.right).toInt().coerceAtMost(picture.width), ceil(all.bottom).toInt().coerceAtMost(picture.height),
        )
    }

    /**
     * One column of vertical text, read as its glyphs laid out side by side. The column's ink is
     * cut into glyphs at the rows without any: strokes closer together than a glyph is wide
     * (三's, 待's) are one glyph, small kana and punctuation one of their own. Ink touching the
     * column's left or right edge isn't its (a speech bubble's outline). ー, 〜 and ︙, which
     * stand on end in a column, are turned to lie as they do in a line. Cut out of [picture] as
     * [frame] says, upright.
     *
     * Glyphs with a pale part (a radical in light blue or grey) are only ink where they're dark, so
     * the column is cut and drawn without the pale parts (16% of a test page's characters read). If
     * the column's ink less unlike its background ([PALE_INK]) is cut otherwise, and some of it is
     * apart from the darker ink ([paleShare]: a stroke's soft edge or a JPEG's ringing around it
     * is beside it), the column is read with that ink too, and that reading kept if the
     * recognizer is sure of it ([PALE_SURE]) and surer than of the other by [PALE_MARGIN]: an
     * inscription on a stone in a photo, all of it pale, read no better than half sure with it. A column without pale parts is read once, as
     * before, and only scanned once more for them (a few milliseconds a screen on the emulator).
     */
    private fun readColumn(picture: Picture, frame: Frame): OcrLine? {
        val crop = frame.cut(picture)
        val ink = Ink(crop)
        ink.dropTouchingSides()
        val dark = layout(crop.width, crop.height, ink.mask)
        val pale = paleMask(crop, ink.background)
        val line = readColumn(picture, crop, frame, ink)
        if (dark == null || cutAlike(dark, layout(crop.width, crop.height, pale)) || paleShare(crop.width, ink.mask, pale) < PALE_SHARE) return line
        val paler = Ink(crop, PALE_INK)
        paler.dropTouchingSides()
        val read = line?.takeIf { it.text.isNotBlank() }
        val readPaler = readColumn(picture, crop, frame, paler)?.takeIf { it.text.isNotBlank() }
        if (readPaler == null || readPaler.confidence < PALE_SURE) return line
        return if (read == null || readPaler.confidence > read.confidence + PALE_MARGIN) readPaler else read
    }

    /**
     * Where a column's ink ([mask], [w] by [h] pixels) is: its first and last column of ink (x0,
     * x1), how many glyphs it's cut into (as [readColumn] cuts them), how many rows have ink and
     * how many runs of them. Null without any ink.
     */
    private fun layout(w: Int, h: Int, mask: BooleanArray): IntArray? {
        var x0 = w
        var x1 = -1
        val rows = BooleanArray(h)
        for (y in 0 until h) {
            val row = y * w
            for (x in 0 until w) if (mask[row + x]) {
                rows[y] = true
                if (x < x0) x0 = x
                if (x > x1) x1 = x
            }
        }
        if (x1 < 0) return null
        x1++
        var glyphs = 0
        var runs = 0
        var inked = 0
        var glyphStart = -1
        var y = 0
        while (y < h) {
            if (!rows[y]) { y++; continue }
            val start = y
            while (y < h && rows[y]) y++
            runs++
            inked += y - start
            if (glyphStart < 0 || y - glyphStart > (x1 - x0) * GLYPH_SPAN) { glyphs++; glyphStart = start }
        }
        return intArrayOf(x0, x1, glyphs, inked, runs)
    }

    /**
     * Whether a column's ink cut as [dark] and its paler ink cut as [pale] ([layout]) are cut
     * alike: as many glyphs, as wide (an eighth of its width either way), and no more rows of ink
     * than a stroke's soft edges add (a row above and below each run)
     */
    private fun cutAlike(dark: IntArray, pale: IntArray?): Boolean {
        if (pale == null) return true
        val slack = max(1, (dark[1] - dark[0]) / 8)
        return dark[2] == pale[2] && abs(dark[0] - pale[0]) <= slack && abs(dark[1] - pale[1]) <= slack && pale[3] <= dark[3] + 2 * dark[4] + slack
    }

    /**
     * [crop]'s pixels more than [PALE_INK] unlike [background] (the largest difference of a
     * channel, as [Ink]'s), without those connected to its left or right edge
     */
    private fun paleMask(crop: Picture, background: Int): BooleanArray {
        val w = crop.width
        val h = crop.height
        val pixels = crop.pixels
        val br = (background shr 16) and 0xff
        val bg = (background shr 8) and 0xff
        val bb = background and 0xff
        val mask = BooleanArray(pixels.size)
        for (i in pixels.indices) {
            val p = pixels[i]
            mask[i] = abs(((p shr 16) and 0xff) - br) > PALE_INK || abs(((p shr 8) and 0xff) - bg) > PALE_INK || abs((p and 0xff) - bb) > PALE_INK
        }
        val stack = IntArray(pixels.size)
        var top = 0
        for (y in 0 until h) {
            val left = y * w
            if (mask[left]) { mask[left] = false; stack[top++] = left }
            val right = left + w - 1
            if (mask[right]) { mask[right] = false; stack[top++] = right }
        }
        while (top > 0) {
            val i = stack[--top]
            val cx = i % w
            val cy = i / w
            for (dy in -1..1) {
                val ny = cy + dy
                if (ny < 0 || ny >= h) continue
                for (dx in -1..1) {
                    val nx = cx + dx
                    if (nx < 0 || nx >= w) continue
                    val j = ny * w + nx
                    if (mask[j]) { mask[j] = false; stack[top++] = j }
                }
            }
        }
        return mask
    }

    /**
     * How much pale ink there is apart from the ink: the pixels only [pale] has, with none of
     * [dark]'s within [PALE_REACH] pixels, as a share of [dark]'s pixels ([w] wide). A glyph's pale
     * part is apart from its dark strokes; a stroke's soft edge, or a JPEG's ringing, is beside them.
     */
    private fun paleShare(w: Int, dark: BooleanArray, pale: BooleanArray): Float {
        val h = dark.size / w
        // The dark ink grown by PALE_REACH, across, then down
        val across = BooleanArray(dark.size)
        for (y in 0 until h) {
            var last = -PALE_REACH - 1
            for (x in 0 until w) { if (dark[y * w + x]) last = x; if (x - last <= PALE_REACH) across[y * w + x] = true }
            last = w + PALE_REACH
            for (x in w - 1 downTo 0) { if (dark[y * w + x]) last = x; if (last - x <= PALE_REACH) across[y * w + x] = true }
        }
        val near = BooleanArray(h)
        var apart = 0
        var inked = 0
        for (x in 0 until w) {
            near.fill(false)
            var last = -PALE_REACH - 1
            for (y in 0 until h) { if (across[y * w + x]) last = y; if (y - last <= PALE_REACH) near[y] = true }
            last = h + PALE_REACH
            for (y in h - 1 downTo 0) { if (across[y * w + x]) last = y; if (last - y <= PALE_REACH) near[y] = true }
            for (y in 0 until h) {
                val i = y * w + x
                if (dark[i]) inked++ else if (pale[i] && !near[y]) apart++
            }
        }
        return if (inked == 0) 0f else apart.toFloat() / inked
    }

    /** The column cut out of [picture] as [crop], read with [ink] (without what touches the column's sides) */
    private fun readColumn(picture: Picture, crop: Picture, frame: Frame, ink: Ink): OcrLine? {
        val w = crop.width
        val columns = (0 until w).filter { x -> (0 until crop.height).any { y -> ink.mask[y * w + x] } }
        if (columns.isEmpty()) return null
        val x0 = columns.first()
        val x1 = columns.last() + 1
        val glyph = x1 - x0
        val rows = BooleanArray(crop.height) { y -> (x0 until x1).any { x -> ink.mask[y * w + x] } }
        // Runs of rows with ink, then glyphs of runs
        val runs = mutableListOf<IntRange>()
        var y = 0
        while (y < crop.height) {
            if (!rows[y]) { y++; continue }
            val start = y
            while (y < crop.height && rows[y]) y++
            runs += start until y
        }
        // How big a glyph is, for which strokes are one's: the column's width; turned upright, the
        // widest run's, since what's left of its slant widens the column (い would take う's dot)
        val size = if (frame.angle == 0.0) glyph
        else runs.maxOf { run -> (x0 until x1).count { x -> run.any { yy -> ink.mask[yy * w + x] } } }
        val cells = mutableListOf<MutableList<IntRange>>()
        for (run in runs) {
            val cell = cells.lastOrNull()
            if (cell != null && run.last + 1 - cell.first().first <= size * GLYPH_SPAN) cell += run else cells += mutableListOf(run)
        }
        val pad = max(2, glyph / 4)
        val gap = max(1, glyph / 8)
        val height = glyph + 2 * pad
        val width = 2 * pad + cells.size * glyph + (cells.size - 1) * gap
        val line = IntArray(width * height) { ink.background }
        cells.forEachIndexed { k, cell ->
            val top = cell.first().first
            val bottom = cell.last().last + 1
            var part = Picture(glyph, bottom - top, IntArray(glyph * (bottom - top)) { i ->
                val px = x0 + i % glyph
                val py = top + i / glyph
                // Read with paler ink, the glyph keeps all its pixels but others' (a stroke's softest edge too)
                if (ink.mask[py * w + px] || ink.threshold < INK && !ink.dropped[py * w + px]) crop[px, py] else ink.background
            })
            val inkWidth = (0 until glyph).count { x -> (top until bottom).any { yy -> ink.mask[yy * w + x0 + x] } }
            val runHeights = cell.map { it.last - it.first + 1 }
            // Not a glyph on its own: a lone bar is more likely 1 or | (a count beside an icon) than ー
            if (cells.size > 1 && inkWidth > 0 && bottom - top >= inkWidth * THIN && runHeights.max() < 2 * runHeights.min()) part = part.turnedLeft()
            if (part.width > glyph || part.height > glyph) {
                val f = glyph / max(part.width, part.height).toFloat()
                part = part.scaled(max(1, (part.width * f).toInt()), max(1, (part.height * f).toInt()))
            }
            val cellX = pad + k * (glyph + gap)
            // Small kana and punctuation sit low in a line, as in horizontal text
            val small = max(part.width, part.height) < glyph * SMALL
            val px = if (small) cellX + (glyph - part.width) / 4 else cellX + (glyph - part.width) / 2
            val py = if (small) pad + glyph - part.height else pad + (glyph - part.height) / 2
            for (yy in 0 until part.height) for (xx in 0 until part.width) line[(py + yy) * width + px + xx] = part[xx, yy]
        }
        val (read, steps) = recognize(Picture(width, height, line))
        if (read.isEmpty()) return null
        val text = StringBuilder()
        val characters = mutableListOf<BoxF?>()
        val glyphCells = mutableListOf<IntArray?>()
        val alternatives = mutableListOf<List<String>>()
        for (character in read) {
            val x = (character.first + character.last + 1) / 2f * width / steps
            val k = ((x - pad) / (glyph + gap)).toInt().coerceIn(0, cells.size - 1)
            val value = VERTICAL_FORMS[character.text] ?: character.text
            text.append(value)
            val position = if (value.isBlank()) null
            else frame.bounds(x0.toFloat(), cells[k].first().first.toFloat(), x1.toFloat(), (cells[k].last().last + 1).toFloat())
            val cell = if (position == null) null else intArrayOf(x0, x1, cells[k].first().first, cells[k].last().last + 1)
            val others = character.alternatives.map { VERTICAL_FORMS[it] ?: it }
            repeat(value.length) { characters += position; glyphCells += cell; alternatives += others }
        }
        val look = looks(ink, glyphCells, sides = true, frame.inset)?.let { look ->
            look.copy(glyphs = look.glyphs.map { it?.let(frame::upright) }, angle = Math.toDegrees(frame.angle).toFloat(), alternatives = alternatives)
        }
        return OcrLine(text.toString(), bounds(picture, frame), characters, vertical = true, read.map { it.probability }.average().toFloat(), look)
    }

    /**
     * A character the recognizer read, from step [first] to [last] along the line; [alternatives]
     * the other characters likeliest there, likeliest first ([ALTERNATIVES] at most)
     */
    private class Read(val text: String, val first: Int, var last: Int, val probability: Float) {
        /** Each other class's best probability over the steps read as this one */
        val others = HashMap<Int, Float>()
        var alternatives: List<String> = emptyList()
    }

    /** The characters read in [line], and how many steps the recognizer took along it */
    private fun recognize(line: Picture): Pair<List<Read>, Int> {
        val w = max(16, ceil(REC_HEIGHT.toDouble() * line.width / line.height).toInt())
        val scaled = line.scaled(w, REC_HEIGHT)
        val input = FloatArray(3 * w * REC_HEIGHT)
        for (c in 0 until 3) {
            val shift = c * 8
            for (i in 0 until w * REC_HEIGHT) input[c * w * REC_HEIGHT + i] = (((scaled.pixels[i] shr shift) and 0xff) / 255f - 0.5f) / 0.5f
        }
        val output = recognizer.run(input, longArrayOf(1, 3, REC_HEIGHT.toLong(), w.toLong()))
        val steps = output.shape[1].toInt()
        val count = output.shape[2].toInt()
        return decode(output.values, steps, count) to steps
    }

    /**
     * CTC: at each step the likeliest class it may read; repeats are one character, blanks none.
     * Each character's alternatives: the other classes likeliest at its steps, each at least
     * [MIN_ALTERNATIVE] likely somewhere there.
     */
    private fun decode(values: FloatArray, steps: Int, count: Int): List<Read> {
        val read = mutableListOf<Read>()
        var previous = 0
        val classCount = min(count, classes.size)
        for (t in 0 until steps) {
            var best = 0
            var probability = -1f
            for (k in 0 until classCount) {
                val p = values[t * count + k]
                if (p > probability && allowed[k]) { probability = p; best = k }
            }
            if (best != 0 && best == previous) read.last().last = t
            else if (best != 0) read += Read(classes[best], t, t, probability)
            previous = best
            if (best == 0) continue
            val current = read.last()
            for (k in 1 until classCount - 1) {
                val p = values[t * count + k]
                if (k != best && p >= MIN_ALTERNATIVE && allowed[k] && p > (current.others[k] ?: 0f)) current.others[k] = p
            }
        }
        for (character in read) {
            character.alternatives = character.others.entries.sortedByDescending { it.value }.map { classes[it.key] }
                .filter { it != character.text && it.isNotBlank() }.distinct().take(ALTERNATIVES)
        }
        return read
    }

    /**
     * Where a picture of text has ink: the pixels unlike its edges' usual colour (by more than
     * [threshold] in a channel); or, where that's
     * most of it ([INK_SHARE]) and mostly of one colour ([SIGN_SHARE]: the picture reaches past the
     * sign the text is on, whose colour is then no edge's) filling the box around it
     * ([SIGN_FILL]), unlike that colour, without what touches the edges (around the sign).
     * Outlined text on a gradient is mostly ink too, but its fill is only its strokes.
     */
    private class Ink(private val picture: Picture, val threshold: Int = INK) {
        val background: Int
        val mask: BooleanArray

        /** The ink left out as not the line's ([dropTouchingSides], [dropTouchingTopAndBottom]) */
        val dropped = BooleanArray(picture.pixels.size)

        /** Whether the text is on a sign that the picture reaches past */
        var onSign = false
            private set

        /** What's around the sign, if [onSign], and the sign's own pixels' colours */
        private val around = BooleanArray(picture.pixels.size)
        private var signColours = IntArray(0)
        private val red: Int
        private val green: Int
        private val blue: Int

        init {
            val w = picture.width
            val h = picture.height
            val edge = IntArray(2 * w + 2 * h)
            for (x in 0 until w) { edge[2 * x] = picture[x, 0]; edge[2 * x + 1] = picture[x, h - 1] }
            for (y in 0 until h) { edge[2 * w + 2 * y] = picture[0, y]; edge[2 * w + 2 * y + 1] = picture[w - 1, y] }
            fun median(shift: Int) = IntArray(edge.size) { (edge[it] shr shift) and 0xff }.apply { sort() }[edge.size / 2]
            fun unlike(r: Int, g: Int, b: Int) = BooleanArray(picture.pixels.size) { i ->
                val p = picture.pixels[i]
                abs(((p shr 16) and 0xff) - r) > threshold || abs(((p shr 8) and 0xff) - g) > threshold || abs((p and 0xff) - b) > threshold
            }
            var r = median(16)
            var g = median(8)
            var b = median(0)
            var unlike = unlike(r, g, b)
            val inked = unlike.count { it }
            if (inked > unlike.size * INK_SHARE) {
                // Its commonest colour, by 16 levels a channel, and that colour's middle from its pixels
                fun bin(p: Int) = ((p shr 20) and 0xf) shl 8 or (((p shr 12) and 0xf) shl 4) or ((p shr 4) and 0xf)
                val counts = IntArray(4096)
                for (i in unlike.indices) if (unlike[i]) counts[bin(picture.pixels[i])]++
                val common = counts.indices.maxBy { counts[it] }
                var sr = 0L; var sg = 0L; var sb = 0L; var m = 0
                for (i in unlike.indices) {
                    val p = picture.pixels[i]
                    if (!unlike[i] || bin(p) != common) continue
                    sr += (p shr 16) and 0xff; sg += (p shr 8) and 0xff; sb += p and 0xff; m++
                }
                val cr = (sr / m).toInt(); val cg = (sg / m).toInt(); val cb = (sb / m).toInt()
                // The pixels of about that colour (a photo's or a JPEG's straddle levels); a sign fills
                // the box around them, but for the text on it; a text's fill, its strokes only
                var x0 = w; var x1 = -1; var y0 = h; var y1 = -1
                var n = 0
                for (i in unlike.indices) {
                    val p = picture.pixels[i]
                    if (!unlike[i] || abs(((p shr 16) and 0xff) - cr) > SIGN_NEAR || abs(((p shr 8) and 0xff) - cg) > SIGN_NEAR || abs((p and 0xff) - cb) > SIGN_NEAR) continue
                    n++
                    x0 = min(x0, i % w); x1 = max(x1, i % w); y0 = min(y0, i / w); y1 = max(y1, i / w)
                }
                if (n >= inked * SIGN_SHARE && n >= (x1 - x0 + 1) * (y1 - y0 + 1) * SIGN_FILL) {
                    signColours = IntArray(n)
                    var k = 0
                    for (i in unlike.indices) {
                        val p = picture.pixels[i]
                        if (unlike[i] && abs(((p shr 16) and 0xff) - cr) <= SIGN_NEAR && abs(((p shr 8) and 0xff) - cg) <= SIGN_NEAR && abs((p and 0xff) - cb) <= SIGN_NEAR) signColours[k++] = p
                    }
                    r = cr; g = cg; b = cb
                    unlike = unlike(r, g, b)
                    onSign = true
                }
            }
            red = r
            green = g
            blue = b
            background = (0xff shl 24) or (red shl 16) or (green shl 8) or blue
            mask = unlike
            if (onSign) {
                drop((0 until w).flatMap { x -> listOf(x, (h - 1) * w + x) } + (0 until h).flatMap { y -> listOf(y * w, y * w + w - 1) })
                dropped.copyInto(around)
            }
        }

        /**
         * The picture as [TextLooks] should see it: on a sign, what's around the sign painted with
         * the sign's pixels (as unevenly coloured as it is in a photo or a JPEG), so the sign is
         * what's around the text, not what stands out from the picture
         */
        fun forLooks(): Picture = if (!onSign) picture
        else Picture(picture.width, picture.height, IntArray(picture.pixels.size) { i -> if (around[i]) signColours[i % signColours.size] else picture.pixels[i] })

        /** The ink left out as another line's, for [TextLooks]: not what's around a sign, which [forLooks] paints as the sign */
        fun othersForLooks(): BooleanArray = if (!onSign) dropped else BooleanArray(dropped.size) { dropped[it] && !around[it] }

        /** Leaves out the ink that touches the left or right edge */
        fun dropTouchingSides() = drop((0 until picture.height).flatMap { y -> listOf(y * picture.width, y * picture.width + picture.width - 1) })

        /** Leaves out the ink that touches the top or bottom edge */
        fun dropTouchingTopAndBottom() = drop((0 until picture.width).flatMap { x -> listOf(x, (picture.height - 1) * picture.width + x) })

        /**
         * The text's colours, its ink's and the [background]'s: the ink's is the median, channel
         * by channel, of the half of its pixels least like the background (not those blending into
         * it at a stroke's edge). Null without any ink.
         */
        fun colors(): Pair<Int, Int>? {
            val pixels = picture.pixels
            fun distance(p: Int) = abs(((p shr 16) and 0xff) - red) + abs(((p shr 8) and 0xff) - green) + abs((p and 0xff) - blue)
            val distances = IntArray(3 * 255 + 1)
            var inked = 0
            for (i in mask.indices) if (mask[i]) { distances[distance(pixels[i])]++; inked++ }
            if (inked == 0) return null
            // The median distance: half the ink is at least as far from the background
            var threshold = distances.size - 1
            var count = 0
            while (threshold > 0 && count + distances[threshold] <= inked / 2) count += distances[threshold--]
            val channels = Array(3) { IntArray(256) }
            var strong = 0
            for (i in mask.indices) {
                if (!mask[i] || distance(pixels[i]) < threshold) continue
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
            return ink to background
        }

        /** Leaves out the ink connected to the pixels [starts] */
        private fun drop(starts: List<Int>) {
            val w = picture.width
            val h = picture.height
            val seen = BooleanArray(mask.size)
            val stack = IntArray(mask.size)
            for (start in starts) {
                if (!mask[start] || seen[start]) continue
                var top = 0
                stack[top++] = start
                seen[start] = true
                while (top > 0) {
                    val i = stack[--top]
                    mask[i] = false
                    dropped[i] = true
                    val cx = i % w
                    val cy = i / w
                    for (dy in -1..1) for (dx in -1..1) {
                        val nx = cx + dx
                        val ny = cy + dy
                        if (nx < 0 || ny < 0 || nx >= w || ny >= h) continue
                        val j = ny * w + nx
                        if (mask[j] && !seen[j]) { seen[j] = true; stack[top++] = j }
                    }
                }
            }
        }
    }

    companion object {
        /** [picture]'s ink's colour and its background's ([Ink.colors]) */
        internal fun colors(picture: Picture) = Ink(picture).colors()

        const val SIDE = 960

        /**
         * An area read by hand is read at these sizes, and made at most [MAX_AREA_SIDE] pixels
         * long: on the test manga page shrunk on a phone's screen, any one of them misreads what
         * another doesn't (時間が as 時鼎 or 時界), and the one surest of reads best.
         */
        val AREA_ZOOMS = listOf(1f, 2f, 3f)
        private const val MAX_AREA_SIDE = 2400
        /** A smaller area has nothing to read */
        private const val MIN_AREA = 8
        /** The margin around an area read by hand: this much of its shorter side, at least [MIN_AREA_MARGIN] pixels */
        private const val AREA_MARGIN = 8
        private const val MIN_AREA_MARGIN = 6
        private val MEAN = floatArrayOf(0.485f, 0.456f, 0.406f)
        private val STD = floatArrayOf(0.229f, 0.224f, 0.225f)
        private const val TEXT = 0.3f
        private const val BOX_SCORE = 0.6
        private const val UNCLIP = 1.5
        private const val REC_HEIGHT = 48

        /** A character's alternatives: at most this many, each at least this likely at one of its steps */
        private const val ALTERNATIVES = 3
        private const val MIN_ALTERNATIVE = 0.01f
        private const val MIN_CONFIDENCE = 0.5f
        /** A box this many times as tall as it is wide is a column of vertical text (PaddleOCR's 1.5) */
        private const val VERTICAL = 1.5
        /** How much taller than wide a glyph's strokes may span */
        private const val GLYPH_SPAN = 1.1
        /** A glyph this many times as tall as its ink is wide stands on end (ー in a column) */
        private const val THIN = 2.5
        /** A glyph this much of the column's width or less is small kana or punctuation */
        private const val SMALL = 0.75
        private const val INK = 60
        /**
         * A column's pale ink is this unlike its background; read with it, a column is kept if the
         * recognizer is surer of it by [PALE_MARGIN]. Only if its pale ink apart from the dark
         * ink, more than [PALE_REACH] pixels from it, is at least [PALE_SHARE] of the dark ink: in
         * columns with a pale radical it was 0.34 to 0.57 of it, in JPEGs of columns at most 0.01
         * (ringing around the strokes), pale parts in a JPEG 0.04 to 0.15.
         */
        private const val PALE_INK = 30
        private const val PALE_MARGIN = 0.08f
        private const val PALE_SURE = 0.8f
        private const val PALE_REACH = 2
        private const val PALE_SHARE = 0.03f
        /** How the text looks is measured this much of its picture's growth in from its edges */
        private const val LOOK_INSET = 0.25
        /** More of a picture of text than this taken for ink, this much of it of one colour, is a sign the text is on */
        private const val INK_SHARE = 0.3
        private const val SIGN_SHARE = 0.6
        private const val SIGN_FILL = 0.6
        /** A sign's pixels are this near its colour, channel by channel */
        private const val SIGN_NEAR = 32
        /** A line turned this many degrees or more may be read turned upright, up to this many */
        private const val MIN_SLANT = 1.0
        private const val MAX_SLANT = 40.0
        /**
         * A short word is read turned as the lines at most this many times its size away are, the
         * middle of the nearest of them, unless it's read surer by this much upright; or as its own
         * patch is, turned this many degrees at least, if it's read surer by this much
         */
        private const val NEAR = 4.0
        private const val NEAR_LINES = 3
        private const val NEAR_MARGIN = 0.08f
        private const val MIN_OWN_SLANT = 4.0
        private const val OWN_MARGIN = 0.03f
        private const val OWN_LONG = 1.5
        /** A line is read turned upright if its far end strays across it by this much of its thickness */
        private const val DRIFT = 0.15
        /** A row at a slant is at least this many times as long as it's thick, a column this many */
        private const val LONG = 3.0
        private const val LONG_COLUMN = 2.0
        /**
         * A column's slant is looked for this many degrees apart, this many steps either side of
         * its patch's, and taken if its ink is this much sharper than upright: in the test pages
         * turned 6°, columns are about 1.2 to 3 times as sharp at their slant; upright, hardly any
         * was more than 1.08 times as sharp at a slant, only bits of a drawing more
         */
        private const val COLUMN_STEP = 0.5
        private const val COLUMN_STEPS = 12
        private const val COLUMN_GAIN = 1.1
        /** A column's slant is looked for in a picture of it this much of its width wider on either side */
        private const val COLUMN_PAD = 0.25f

        /** Characters read as their forms for vertical text */
        private val VERTICAL_FORMS = mapOf("︙" to "…", "︰" to "‥", "﹁" to "「", "﹂" to "」", "﹃" to "『", "﹄" to "』", "︵" to "（", "︶" to "）")

        /**
         * The detector's boxes with those that are parts of one glyph as one: they overlap by at
         * least a third of the smaller one, and neither is long and thin (a line: the lines of a
         * paragraph and a column's furigana overlap their neighbours a little too).
         */
        internal fun merge(boxes: List<Box>): List<Box> {
            val list = boxes.toMutableList()
            fun squarish(b: Box) = max(b.width, b.height) <= 2 * min(b.width, b.height)
            var merged = true
            while (merged) {
                merged = false
                loop@ for (i in list.indices) for (j in i + 1 until list.size) {
                    val a = list[i]
                    val b = list[j]
                    val overlap = maxOf(0, min(a.right, b.right) - max(a.left, b.left)).toLong() * maxOf(0, min(a.bottom, b.bottom) - max(a.top, b.top))
                    if (overlap > 0 && squarish(a) && squarish(b) && overlap * 3 >= min(a.area, b.area)) {
                        list[i] = Box(min(a.left, b.left), min(a.top, b.top), max(a.right, b.right), max(a.bottom, b.bottom))
                        list.removeAt(j)
                        merged = true
                        break@loop
                    }
                }
            }
            return list
        }
    }
}
