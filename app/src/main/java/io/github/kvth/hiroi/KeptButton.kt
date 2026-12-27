package io.github.kvth.hiroi

import android.accessibilityservice.AccessibilityService
import android.annotation.SuppressLint
import android.app.KeyguardManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.PixelFormat
import android.graphics.Rect
import android.graphics.drawable.GradientDrawable
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.view.ContextThemeWrapper
import android.view.Gravity
import android.view.View
import android.view.ViewOutlineProvider
import android.view.WindowInsets
import android.view.WindowManager
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityWindowInfo
import android.widget.ImageView
import kotlin.math.roundToInt

/**
 * The round button kept on the screen while the overlay is closed, over every app, once the
 * overlay's was held ([keep]): tapped, it opens the overlay ([onOpen]); held, it's gone, and stays
 * so. A small window of the accessibility service's, so touches beside it are the app's, which can
 * still be read. It's where the overlay's round button is in the app in front ([OverlayPlaces]), so
 * the same place opens and closes the overlay.
 *
 * Not there while the overlay is, while the screen is captured for it ([hideForCapture]), with the
 * keyboard up, or while the phone is locked. On the main thread only.
 */
class KeptButton(private val service: AccessibilityService, private val onOpen: () -> Unit) {
    private val handler = Handler(Looper.getMainLooper())
    private val windowManager = service.getSystemService(WindowManager::class.java)
    private val places = OverlayPlaces(service)
    private val dp = service.resources.displayMetrics.density
    private val size = (OverlayBadge.SIZE_DP * dp).toInt()

    private var button: View? = null // null: not on the screen
    private var params = WindowManager.LayoutParams()
    private var app: String? = null // in front when the button was last placed
    private var dragging = false
    private var hiddenAt = 0L // for [afterGone]

    /** The screen is being captured, or the overlay opening on it */
    private var capturing = false

    private val updating = Runnable { update() }
    private val captureOver = Runnable {
        capturing = false
        update()
    }

