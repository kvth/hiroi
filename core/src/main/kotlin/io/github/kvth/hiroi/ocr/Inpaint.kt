package io.github.kvth.hiroi.ocr

import io.github.kvth.hiroi.BoxF
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

/**
 * Text taken out of a picture, as Google Lens does before it draws what it read there: the
 * pixels under the text are filled in from those around them, smoothly (pull-push: the picture
 * halved again and again, each half the average of what's known in it, then the holes filled
 * from the smaller ones back up), so a gradient, screentone or photo behind the text goes on
 * under it, blurred, instead of a flat colour.
 */
object Inpaint {
    /** [picture] with the pixels [hole] marks filled in from the rest; as it was if there's no hole or nothing else */
    fun fill(picture: Picture, hole: BooleanArray): Picture {
        val w = picture.width
        val h = picture.height
        if (hole.none { it } || hole.all { it }) return picture
        // Each level: red, green, blue, and how much of it is known (0 to 1)
        val levels = mutableListOf<Level>()
        var level = Level(w, h).apply {
            for (i in 0 until w * h) {
                if (hole[i]) continue
                val p = picture.pixels[i]
                r[i] = ((p shr 16) and 0xff).toFloat(); g[i] = ((p shr 8) and 0xff).toFloat(); b[i] = (p and 0xff).toFloat(); known[i] = 1f
            }
        }
        levels += level
        while (level.width > 1 || level.height > 1) {
            level = level.halved()
            levels += level
        }
        // From the smallest back up: what isn't known taken from the level below, between its pixels
        for (k in levels.size - 2 downTo 0) {
            val fine = levels[k]
            val coarse = levels[k + 1]
            for (y in 0 until fine.height) for (x in 0 until fine.width) {
                val i = y * fine.width + x
                val a = fine.known[i]
                if (a >= 1f) continue
                val cx = (x + 0.5f) / 2 - 0.5f
                val cy = (y + 0.5f) / 2 - 0.5f
                fine.r[i] = fine.r[i] + (1 - a) * coarse.sample(coarse.r, cx, cy)
                fine.g[i] = fine.g[i] + (1 - a) * coarse.sample(coarse.g, cx, cy)
                fine.b[i] = fine.b[i] + (1 - a) * coarse.sample(coarse.b, cx, cy)
                fine.known[i] = 1f
            }
        }
        val top = levels[0]
        val out = picture.pixels.copyOf()
        for (i in out.indices) if (hole[i]) {
            out[i] = (0xff shl 24) or (top.r[i].toInt().coerceIn(0, 255) shl 16) or (top.g[i].toInt().coerceIn(0, 255) shl 8) or top.b[i].toInt().coerceIn(0, 255)
        }
        return Picture(w, h, out)
    }

    /**
     * The pixels of a [width] by [height] picture whose top left is the screen's ([left], [top])
     * that [glyphs] cover ([margin] around each), the glyphs turned by [angle] degrees about
     * their middles ([io.github.kvth.hiroi.TextLook.glyphs]).
     */
    fun covered(width: Int, height: Int, left: Int, top: Int, glyphs: List<BoxF>, angle: Float, margin: Float): BooleanArray {
        val out = BooleanArray(width * height)
        val radians = Math.toRadians(angle.toDouble())
        val c = cos(radians).toFloat()
        val s = sin(radians).toFloat()
        for (glyph in glyphs) {
            val hw = glyph.width / 2 + margin
            val hh = glyph.height / 2 + margin
            // Around the turned box, then each pixel's middle checked in the glyph's own directions
            val reach = hw * kotlin.math.abs(c) + hh * kotlin.math.abs(s)
            val reachY = hw * kotlin.math.abs(s) + hh * kotlin.math.abs(c)
            val x0 = max(0, (glyph.centerX - reach - left).toInt())
            val x1 = min(width, (glyph.centerX + reach - left).toInt() + 1)
            val y0 = max(0, (glyph.centerY - reachY - top).toInt())
            val y1 = min(height, (glyph.centerY + reachY - top).toInt() + 1)
            for (y in y0 until y1) for (x in x0 until x1) {
                val dx = left + x + 0.5f - glyph.centerX
                val dy = top + y + 0.5f - glyph.centerY
                val u = dx * c + dy * s
                val v = -dx * s + dy * c
                if (u >= -hw && u <= hw && v >= -hh && v <= hh) out[y * width + x] = true
            }
        }
        return out
    }

    private class Level(val width: Int, val height: Int) {
        val r = FloatArray(width * height)
        val g = FloatArray(width * height)
        val b = FloatArray(width * height)
        val known = FloatArray(width * height)

        /** Half as big: each pixel the known ones of its four averaged, known as much as they are together (at most wholly) */
        fun halved(): Level {
            val next = Level((width + 1) / 2, (height + 1) / 2)
            for (y in 0 until next.height) for (x in 0 until next.width) {
                var sr = 0f; var sg = 0f; var sb = 0f; var sk = 0f
                for (dy in 0..1) for (dx in 0..1) {
                    val xx = 2 * x + dx
                    val yy = 2 * y + dy
                    if (xx >= width || yy >= height) continue
                    val i = yy * width + xx
                    // Colours here are already weighted by how known they are
                    sr += r[i]; sg += g[i]; sb += b[i]; sk += known[i]
                }
                val i = y * next.width + x
                if (sk > 0f) {
                    val k = min(1f, sk)
                    next.r[i] = sr / sk * k; next.g[i] = sg / sk * k; next.b[i] = sb / sk * k
                    next.known[i] = k
                }
            }
            return next
        }

        /** [channel] between pixels at ([x], [y]), mixed from the four nearest */
        fun sample(channel: FloatArray, x: Float, y: Float): Float {
            val fx = x.coerceIn(0f, width - 1f)
            val fy = y.coerceIn(0f, height - 1f)
            val x0 = fx.toInt()
            val y0 = fy.toInt()
            val x1 = min(x0 + 1, width - 1)
            val y1 = min(y0 + 1, height - 1)
            val wx = fx - x0
            val wy = fy - y0
            return (channel[y0 * width + x0] * (1 - wx) + channel[y0 * width + x1] * wx) * (1 - wy) +
                (channel[y1 * width + x0] * (1 - wx) + channel[y1 * width + x1] * wx) * wy
        }
    }
}
