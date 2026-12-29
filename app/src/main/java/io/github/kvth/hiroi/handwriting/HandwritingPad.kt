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
import android.view.Menu
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.Button
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.PopupMenu
import android.widget.TextView
import io.github.kvth.hiroi.R
import io.github.kvth.hiroi.RustSetup
import io.github.kvth.hiroi.settings.KanjiPageSettings

/**
 * A box to write a kanji (or a radical) in with a finger, as dictionary apps have: after each
 * stroke, the kanji it may be show in a row above it, the likeliest first ([RustSetup.writtenKanji]: no
 * kana, letters or words), and tapping one hands it to [onCandidate] and marks it, the strokes
 * staying for another to be tried. Beside the box: undo the last stroke, clear the box for the next
 * kanji, and ⋮ to choose what recognizes the kanji ([KanjiRecognizer.of], kept in [settings]): ML
 * Kit, the strokes (KanjiVG's, strictly in their order or not) or the OCR's recognizer. With the
 * strokes in strict order, the kanji written wrongly are red among the candidates, and a kanji
 * tapped says under them which strokes were written out of order, the other way round, unlike the
 * stroke they're taken for, too many or missing, those strokes in red in the box and the ones meant
 * dashed, numbered where they start. Any form of the kanji KanjiVG has counts (its stroke order
 * with the vertical stroke last, or as it's written by hand).
 */
