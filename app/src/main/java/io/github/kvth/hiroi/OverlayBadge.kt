package io.github.kvth.hiroi

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.SystemClock
import android.util.TypedValue
import android.view.View
import kotlin.math.min

/**
 * The overlay in short, until a box is tapped: a round button with how much of the screen's
 * Japanese text is marked in the middle, the number of boxes under it, and a ring filled that far
 * in the colours of the rules marking it. While images are read, a short arc runs round the ring.
 * With OCR only, a small OCR tag under the number says why every box is OCR's. [sizeDp]: smaller
 * in the panel's row of buttons than on its own.
 */
@SuppressLint("ViewConstructor")
class OverlayBadge(
    context: Context,
    fill: Int,
    private val textColor: Int,
    private val secondaryColor: Int,
    private val accentColor: Int,
    private val sizeDp: Int = SIZE_DP,
) : View(context) {

    /** A rule's part of the ring: its colour and the share of the characters it marks */
    class Segment(val color: Int, val fraction: Float)

    private var percent: String? = null // null: nothing marked here, so just the number of boxes
    private var boxes = ""
    private var segments: List<Segment> = emptyList()
    private var scanning = false
    private var ocrOnly = false

    private val dp = resources.displayMetrics.density
    private val sp = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 1f, resources.displayMetrics)
    private val scale = sizeDp.toFloat() / SIZE_DP
    private val ringWidth = 4 * dp * scale
    private val ring = RectF()
    private val ringPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = ringWidth
    }
    private val bigText = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textAlign = Paint.Align.CENTER
        typeface = Typeface.DEFAULT_BOLD
        color = textColor
    }
    private val smallText = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textAlign = Paint.Align.CENTER
        color = secondaryColor
    }
    private val tagPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = accentColor }
    private val tagText = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textAlign = Paint.Align.CENTER
        typeface = Typeface.DEFAULT_BOLD
        color = 0xFFFFFFFF.toInt()
    }
    private val tag = RectF()

    init {
        background = GradientDrawable().apply {
            shape = GradientDrawable.OVAL
            setColor(fill)
        }
        elevation = 8 * dp * scale
        isClickable = true
        isLongClickable = true
    }

    fun show(percent: String?, boxes: Int, segments: List<Segment>, scanning: Boolean, ocrOnly: Boolean) {
        this.percent = percent
        this.boxes = boxes.toString()
        this.segments = segments
        this.scanning = scanning
        this.ocrOnly = ocrOnly
        invalidate()
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val size = (sizeDp * dp).toInt()
        setMeasuredDimension(size, size)
    }

    override fun onDraw(canvas: Canvas) {
        val inset = ringWidth / 2 + 3 * dp * scale
        ring.set(inset, inset, width - inset, height - inset)
        ringPaint.color = secondaryColor
        ringPaint.alpha = 0x40
        canvas.drawOval(ring, ringPaint)
        if (scanning) {
            val turn = (SystemClock.uptimeMillis() % SCAN_TURN_MS) * 360f / SCAN_TURN_MS
            ringPaint.color = secondaryColor
            canvas.drawArc(ring, turn - 90, 60f, false, ringPaint)
            postInvalidateOnAnimation()
        }
        var start = -90f
        for (segment in segments) {
            ringPaint.color = segment.color
            val sweep = segment.fraction * 360f
            canvas.drawArc(ring, start, sweep, false, ringPaint)
            start += sweep
        }

        val cx = width / 2f
        val cy = height / 2f
        val room = ring.width() - ringWidth - 4 * dp * scale // the text's width inside the ring
        val percent = percent
        if (percent == null) {
            fit(bigText, boxes, 16 * sp * scale, room)
            canvas.drawText(boxes, cx, cy - (bigText.ascent() + bigText.descent()) / 2, bigText)
        } else {
            fit(bigText, percent, 14 * sp * scale, room)
            canvas.drawText(percent, cx, cy + 1 * dp, bigText)
            fit(smallText, boxes, 10 * sp * scale, room * 0.7f)
            canvas.drawText(boxes, cx, cy + 1 * dp + smallText.textSize + 1 * dp, smallText)
        }
        if (ocrOnly) {
            // Over the ring's bottom, where it shows whatever the ring holds
            tagText.textSize = 8 * sp * scale
            val half = tagText.measureText(OCR_TAG) / 2 + 4 * dp * scale
            val height = tagText.textSize + 3 * dp * scale
            tag.set(cx - half, 0f, cx + half, height)
            tag.offset(0f, ring.bottom - height / 2)
            canvas.drawRoundRect(tag, height / 2, height / 2, tagPaint)
            canvas.drawText(OCR_TAG, cx, tag.centerY() - (tagText.ascent() + tagText.descent()) / 2, tagText)
        }
    }

    /** [paint] at [size], or smaller where [text] would be wider than [width] */
    private fun fit(paint: Paint, text: String, size: Float, width: Float) {
        paint.textSize = size
        val measured = paint.measureText(text)
        if (measured > width) paint.textSize = size * min(1f, width / measured)
    }

    companion object {
        const val SIZE_DP = 52
        private const val OCR_TAG = "OCR"
        private const val SCAN_TURN_MS = 1200L
    }
}
