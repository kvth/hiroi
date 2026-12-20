package io.github.kvth.hiroi

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import io.github.kvth.hiroi.ocr.Inpaint
import io.github.kvth.hiroi.ocr.Picture
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

/**
 * OCR's text laid out to cover the text it was read from, as alike as it can, as Google Lens
 * does ([TextLook]): the text taken out of the picture under it ([Inpaint]), and drawn in its
 * colours, as thick as its strokes (bold text bold), with its outline or shadow, each line as big
 * as its ink, as long, and turned as it is. A row is drawn as one string, stretched or squeezed
 * to the row's length; a column a character under the other, in the forms vertical text has (ー,
 * 「」 and … stand on end), each where its glyph is. All in screen coordinates.
 */
class RecognizedText private constructor(
    val ink: Int,
    val background: Int,
    val lines: List<Line>,
    private val outline: Int?,
    private val shadow: Int?,
    /** The picture under the text without it, transparent elsewhere, at ([patchX], [patchY]); null to fill the box with [background] */
    private val patch: Bitmap?,
    private val patchX: Float,
    private val patchY: Float,
) {
    /** What sets the text off from the picture: its outline, else its shadow, else the background; furigana and words' brackets over it are drawn in [ink] with this around them */
    val halo: Int get() = outline ?: shadow ?: background

    /** [text] drawn from ([x], [y]), its baseline's start */
    class Run(val text: String, val x: Float, val y: Float)

    /**
     * A row or column of the block: its [runs] at [size], [scaleX] as wide, in [vertical] forms,
     * turned [angle] degrees about the screen's origin (the runs are where they are turned so),
     * its strokes [bold] pixels thicker than the font's and outlined [outlineWidth] pixels wide.
     */
    class Line(val size: Float, val scaleX: Float, val vertical: Boolean, val runs: List<Run>, val angle: Float = 0f, val bold: Float = 0f, val outlineWidth: Float = 0f)

    /** Draws what's under the text: the picture without it, else [background] over [bounds] (the block's) with [fill] */
    fun drawBackground(canvas: Canvas, fill: Paint, bounds: Rect) {
        if (patch != null) canvas.drawBitmap(patch, patchX, patchY, null)
        else {
            fill.color = background
            canvas.drawRect(bounds, fill)
        }
    }

    /** Draws the text, with [paint] (whose settings it changes) */
    fun drawText(canvas: Canvas, paint: Paint) {
        paint.strokeJoin = Paint.Join.ROUND
        for (line in lines) {
            canvas.save()
            if (line.angle != 0f) canvas.rotate(line.angle)
            paint.textSize = line.size
            paint.textScaleX = line.scaleX
            paint.fontFeatureSettings = if (line.vertical) VERTICAL_FORMS else null
            if (outline != null && line.outlineWidth > 0f) {
                paint.style = Paint.Style.STROKE
                paint.strokeWidth = line.bold + 2 * line.outlineWidth
                paint.color = outline
                paint.clearShadowLayer()
                for (run in line.runs) canvas.drawText(run.text, run.x, run.y, paint)
            }
            paint.style = if (line.bold > 0f) Paint.Style.FILL_AND_STROKE else Paint.Style.FILL
            paint.strokeWidth = line.bold
            paint.color = ink
            if (shadow != null) paint.setShadowLayer(max(2f, line.size * SHADOW_RADIUS), 0f, 0f, shadow) else paint.clearShadowLayer()
            for (run in line.runs) canvas.drawText(run.text, run.x, run.y, paint)
            canvas.restore()
        }
        paint.clearShadowLayer()
        paint.style = Paint.Style.FILL
    }

    companion object {
        /** Glyphs are measured at this size, and scaled from there */
        private const val MEASURE = 100f

        /** A line's text no smaller or bigger than this much of the line is across (its box's height, a column's width) */
        private const val MIN_SIZE = 0.4f
        private const val MAX_SIZE = 1.5f

        /** A row stretched or squeezed at most this much */
        private const val MIN_SCALE_X = 0.6f
        private const val MAX_SCALE_X = 1.6f

        /** Text this much lighter or darker than its background at least, else it's drawn black or white */
        private const val MIN_CONTRAST = 90

        /** Strokes made thicker by at least this many pixels, at most this much of the size */
        private const val MIN_BOLD = 0.6f
        private const val MAX_BOLD = 0.2f

        /** A shadow this much of the text's size around it */
        private const val SHADOW_RADIUS = 0.08f

        /** The picture under the text is taken out this many pixels around its ink besides its outline, and filled in from this much further */
        private const val HOLE = 2f
        private const val CONTEXT = 12

        private const val VERTICAL_FORMS = "'vert' 1"

        /**
         * [block]'s text laid out with [paint] (whose settings it changes), on [screen] (the
         * screenshot, ARGB_8888, whose text it takes out; null to draw on a flat background),
         * all of it [dim] (a colour over it, as the overlay dims the screen); null if OCR didn't
         * say how it looks.
         */
        fun of(block: TextBlock, paint: Paint, screen: Bitmap?, dim: Int): RecognizedText? {
            val look = block.look ?: return null
            val characters = block.characters ?: return null
            val vertical = block.isVertical()
            paint.textAlign = Paint.Align.LEFT
            paint.textScaleX = 1f
            paint.style = Paint.Style.FILL
            paint.fontFeatureSettings = if (vertical) VERTICAL_FORMS else null
            val angle = look.angle
            // Lines turned: each glyph in the line's own directions
            val turned = look.glyphs.map { it?.let { g -> turn(RectF(g.left, g.top, g.right, g.bottom), angle) } }
            val lines = lines(block, if (angle != 0f) turned else characters, vertical).mapNotNull { range ->
                val cells = range.mapNotNull { characters.getOrNull(block.textOffset + it) }
                val glyphs = range.map { i -> i to turned.getOrNull(block.textOffset + i) }
                    .filter { (i, glyph) -> glyph != null && !block.text[i].isWhitespace() }
                    .map { (i, glyph) -> i to glyph!! }
                if (glyphs.isEmpty() || cells.isEmpty()) null
                else if (vertical) column(block.text, glyphs, cells.maxOf { it.width() }, paint, look, angle)
                else row(block.text, glyphs, cells.maxOf { it.height() }, paint, look, angle)
            }
            if (lines.isEmpty()) return null
            val ink = if (look.outline != null || look.shadow != null) look.ink or 0xFF000000.toInt() else readable(look.ink, look.background)
            val patch = screen?.let { patch(block, look, it, dim) }
            return RecognizedText(
                dimmed(ink, dim), dimmed(look.background, dim), lines, look.outline?.let { dimmed(it, dim) }, look.shadow?.let { dimmed(it, dim) },
                patch?.first, (patch?.second?.left ?: 0).toFloat(), (patch?.second?.top ?: 0).toFloat(),
            )
        }

        /** [colour] (opaque) with [dim] over it */
        private fun dimmed(colour: Int, dim: Int): Int {
            val a = Color.alpha(dim) / 255f
            fun mix(c: Int, d: Int) = (c * (1 - a) + d * a + 0.5f).toInt().coerceIn(0, 255)
            return Color.rgb(mix(Color.red(colour), Color.red(dim)), mix(Color.green(colour), Color.green(dim)), mix(Color.blue(colour), Color.blue(dim)))
        }

        /** The screenshot under [block] with its text taken out ([Inpaint]) and [dim] over it, transparent but there; and where it is */
        private fun patch(block: TextBlock, look: TextLook, screen: Bitmap, dim: Int): Pair<Bitmap, Rect>? {
            val glyphs = (block.textOffset until block.textOffset + block.text.length).mapNotNull { look.glyphs.getOrNull(it) }
            if (glyphs.isEmpty()) return null
            val margin = look.outlineWidth + HOLE + (if (look.shadow != null) look.stroke else 0f)
            val reach = (margin + CONTEXT).toInt()
            val area = Rect(block.bounds)
            for (glyph in glyphs) area.union(glyph.left.toInt(), glyph.top.toInt(), glyph.right.toInt() + 1, glyph.bottom.toInt() + 1)
            area.inset(-reach, -reach)
            if (!area.intersect(0, 0, screen.width, screen.height) || area.isEmpty) return null
            val pixels = IntArray(area.width() * area.height())
            screen.getPixels(pixels, 0, area.width(), area.left, area.top, area.width(), area.height())
            val hole = Inpaint.covered(area.width(), area.height(), area.left, area.top, glyphs, look.angle, margin)
            val filled = Inpaint.fill(Picture(area.width(), area.height(), pixels), hole).pixels
            for (i in filled.indices) filled[i] = if (hole[i]) dimmed(filled[i], dim) else Color.TRANSPARENT
            return Bitmap.createBitmap(filled, area.width(), area.height(), Bitmap.Config.ARGB_8888) to area
        }

        /** [box] (on the screen, upright, centred where it is) where it is in the directions of a line turned [angle] degrees */
        private fun turn(box: RectF, angle: Float): RectF {
            if (angle == 0f) return box
            val radians = Math.toRadians(angle.toDouble())
            val c = cos(radians).toFloat()
            val s = sin(radians).toFloat()
            val u = box.centerX() * c + box.centerY() * s
            val v = -box.centerX() * s + box.centerY() * c
            return RectF(u - box.width() / 2, v - box.height() / 2, u + box.width() / 2, v + box.height() / 2)
        }

        /** The block's lines (rows, or columns), as ranges of its text: a character whose box ([boxes]) is beside the line's starts the next */
        private fun lines(block: TextBlock, boxes: List<RectF?>, vertical: Boolean): List<IntRange> {
            val lines = mutableListOf<IntRange>()
            var start = -1
            var from = 0f
            var to = 0f
            for (i in block.text.indices) {
                val cell = boxes.getOrNull(block.textOffset + i) ?: continue
                val middle = if (vertical) cell.centerX() else cell.centerY()
                if (start >= 0 && middle in from..to) {
                    from = minOf(from, if (vertical) cell.left else cell.top)
                    to = maxOf(to, if (vertical) cell.right else cell.bottom)
                    continue
                }
                if (start >= 0) lines += start until i
                start = i
                from = if (vertical) cell.left else cell.top
                to = if (vertical) cell.right else cell.bottom
            }
            if (start >= 0) lines += start until block.text.length
            return lines
        }

        /**
         * How much thicker than the font's strokes at [size] the text's ([TextLook.stroke]) are,
         * if enough to show: bold text is drawn with its strokes thickened so.
         */
        private fun bold(stroke: Float, size: Float, paint: Paint): Float {
            if (stroke <= 0f) return 0f
            val extra = stroke - fontStroke(paint) * size / MEASURE
            return if (extra < MIN_BOLD) 0f else min(extra, size * MAX_BOLD)
        }

        @Volatile
        private var fontStroke = 0f

        /** How thick the font's strokes are at [MEASURE] pixels, measured as [TextLook.stroke] is: twice its ink's area for its edge */
        private fun fontStroke(paint: Paint): Float {
            if (fontStroke > 0f) return fontStroke
            val sample = "日本語の文字を読む"
            val measure = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                typeface = paint.typeface
                textSize = MEASURE
                color = Color.BLACK
            }
            val w = (measure.measureText(sample) + MEASURE).toInt()
            val h = (MEASURE * 1.6f).toInt()
            val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
            Canvas(bitmap).apply {
                drawColor(Color.WHITE)
                drawText(sample, MEASURE / 2, MEASURE * 1.2f, measure)
            }
            val pixels = IntArray(w * h)
            bitmap.getPixels(pixels, 0, w, 0, 0, w, h)
            bitmap.recycle()
            val ink = BooleanArray(w * h) { Color.red(pixels[it]) < 128 }
            var area = 0
            var edge = 0
            for (y in 1 until h - 1) for (x in 1 until w - 1) {
                val i = y * w + x
                if (!ink[i]) continue
                area++
                if (!ink[i - 1] || !ink[i + 1] || !ink[i - w] || !ink[i + w]) edge++
            }
            fontStroke = if (edge > 0) 2f * area / edge else MEASURE * 0.07f
            return fontStroke
        }

        /**
         * A row as one string: as tall as its glyphs are (from the usual top of their ink to the
         * usual bottom, so ー or a neighbouring line's stroke doesn't count), as long as its ink,
         * as thick, and where it is, in the row's directions ([angle]). [thickness]: the row's
         * box's height, which bounds its size. A glyph's ink includes its outline, and bold
         * strokes' thickening, which the font's doesn't.
         */
        private fun row(text: String, glyphs: List<Pair<Int, RectF>>, thickness: Float, paint: Paint, look: TextLook, angle: Float): Line? {
            val bounds = Rect()
            paint.textScaleX = 1f
            val measured = glyphs.map { (i, _) ->
                paint.textSize = MEASURE
                paint.getTextBounds(text, i, i + 1, bounds)
                Rect(bounds)
            }
            val pad = look.outlineWidth
            val top = median(glyphs.map { it.second.top }) + pad
            val bottom = median(glyphs.map { it.second.bottom }) - pad
            val measuredTop = median(measured.map { it.top.toFloat() })
            val measuredBottom = median(measured.map { it.bottom.toFloat() })
            if (bottom <= top || measuredBottom <= measuredTop) return null
            fun sized(height: Float) = (MEASURE * height / (measuredBottom - measuredTop)).coerceIn(thickness * MIN_SIZE, thickness * MAX_SIZE)
            val bold = bold(look.stroke, sized(bottom - top), paint)
            val size = sized(bottom - top - bold)
            // From the first character's ink to the last's, spaces between included
            val first = glyphs.first().first
            val last = glyphs.last().first
            val left = glyphs.first().second.left + pad + bold / 2
            val right = glyphs.last().second.right - pad - bold / 2
            paint.textSize = size
            paint.getTextBounds(text, first, last + 1, bounds)
            val scaleX = if (bounds.width() > 0 && right > left) ((right - left) / bounds.width()).coerceIn(MIN_SCALE_X, MAX_SCALE_X) else 1f
            paint.textScaleX = scaleX
            paint.getTextBounds(text, first, last + 1, bounds)
            paint.textScaleX = 1f
            // The usual top of the ink where the glyphs' is
            val baseline = top + bold / 2 - measuredTop * size / MEASURE
            val x = (left + right) / 2 - bounds.exactCenterX()
            return Line(size, scaleX, false, listOf(Run(text.substring(first, last + 1), x, baseline)), angle, bold, pad)
        }

        /**
         * A column, a character under the other: as wide as its glyphs usually are, each glyph
         * where the one it was read from is (characters read from one glyph share its place).
         * [thickness]: the column's width, which bounds its size. In the column's directions ([angle]).
         */
        private fun column(text: String, glyphs: List<Pair<Int, RectF>>, thickness: Float, paint: Paint, look: TextLook, angle: Float): Line? {
            val bounds = Rect()
            paint.textSize = MEASURE
            paint.textScaleX = 1f
            val measured = glyphs.map { (i, _) ->
                paint.getTextBounds(text, i, i + 1, bounds)
                Rect(bounds)
            }
            val pad = look.outlineWidth
            val left = median(glyphs.map { it.second.left }) + pad
            val right = median(glyphs.map { it.second.right }) - pad
            val measuredLeft = median(measured.map { it.left.toFloat() })
            val measuredRight = median(measured.map { it.right.toFloat() })
            if (right <= left || measuredRight <= measuredLeft) return null
            fun sized(width: Float) = (MEASURE * width / (measuredRight - measuredLeft)).coerceIn(thickness * MIN_SIZE, thickness * MAX_SIZE)
            val bold = bold(look.stroke, sized(right - left), paint)
            val size = sized(right - left - bold)
            val x = left + bold / 2 - measuredLeft * size / MEASURE
            val scale = size / MEASURE
            val runs = mutableListOf<Run>()
            var k = 0
            while (k < glyphs.size) {
                // The characters read from this glyph, one under the other in it
                val glyph = glyphs[k].second
                var n = 1
                while (k + n < glyphs.size && glyphs[k + n].second == glyph) n++
                for (j in 0 until n) {
                    val (i, _) = glyphs[k + j]
                    val ink = measured[k + j]
                    val middle = glyph.top + glyph.height() * (j + 0.5f) / n
                    runs += Run(text.substring(i, i + 1), x, middle - (ink.top + ink.bottom) / 2f * scale)
                }
                k += n
            }
            return Line(size, 1f, true, runs, angle, bold, pad)
        }

        private fun median(values: List<Float>) = values.sorted()[values.size / 2]

        /** [ink], or black or white (whichever stands out more) if it's too like [background] to read */
        fun readable(ink: Int, background: Int): Int {
            fun lightness(c: Int) = (Color.red(c) * 299 + Color.green(c) * 587 + Color.blue(c) * 114) / 1000
            if (abs(lightness(ink) - lightness(background)) >= MIN_CONTRAST) return ink or 0xFF000000.toInt()
            return if (lightness(background) > 128) Color.BLACK else Color.WHITE
        }
    }
}