@SuppressLint("ViewConstructor")
class HandwritingPad(
    private val activity: Activity,
    private val settings: KanjiPageSettings,
    private val onCandidate: (String) -> Unit,
) {
    private val dp = activity.resources.displayMetrics.density
    private val primary = themeColor(android.R.attr.textColorPrimary)
    private val secondary = themeColor(android.R.attr.textColorSecondary)
    private val accent = themeColor(android.R.attr.colorAccent)
    private var recognizer: KanjiRecognizer = KanjiRecognizer.of(activity, settings)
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

    /** Which strokes of the kanji tapped were written wrongly, in strict order */
    private val feedback = TextView(activity).apply {
        textSize = 14f
        setPadding((8 * dp).toInt(), 0, (8 * dp).toInt(), (6 * dp).toInt())
        visibility = View.GONE
    }

    /** The candidate tapped last, until the strokes change */
    private var chosen: String? = null

    val view: View = LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
        addView(candidateScroll, LinearLayout.LayoutParams(MATCH_PARENT, (48 * dp).toInt()))
        addView(feedback, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        val box = FrameLayout(activity).apply {
            addView(ink, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
            addView(status, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        }
        val buttons = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            addView(button("↶", R.string.handwriting_undo) { ink.undo() }, LinearLayout.LayoutParams(WRAP_CONTENT, 0, 1f))
            addView(button("✕", R.string.handwriting_clear) { ink.clear() }, LinearLayout.LayoutParams(WRAP_CONTENT, 0, 1f))
            addView(button("⋮", R.string.handwriting_options) { showOptions(it) }, LinearLayout.LayoutParams(WRAP_CONTENT, 0, 1f))
        }
        val height = (activity.resources.displayMetrics.heightPixels * HEIGHT_OF_SCREEN).toInt()
        addView(LinearLayout(activity).apply {
            addView(box, LinearLayout.LayoutParams(0, MATCH_PARENT, 1f))
            addView(buttons, LinearLayout.LayoutParams(WRAP_CONTENT, MATCH_PARENT))
        }, LinearLayout.LayoutParams(MATCH_PARENT, height))
    }

    /** Gets the recognizer ready (downloading its model the first time) */
    fun start() {
        showFeedback(null)
        showStatus()
        prepare()
    }

    fun close() {
        generation++
        recognizer.close()
    }

    /** ⋮: what recognizes the kanji, and the strict stroke order for the strokes */
    private fun showOptions(anchor: View) {
        val menu = PopupMenu(activity, anchor)
        val names = mapOf(
            KanjiPageSettings.ML_KIT to R.string.handwriting_ml_kit,
            KanjiPageSettings.STROKES to R.string.handwriting_strokes,
            KanjiPageSettings.OCR to R.string.handwriting_ocr,
        )
        KanjiPageSettings.RECOGNIZERS.forEachIndexed { i, id ->
            menu.menu.add(RECOGNIZER_GROUP, i, i, names.getValue(id)).isChecked = settings.handwriting == id
        }
        menu.menu.setGroupCheckable(RECOGNIZER_GROUP, true, true)
        menu.menu.add(Menu.NONE, STRICT_ITEM, KanjiPageSettings.RECOGNIZERS.size, R.string.handwriting_strict).apply {
            isCheckable = true
            isChecked = settings.strictStrokeOrder
            isEnabled = settings.handwriting == KanjiPageSettings.STROKES
        }
        menu.setOnMenuItemClickListener { item ->
            if (item.itemId == STRICT_ITEM) settings.strictStrokeOrder = !settings.strictStrokeOrder
            else settings.handwriting = KanjiPageSettings.RECOGNIZERS[item.itemId]
            changeRecognizer()
            true
        }
        menu.show()
    }

    /** The recognizer the settings now name, in place of the one there was, reading what's written again */
    private fun changeRecognizer() {
        generation++
        recognizer.close()
        recognizer = KanjiRecognizer.of(activity, settings)
        preparing = false
        showFeedback(null)
        showStatus(null)
        if (ink.isEmpty) prepare() else recognize()
    }

    private fun prepare() {
        if (recognizer.isReady || preparing) return
        preparing = true
        val recognizer = recognizer
        recognizer.prepare(
            waiting = { if (recognizer == this.recognizer) showStatus(activity.getString(recognizer.waitMessage)) },
            ready = {
                if (recognizer == this.recognizer) {
                    preparing = false
                    showStatus(null)
                    recognize()
                }
            },
            failed = { error ->
                if (recognizer == this.recognizer) {
                    // The next stroke, or showing the pad again, tries again.
                    preparing = false
                    showStatus(activity.getString(R.string.handwriting_failed, error))
                }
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
        showFeedback(null)
        val strokes = ink.strokes()
        if (strokes.isEmpty()) {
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
                    check(text)
                    onCandidate(text)
                }
            }, LinearLayout.LayoutParams(WRAP_CONTENT, MATCH_PARENT))
        }
        markChosen()
        candidateScroll.scrollTo(0, 0)
    }

    /** Whether it's the strokes in strict order */
    private fun strict() = (recognizer as? StrokeRecognizer)?.strict == true

    /** With the strokes in strict order: which strokes of [kanji], tapped, were written wrongly */
    private fun check(kanji: String) {
        val strict = recognizer as? StrokeRecognizer
        if (strict == null || !strict.strict) return showFeedback(null)
        val generation = generation
        strict.check(ink.strokes(), ink.width.toFloat(), ink.height.toFloat(), kanji) { checked ->
            if (generation == this.generation && chosen == kanji) showFeedback(checked)
        }
    }

    /** What [checked] found, under the candidates and in the box; nothing for null */
    private fun showFeedback(checked: RustSetup.StrokeCheck?) {
        ink.checked = checked
        if (checked == null) {
            // Its line kept in strict order, so the box doesn't move as it comes and goes
            feedback.visibility = if (strict()) View.INVISIBLE else View.GONE
            return
        }
        feedback.text = if (checked.mistakes.isEmpty()) {
            activity.getString(R.string.handwriting_right)
        } else {
            checked.mistakes.joinToString(" · ") { m ->
                when (m.kind) {
                    "order" -> activity.getString(R.string.handwriting_mistake_order, m.written + 1, m.stroke + 1)
                    "direction" -> activity.getString(R.string.handwriting_mistake_direction, m.written + 1)
                    "extra" -> activity.getString(R.string.handwriting_mistake_extra, m.written + 1)
                    "shape" -> activity.getString(R.string.handwriting_mistake_shape, m.written + 1, m.stroke + 1)
                    else -> activity.getString(R.string.handwriting_mistake_missing, m.stroke + 1)
                }
            }
        }
        feedback.setTextColor(if (checked.mistakes.isEmpty()) accent else WRONG)
        feedback.visibility = View.VISIBLE
    }

    /** The candidate tapped last in the accent colour, those written wrongly in strict order red, the others as usual */
    private fun markChosen() {
        val wrong = if (strict()) (recognizer as StrokeRecognizer).wrong else emptySet()
        for (i in 0 until candidates.childCount) {
            val view = candidates.getChildAt(i) as TextView
            val isChosen = view.text == chosen
            view.setTextColor(if (isChosen) accent else if (view.text.toString() in wrong) WRONG else primary)
            view.isSelected = isChosen
        }
    }

    private fun button(text: String, description: Int, onClick: (View) -> Unit) = Button(activity, null, android.R.attr.borderlessButtonStyle).apply {
        this.text = text
        textSize = 20f
        minWidth = 0
        minimumWidth = (48 * dp).toInt()
        minHeight = 0
        minimumHeight = 0
        contentDescription = activity.getString(description)
        tooltipText = contentDescription
        setOnClickListener { onClick(it) }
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

    /**
     * The box: a frame with a dashed cross to center the character on, and the strokes written so
     * far; with [checked], the strokes written wrongly in red and the kanji's strokes meant there
     * dashed, numbered at their start
     */
    private inner class InkView : View(activity) {
        /** Each stroke's points as written and as drawn */
        private inner class Stroke {
            val points = mutableListOf<InkPoint>()
            val path = Path()
        }

        private val written = mutableListOf<Stroke>()
        private var current: Stroke? = null

        var checked: RustSetup.StrokeCheck? = null
            set(value) {
                field = value
                invalidate()
            }

        private val strokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 5 * dp
            strokeCap = Paint.Cap.ROUND
            strokeJoin = Paint.Join.ROUND
            color = primary
        }
        private val wrongPaint = Paint(strokePaint).apply { color = WRONG }
        private val meantPaint = Paint(strokePaint).apply {
            strokeWidth = 3 * dp
            color = accent
            pathEffect = DashPathEffect(floatArrayOf(8 * dp, 6 * dp), 0f)
        }
        private val startPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = accent }
        private val numberPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = accent
            textSize = 14 * dp
            isFakeBoldText = true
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

        /** The strokes written, each one's points */
        fun strokes(): List<List<InkPoint>> = written.map { it.points.toList() }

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
                        it.points += InkPoint(event.x, event.y, event.eventTime)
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
            stroke.points += InkPoint(x, y, time)
            invalidate()
        }

        override fun onDraw(canvas: Canvas) {
            val inset = framePaint.strokeWidth / 2
            frame.set(inset, inset, width - inset, height - inset)
            canvas.drawRoundRect(frame, 8 * dp, 8 * dp, framePaint)
            canvas.drawLine(width / 2f, 0f, width / 2f, height.toFloat(), guidePaint)
            canvas.drawLine(0f, height / 2f, width.toFloat(), height / 2f, guidePaint)
            val checked = checked
            val wrong = checked?.mistakes?.filter { it.kind != "missing" }?.map { it.written }?.toSet().orEmpty()
            written.forEachIndexed { i, stroke -> canvas.drawPath(stroke.path, if (i in wrong) wrongPaint else strokePaint) }
            current?.let { canvas.drawPath(it.path, strokePaint) }
            checked?.mistakes?.filter { it.kind != "extra" }?.forEach { drawMeant(canvas, checked, it.stroke) }
        }

        /** The kanji's [stroke]th stroke as it's meant to be: dashed, a dot where it starts with its number */
        private fun drawMeant(canvas: Canvas, checked: RustSetup.StrokeCheck, stroke: Int) {
            val points = checked.strokes.getOrNull(stroke)?.takeIf { it.size >= 2 } ?: return
            val path = Path().apply {
                moveTo(points[0], points[1])
                for (i in 2 until points.size step 2) lineTo(points[i], points[i + 1])
            }
            canvas.drawPath(path, meantPaint)
            canvas.drawCircle(points[0], points[1], 4 * dp, startPaint)
            canvas.drawText((stroke + 1).toString(), points[0] + 6 * dp, points[1] - 6 * dp, numberPaint)
        }
    }

    private companion object {
        /** The box's height, of the screen's */
        const val HEIGHT_OF_SCREEN = 0.3f

        /** The most kanji shown above the box */
        const val MAX_SHOWN = 10

        /** The strokes written wrongly, and what says so */
        const val WRONG = 0xFFE53935.toInt()

        const val RECOGNIZER_GROUP = 1
        const val STRICT_ITEM = 100
    }
}