    private val screen = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = update()
    }

    fun start() {
        service.registerReceiver(screen, IntentFilter().apply {
            addAction(Intent.ACTION_SCREEN_OFF)
            addAction(Intent.ACTION_SCREEN_ON)
            addAction(Intent.ACTION_USER_PRESENT)
        })
        update()
    }

    fun stop() {
        handler.removeCallbacksAndMessages(null)
        service.unregisterReceiver(screen)
        hide()
    }

    /** Another window in front or gone (an app, the keyboard, the lock screen): looked at once they're done changing */
    fun onEvent(event: AccessibilityEvent) {
        if (event.eventType and (AccessibilityEvent.TYPE_WINDOWS_CHANGED or AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED) == 0) return
        if (!kept(service) || handler.hasCallbacks(updating)) return
        handler.postDelayed(updating, UPDATE_MS)
    }

    /** Shows the button where it goes now, or hides it, as it should be */
    fun update() {
        handler.removeCallbacks(updating)
        if (!kept(service) || capturing || LookupActivity.open || !unlocked() || keyboardShowing()) return hide()
        if (dragging) return
        app = service.rootInActiveWindow?.packageName?.toString() ?: app
        place()
        if (button == null) show() else button?.let { windowManager.updateViewLayout(it, params) }
    }

    /** The screen turned, or light or dark now: the button made anew, in the theme's colours */
    fun onConfigurationChanged() {
        hide()
        update()
    }

    /** Off the screen until the overlay is open ([LookupActivity.open]), or hasn't come */
    fun hideForCapture() {
        capturing = true
        hide()
        handler.removeCallbacks(captureOver)
        handler.postDelayed(captureOver, CAPTURE_TIMEOUT_MS)
    }

    /** The overlay is open, or closing: the button is shown again once it's not */
    fun overlayChanged() {
        if (LookupActivity.open) {
            handler.removeCallbacks(captureOver)
            capturing = false
        }
        update()
    }

    /** Calls [then] once the button, hidden, is off the screen, so a screenshot doesn't have it */
    fun afterGone(then: () -> Unit) {
        val wait = hiddenAt + GONE_MS - SystemClock.uptimeMillis()
        if (hiddenAt != 0L && wait > 0) handler.postDelayed(then, wait) else then()
    }

    private fun unlocked() = service.getSystemService(PowerManager::class.java).isInteractive &&
        !service.getSystemService(KeyguardManager::class.java).isKeyguardLocked

    private fun keyboardShowing() = service.windows.any { it.type == AccessibilityWindowInfo.TYPE_INPUT_METHOD }

    private fun hide() {
        val shown = button ?: return
        button = null
        dragging = false
        hiddenAt = SystemClock.uptimeMillis()
        windowManager.removeViewImmediate(shown)
    }

    private fun show() {
        val view = build()
        button = view
        windowManager.addView(view, params)
    }

    /** The room the button can move in: as the overlay's round button's, clear of the system bars even where an app hides them, as the overlay shows them */
    private fun room(): Rect {
        val metrics = windowManager.currentWindowMetrics
        val bars = metrics.windowInsets.getInsetsIgnoringVisibility(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
        val margin = (8 * dp).toInt()
        val bounds = metrics.bounds
        return Rect(bars.left + margin, bars.top + margin, bounds.width() - bars.right - margin - size, bounds.height() - bars.bottom - margin - size)
    }

    private fun place() {
        val room = room()
        val (x, y) = app?.let(places::badge) ?: (1f to 1f)
        params = WindowManager.LayoutParams(
            size, size,
            WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL or
                WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN or WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
            PixelFormat.TRANSLUCENT,
        ).apply {
            gravity = Gravity.TOP or Gravity.LEFT
            // From the screen's corner, not the room's inside its bars
            fitInsetsTypes = 0
            layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
            alpha = ALPHA
            this.x = (room.left + x * room.width()).roundToInt()
            this.y = (room.top + y * room.height()).roundToInt()
            title = "Hiroi"
        }
    }

    @SuppressLint("ClickableViewAccessibility") // draggable's touches click it
    private fun build(): View {
        val themed = ContextThemeWrapper(service, R.style.Theme_Hiroi)
        fun color(attr: Int) = themed.obtainStyledAttributes(intArrayOf(attr)).run { getColor(0, 0).also { recycle() } }
        return ImageView(themed).apply {
            setImageResource(R.drawable.ic_launcher_foreground)
            setColorFilter(color(android.R.attr.textColorPrimary))
            background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(color(android.R.attr.colorBackground))
                setStroke((2 * dp).roundToInt(), color(android.R.attr.colorAccent))
            }
            outlineProvider = ViewOutlineProvider.BACKGROUND
            clipToOutline = true
            contentDescription = service.getString(R.string.kept_button)
            isClickable = true
            isLongClickable = true
            setOnClickListener { onOpen() }
            setOnLongClickListener {
                keep(service, false)
                // Not in the middle of its own touch
                handler.post(updating)
                true
            }
            var startX = 0
            var startY = 0
            draggable(
                onStart = {
                    dragging = true
                    startX = params.x
                    startY = params.y
                },
                onDrag = { dx, dy ->
                    val room = room()
                    params.x = (startX + dx.toInt()).coerceIn(room.left, maxOf(room.left, room.right))
                    params.y = (startY + dy.toInt()).coerceIn(room.top, maxOf(room.top, room.bottom))
                    if (isAttachedToWindow) windowManager.updateViewLayout(this, params)
                },
                onDrop = {
                    dragging = false
                    val room = room()
                    val place = OverlayPlaces.snapToEdge((params.x - room.left).toFloat(), (params.y - room.top).toFloat(), room.width().toFloat(), room.height().toFloat())
                    app?.let { places.setBadge(it, place) }
                    handler.post(updating)
                },
            )
        }
    }

    companion object {
        private const val KEY_KEPT = "round_button_kept"

        /** A little of what's under it shows through */
        private const val ALPHA = 0.8f

        /** Windows change several at once */
        private const val UPDATE_MS = 100L

        /** How long a window removed may still be on the screen: a few frames */
        private const val GONE_MS = 80L

        /** How long the overlay may take to open before the button is back without it */
        private const val CAPTURE_TIMEOUT_MS = 6000L

        /** Whether the round button stays on the screen when the overlay closes, whichever the app and profile */
        fun kept(context: Context): Boolean = prefs(context).getBoolean(KEY_KEPT, false)

        fun keep(context: Context, on: Boolean) = prefs(context).edit().putBoolean(KEY_KEPT, on).apply()

        private fun prefs(context: Context) = context.getSharedPreferences(HiroiAccessibilityService.PREFS, Context.MODE_PRIVATE)
    }
}
