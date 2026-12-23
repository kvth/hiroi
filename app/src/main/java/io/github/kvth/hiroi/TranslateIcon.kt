package io.github.kvth.hiroi

import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.RectF
import android.graphics.drawable.Drawable

/**
 * The round button's 文A ([base]) with a sparkle in the [accent] colour at its top right, saying
 * the screen shows LFM2's translations: hollow while they're coming in, filled once they're all
 * there; none for the services'. A tint is the 文A's, not the sparkle's.
 */
class TranslateIcon(private val base: Drawable, private val accent: Int) : Drawable() {
    enum class Sparkle { NONE, HOLLOW, FILLED }

    var sparkle = Sparkle.NONE
        set(value) {
            if (field == value) return
            field = value
            invalidateSelf()
        }

    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = accent }

    /** A four-pointed star in the 24 by 24 icon, right of 文 and above the A */
    private val star = Path().apply {
        moveTo(19f, 0.9f)
        quadTo(19.45f, 4.35f, 22.9f, 4.8f)
        quadTo(19.45f, 5.25f, 19f, 8.7f)
        quadTo(18.55f, 5.25f, 15.1f, 4.8f)
        quadTo(18.55f, 4.35f, 19f, 0.9f)
        close()
    }

    override fun draw(canvas: Canvas) {
        base.bounds = bounds
        base.draw(canvas)
        if (sparkle == Sparkle.NONE) return
        canvas.save()
        canvas.translate(bounds.left.toFloat(), bounds.top.toFloat())
        canvas.scale(bounds.width() / 24f, bounds.height() / 24f)
        paint.style = if (sparkle == Sparkle.FILLED) Paint.Style.FILL else Paint.Style.STROKE
        paint.strokeWidth = 0.9f
        paint.strokeJoin = Paint.Join.ROUND
        canvas.drawPath(star, paint)
        canvas.restore()
    }

    override fun setTintList(tint: ColorStateList?) = base.setTintList(tint)

    override fun isStateful() = base.isStateful

    override fun onStateChange(state: IntArray): Boolean = base.setState(state)

    override fun getIntrinsicWidth() = base.intrinsicWidth

    override fun getIntrinsicHeight() = base.intrinsicHeight

    override fun setAlpha(alpha: Int) {
        base.alpha = alpha
        paint.alpha = alpha
    }

    override fun setColorFilter(colorFilter: ColorFilter?) = base.setColorFilter(colorFilter)

    @Deprecated("Deprecated in Java")
    override fun getOpacity() = PixelFormat.TRANSLUCENT

    /**
     * An arc round the edge of the button, clockwise from the top, as far as LFM2's translations
     * have come ([progress], 0 to 1), over a faint ring all round, there from the start
     */
    class Ring(private val color: Int, private val progress: Float, private val thickness: Float) : Drawable() {
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = this@Ring.color
            strokeWidth = thickness
            style = Paint.Style.STROKE
            strokeCap = Paint.Cap.ROUND
        }

        private var ringAlpha = 255

        override fun draw(canvas: Canvas) {
            val inset = thickness / 2
            val oval = RectF(bounds.left + inset, bounds.top + inset, bounds.right - inset, bounds.bottom - inset)
            paint.alpha = ringAlpha * TRACK_ALPHA / 255
            canvas.drawOval(oval, paint)
            paint.alpha = ringAlpha
            if (progress > 0f) canvas.drawArc(oval, -90f, 360f * progress.coerceAtMost(1f), false, paint)
        }

        override fun setAlpha(alpha: Int) {
            ringAlpha = alpha
        }

        override fun setColorFilter(colorFilter: ColorFilter?) {
            paint.colorFilter = colorFilter
        }

        companion object {
            private const val TRACK_ALPHA = 0x40
        }

        @Deprecated("Deprecated in Java")
        override fun getOpacity() = PixelFormat.TRANSLUCENT
    }
}
