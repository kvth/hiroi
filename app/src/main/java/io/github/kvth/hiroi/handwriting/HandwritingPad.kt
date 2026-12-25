package io.github.kvth.hiroi.handwriting

import android.annotation.SuppressLint
import android.app.Activity
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.Button
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.TextView
import com.google.mlkit.vision.digitalink.recognition.Ink
import io.github.kvth.hiroi.R
import io.github.kvth.hiroi.RustSetup

/**
 * A box to write a kanji (or a radical) in with a finger, as dictionary apps have: after each
 * stroke, the kanji it may be show in a row above it, the likeliest first ([RustSetup.writtenKanji]: no
 * kana, letters or words), and tapping one hands it to [onCandidate] and marks it, the strokes
 * staying for another to be tried. Stroke order and count don't matter. Beside the box: undo
 * the last stroke, and clear the box for the next kanji.
 */
@SuppressLint("ViewConstructor")
class HandwritingPad(
    private val activity: Activity,
    private val onCandidate: (String) -> Unit,
) {
    private val dp = activity.resources.displayMetrics.density
    private val primary = themeColor(android.R.attr.textColorPrimary)
    private val secondary = themeColor(android.R.attr.textColorSecondary)
    private val accent = themeColor(android.R.attr.colorAccent)
    private val recognizer = HandwritingRecognizer()
    private var preparing = false
    private var generation = 0

    /** Shown over the box: the model downloading, or why recognizing failed */
    private var message: String? = null

    private val ink = InkView()

    private val status = TextView(activity).apply {
        textSize = 14f
        gravity = Gravity.CENTER
        setTextColor(secondary)
        setPadding((16 * dp).toInt(), 0, (16 * dp).toInt(), 0)
        // Touches go through to the box
        isClickable = false
        isFocusable = false
    }

    private val candidates = LinearLayout(activity).apply { gravity = Gravity.CENTER_VERTICAL }
    private val candidateScroll = HorizontalScrollView(activity).apply {
        isHorizontalScrollBarEnabled = false
        minimumHeight = (48 * dp).toInt()
        addView(candidates, FrameLayout.LayoutParams(WRAP_CONTENT, MATCH_PARENT))
    }

    /** The candidate tapped last, until the strokes change */
    private var chosen: String? = null

    val view: View = LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
        addView(candidateScroll, LinearLayout.LayoutParams(MATCH_PARENT, (48 * dp).toInt()))
        val box = FrameLayout(activity).apply {
            addView(ink, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
            addView(status, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        }
        val buttons = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            addView(button("↶", R.string.handwriting_undo) { ink.undo() }, LinearLayout.LayoutParams(WRAP_CONTENT, 0, 1f))
            addView(button("✕", R.string.handwriting_clear) { ink.clear() }, LinearLayout.LayoutParams(WRAP_CONTENT, 0, 1f))
        }
        val height = (activity.resources.displayMetrics.heightPixels * HEIGHT_OF_SCREEN).toInt()
        addView(LinearLayout(activity).apply {
            addView(box, LinearLayout.LayoutParams(0, MATCH_PARENT, 1f))
            addView(buttons, LinearLayout.LayoutParams(WRAP_CONTENT, MATCH_PARENT))
        }, LinearLayout.LayoutParams(MATCH_PARENT, height))
    }

    /** Gets the recognizer ready (downloading its model the first time) */
    fun start() {
        showStatus()
        prepare()
    }

    fun close() {
        generation++
        recognizer.close()
    }

    private fun prepare() {
        if (recognizer.isReady || preparing) return
        preparing = true
        recognizer.prepare(
            downloading = { showStatus(activity.getString(R.string.handwriting_downloading)) },
            ready = {
                preparing = false
                showStatus(null)
                recognize()
            },
            failed = { error ->
                // The next stroke, or showing the pad again, tries again.
                preparing = false
                showStatus(activity.getString(R.string.handwriting_failed, error))
            },
        )
    }

    /** [message] over the box, or the hint to write there while it's empty */
    private fun showStatus(message: String? = this.message) {
        this.message = message
        status.text = message ?: activity.getString(R.string.handwriting_hint).takeIf { ink.isEmpty }
        status.visibility = if (status.text.isNullOrEmpty()) View.GONE else View.VISIBLE
    }

    /** What's written in the box, as candidates above it */
    private fun recognize() {
        val generation = ++generation
        chosen = null
        val strokes = ink.strokes()
        if (strokes == null) {
            showCandidates(emptyList())
            return
        }
        if (!recognizer.isReady) return prepare()
        recognizer.recognize(
            strokes, ink.width.toFloat(), ink.height.toFloat(),
            done = { texts ->
                if (generation == this.generation) {
                    if (message != null) showStatus(null)
                    showCandidates(RustSetup.writtenKanji(texts).take(MAX_SHOWN))
                }
            },
            failed = { error -> if (generation == this.generation) showStatus(activity.getString(R.string.handwriting_failed, error)) },
        )
    }

    private fun showCandidates(texts: List<String>) {
        candidates.removeAllViews()
        for (text in texts) {
            candidates.addView(TextView(activity).apply {
                this.text = text
                textSize = 26f
                gravity = Gravity.CENTER
                minWidth = (48 * dp).toInt()
                setPadding((10 * dp).toInt(), 0, (10 * dp).toInt(), 0)
                setBackgroundResource(selectableBackground())
                setOnClickListener {
                    chosen = text
                    markChosen()
                    onCandidate(text)
                }
            }, LinearLayout.LayoutParams(WRAP_CONTENT, MATCH_PARENT))
        }
        markChosen()
        candidateScroll.scrollTo(0, 0)
    }

    /** The candidate tapped last in the accent colour, the others as usual */
    private fun markChosen() {
        for (i in 0 until candidates.childCount) {
            val view = candidates.getChildAt(i) as TextView
            val isChosen = view.text == chosen
            view.setTextColor(if (isChosen) accent else primary)
            view.isSelected = isChosen
        }
    }

    private fun button(text: String, description: Int, onClick: () -> Unit) = Button(activity, null, android.R.attr.borderlessButtonStyle).apply {
        this.text = text
        textSize = 20f
        minWidth = 0
        minimumWidth = (48 * dp).toInt()
        minHeight = 0
        minimumHeight = 0
        contentDescription = activity.getString(description)
        tooltipText = contentDescription
        setOnClickListener { onClick() }
    }

    private fun selectableBackground(): Int {
        val attrs = activity.obtainStyledAttributes(intArrayOf(android.R.attr.selectableItemBackground))
        try {
            return attrs.getResourceId(0, 0)
        } finally {
            attrs.recycle()
        }
    }

    private fun themeColor(attr: Int): Int {
        val attrs = activity.obtainStyledAttributes(intArrayOf(attr))
        try {
            return attrs.getColor(0, Color.GRAY)
        } finally {
            attrs.recycle()
        }
    }

    /** The box: a frame with a dashed cross to center the character on, and the strokes written so far */
    private inner class InkView : View(activity) {
        /** Each stroke's points as written (x, y, time) and as drawn */
        private inner class Stroke {
            val points = mutableListOf<Ink.Point>()
            val path = Path()
        }

        private val written = mutableListOf<Stroke>()
        private var current: Stroke? = null

        private val strokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 5 * dp
            strokeCap = Paint.Cap.ROUND
            strokeJoin = Paint.Join.ROUND
            color = primary
        }
        private val framePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 1 * dp
            color = secondary
            alpha = 0x80
        }
        private val guidePaint = Paint(framePaint).apply {
            alpha = 0x40
            pathEffect = DashPathEffect(floatArrayOf(6 * dp, 6 * dp), 0f)
        }
        private val frame = RectF()

        val isEmpty get() = written.isEmpty() && current == null

        /** The strokes for the recognizer; null if there are none */
        fun strokes(): Ink? {
            if (written.isEmpty()) return null
            val builder = Ink.builder()
            for (stroke in written) {
                val inkStroke = Ink.Stroke.builder()
                stroke.points.forEach(inkStroke::addPoint)
                builder.addStroke(inkStroke.build())
            }
            return builder.build()
        }

        fun undo() {
            if (written.isEmpty()) return
            written.removeAt(written.lastIndex)
            changed()
        }

        fun clear() {
            if (isEmpty) return
            written.clear()
            current = null
            changed()
        }

        private fun changed() {
            invalidate()
            showStatus()
            recognize()
        }

        @SuppressLint("ClickableViewAccessibility")
        override fun onTouchEvent(event: MotionEvent): Boolean {
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    parent.requestDisallowInterceptTouchEvent(true)
                    current = Stroke().also {
                        it.path.moveTo(event.x, event.y)
                        it.points += Ink.Point.create(event.x, event.y, event.eventTime)
                    }
                    if (message == null) status.visibility = View.GONE
                }
                MotionEvent.ACTION_MOVE -> {
                    val stroke = current ?: return true
                    // The points between frames too, for smooth curves
                    for (i in 0 until event.historySize) add(stroke, event.getHistoricalX(i), event.getHistoricalY(i), event.getHistoricalEventTime(i))
                    add(stroke, event.x, event.y, event.eventTime)
                }
                MotionEvent.ACTION_UP -> {
                    val stroke = current ?: return true
                    add(stroke, event.x, event.y, event.eventTime)
                    current = null
                    written += stroke
                    invalidate()
                    recognize()
                }
                MotionEvent.ACTION_CANCEL -> {
                    current = null
                    invalidate()
                }
            }
            return true
        }

        private fun add(stroke: Stroke, x: Float, y: Float, time: Long) {
            stroke.path.lineTo(x, y)
            stroke.points += Ink.Point.create(x, y, time)
            invalidate()
        }

        override fun onDraw(canvas: Canvas) {
            val inset = framePaint.strokeWidth / 2
            frame.set(inset, inset, width - inset, height - inset)
            canvas.drawRoundRect(frame, 8 * dp, 8 * dp, framePaint)
            canvas.drawLine(width / 2f, 0f, width / 2f, height.toFloat(), guidePaint)
            canvas.drawLine(0f, height / 2f, width.toFloat(), height / 2f, guidePaint)
            for (stroke in written) canvas.drawPath(stroke.path, strokePaint)
            current?.let { canvas.drawPath(it.path, strokePaint) }
        }
    }

    private companion object {
        /** The box's height, of the screen's */
        const val HEIGHT_OF_SCREEN = 0.3f

        /** The most kanji shown above the box */
        const val MAX_SHOWN = 10
    }
}
