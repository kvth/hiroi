package io.github.kvth.hiroi

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.TextUtils
import android.util.AttributeSet
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.accessibility.AccessibilityManager
import android.widget.HorizontalScrollView
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView

/** What the home screen has to say: [problem] if something's wrong, else news. A tap on it is [open]. */
class Notice(val icon: Int, val title: String, val summary: String, val problem: Boolean = true, val open: () -> Unit) {
    fun sameAs(other: Notice) = icon == other.icon && title == other.title && summary == other.summary && problem == other.problem
}

/**
 * The home screen's notices, a card each, one at a time: swiped, or moving on by themselves every
 * few seconds while they're on screen and not touched; dots under them say which one shows. Gone
 * without any.
 */
class NoticeSlider(context: Context, attributes: AttributeSet?) : LinearLayout(context, attributes) {
    private val density = resources.displayMetrics.density
    private val gap = (12 * density).toInt()
    private val pager = Pager()
    private val dots = LinearLayout(context).apply {
        gravity = Gravity.CENTER
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
    }
    private var notices: List<Notice> = emptyList()
    private var current = 0
    private var onScreen = false

    private val next = Runnable {
        select((current + 1) % notices.size)
        schedule()
    }

    init {
        orientation = VERTICAL
        visibility = GONE
        addView(pager, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        addView(dots, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply { topMargin = (8 * density).toInt() })
    }

    /** Shows [shown], staying at the one that showed if it's still among them. */
    fun show(shown: List<Notice>) {
        val before = notices
        notices = shown
        // What they say is as it was: the cards' taps go to the new ones
        if (before.size == shown.size && before.indices.all { before[it].sameAs(shown[it]) }) return
        current = before.getOrNull(current)?.let { old -> shown.indexOfFirst { it.title == old.title } }?.coerceAtLeast(0) ?: 0
        visibility = if (shown.isEmpty()) GONE else VISIBLE
        pager.cards.removeAllViews()
        shown.forEachIndexed { i, notice ->
            pager.cards.addView(card(i, notice), LayoutParams(0, LayoutParams.MATCH_PARENT).apply { if (i < shown.lastIndex) marginEnd = gap })
        }
        dots.removeAllViews()
        dots.visibility = if (shown.size > 1) VISIBLE else GONE
        if (shown.size > 1) for (i in shown.indices) {
            val size = (7 * density).toInt()
            dots.addView(View(context).apply {
                background = GradientDrawable().apply {
                    shape = GradientDrawable.OVAL
                    setColor(color(android.R.attr.textColorPrimary))
                }
            }, LayoutParams(size, size).apply { setMargins(size / 2, 0, size / 2, 0) })
        }
        showDots()
        schedule()
    }

    override fun onVisibilityAggregated(isVisible: Boolean) {
        super.onVisibilityAggregated(isVisible)
        onScreen = isVisible
        schedule()
    }

    /** Moves on after a while, counted from now; not while hidden or touched, nor under a screen reader, which goes through them itself */
    private fun schedule() {
        removeCallbacks(next)
        val reader = context.getSystemService(AccessibilityManager::class.java).isTouchExplorationEnabled
        if (notices.size > 1 && onScreen && !pager.touched && !reader) postDelayed(next, INTERVAL_MS)
    }

    private fun select(index: Int) {
        current = index
        showDots()
        // Without a slide where Android's animations are off
        if (ValueAnimator.areAnimatorsEnabled()) pager.smoothScrollTo(pager.left(index), 0) else pager.scrollTo(pager.left(index), 0)
    }

    private fun showDots() {
        for (i in 0 until dots.childCount) dots.getChildAt(i).alpha = if (i == current) 0.9f else 0.3f
    }

    private fun color(attribute: Int) = context.obtainStyledAttributes(intArrayOf(attribute)).run { getColor(0, 0).also { recycle() } }

    private fun card(index: Int, notice: Notice): View {
        val accent = color(if (notice.problem) android.R.attr.colorError else android.R.attr.colorAccent)
        val shape = GradientDrawable().apply {
            cornerRadius = 16 * density
            setColor(accent and 0xFFFFFF or (0x24 shl 24))
        }
        return LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL
            val pad = (16 * density).toInt()
            setPadding(pad, pad * 3 / 4, pad, pad * 3 / 4)
            background = RippleDrawable(ColorStateList.valueOf(accent and 0xFFFFFF or (0x33 shl 24)), shape, shape)
            setOnClickListener { notices.getOrNull(index)?.open?.invoke() }
            addView(ImageView(context).apply {
                setImageResource(notice.icon)
                imageTintList = ColorStateList.valueOf(accent)
                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            }, LayoutParams((28 * density).toInt(), (28 * density).toInt()).apply { marginEnd = pad })
            addView(LinearLayout(context).apply {
                orientation = VERTICAL
                addView(TextView(context).apply {
                    text = notice.title
                    setTextAppearance(android.R.style.TextAppearance_DeviceDefault_Medium)
                })
                addView(TextView(context).apply {
                    text = notice.summary
                    maxLines = 4
                    ellipsize = TextUtils.TruncateAt.END
                })
            }, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        }
    }

    /** The cards beside each other, each as wide as this, which stops only at one of them */
    private inner class Pager : HorizontalScrollView(context) {
        val cards = LinearLayout(context)
        var touched = false
        private var velocity = 0

        init {
            isHorizontalScrollBarEnabled = false
            overScrollMode = OVER_SCROLL_NEVER
            addView(cards, LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
        }

        fun left(index: Int) = index * (width + gap)

        override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
            val page = MeasureSpec.getSize(widthMeasureSpec)
            for (i in 0 until cards.childCount) cards.getChildAt(i).layoutParams.width = page
            super.onMeasure(widthMeasureSpec, heightMeasureSpec)
        }

        override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
            super.onLayout(changed, l, t, r, b)
            // Other cards, or as wide as another window
            if (!touched) scrollTo(left(current), 0)
        }

        override fun dispatchTouchEvent(event: MotionEvent): Boolean {
            if (event.actionMasked == MotionEvent.ACTION_DOWN) touched = true
            val handled = super.dispatchTouchEvent(event)
            if (event.actionMasked == MotionEvent.ACTION_UP || event.actionMasked == MotionEvent.ACTION_CANCEL) touched = false
            schedule()
            return handled
        }

        @SuppressLint("ClickableViewAccessibility")
        override fun onTouchEvent(event: MotionEvent): Boolean {
            velocity = 0
            val handled = super.onTouchEvent(event)
            if (event.actionMasked == MotionEvent.ACTION_UP || event.actionMasked == MotionEvent.ACTION_CANCEL) {
                val page = width + gap
                val index = when {
                    velocity > 0 -> scrollX / page + 1
                    velocity < 0 -> scrollX / page
                    else -> (scrollX + page / 2) / page
                }
                select(index.coerceIn(0, notices.lastIndex.coerceAtLeast(0)))
            }
            return handled
        }

        /** To the next card that way, in [onTouchEvent], instead of as far as the flick goes */
        override fun fling(velocityX: Int) {
            velocity = velocityX
        }
    }

    private companion object {
        const val INTERVAL_MS = 6000L
    }
}
