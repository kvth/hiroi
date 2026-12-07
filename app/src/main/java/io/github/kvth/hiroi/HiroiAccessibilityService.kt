package io.github.kvth.hiroi

import android.accessibilityservice.AccessibilityButtonController
import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.content.Intent
import android.graphics.Bitmap
import android.util.Log
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.Display
import android.view.ViewConfiguration
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import android.view.accessibility.AccessibilityEvent
import java.util.concurrent.Executors

class HiroiAccessibilityService : AccessibilityService() {

    private val buttonCallback = object : AccessibilityButtonController.AccessibilityButtonCallback() {
        override fun onClicked(controller: AccessibilityButtonController) = captureAndShow()
    }

    private val handler = Handler(Looper.getMainLooper())

    /** Whether Hiroi hid the keyboard for the overlay; it's given back when the overlay closes. */
    private var keyboardHidden = false

    /** While [scrollAndShow] has the overlay closed: the keyboard isn't given back meanwhile. */
    private var scrolling = false

    /** When the last screenshot was taken: Android allows one a second. */
    private var lastScreenshotAt = 0L

    /** When the app the screen is from last scrolled or changed what it shows, for [scrollAndShow] */
    private var lastChangeAt = 0L

    override fun onServiceConnected() {
        instance = this
        // For Setup to tell, once it's off, that it was on: the phone stopping Hiroi switches it off
        getSharedPreferences(PREFS, MODE_PRIVATE).edit().putBoolean(KEY_WAS_ON, true).apply()
        accessibilityButtonController.registerAccessibilityButtonCallback(buttonCallback)
        // In case Hiroi stopped while it had the keyboard hidden
        softKeyboardController.setShowMode(SHOW_MODE_AUTO)
    }

    override fun onUnbind(intent: Intent?): Boolean {
        accessibilityButtonController.unregisterAccessibilityButtonCallback(buttonCallback)
        restoreKeyboard()
        instance = null
        return super.onUnbind(intent)
    }

    override fun onDestroy() {
        instance = null
        super.onDestroy()
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        if (event == null || event.eventType and (AccessibilityEvent.TYPE_VIEW_SCROLLED or AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED) == 0) return
        val app = event.packageName?.toString() ?: return
        if (app != packageName && (CaptureStore.sourcePackage == null || app == CaptureStore.sourcePackage)) lastChangeAt = SystemClock.uptimeMillis()
    }

    override fun onInterrupt() {}

    private fun captureAndShow() {
        // Not opened as the assistant: no page address from the browser this time (a frozen screen keeps its own)
        if (!LookupActivity.keepsFrozen(this)) CaptureStore.assistUrl = null
        capture {
            CaptureStore.onClosed = null
            startActivity(LookupActivity.intent(this))
        }
    }

    /**
     * Captures the screen's text and a screenshot (for OCR), then calls [then] on the main thread.
     * Both must happen before the overlay opens, or they show the overlay instead of the app.
     *
     * An open keyboard is hidden first: the overlay would close it anyway (it takes the focus),
     * and the app below would then lay itself out again, its text no longer where its boxes are.
     * So the capture waits until the keyboard is gone and the app has moved its text; the
     * keyboard may come back when the overlay closes ([restoreKeyboard]).
     */
    fun capture(then: () -> Unit) {
        // Triggered again with the overlay open on a frozen screen: it keeps the moment it shows.
        if (LookupActivity.keepsFrozen(this)) {
            then()
            return
        }
        captureFresh(then)
    }

    /**
     * Does [scroll] again with one finger on the app below once the overlay has closed, waits
     * until the app has stopped moving, then opens the overlay again on the screen as it is then.
     * The overlay has to close: from Android 15 on, touches don't go through an app's activity
     * to another app's, even where its window doesn't take them. The keyboard stays as it was.
     */
    fun scrollAndShow(scroll: AppScroll) {
        scrolling = true
        val strokes = scroll.strokes(ViewConfiguration.get(this).scaledMinimumFlingVelocity)
        val show = {
            scrolling = false
            // The closed overlay's, if it hasn't gone all the way yet (an assistant session ends with it)
            CaptureStore.onClosed?.invoke()
            CaptureStore.onClosed = null
            startActivity(LookupActivity.intent(this).addFlags(Intent.FLAG_ACTIVITY_NO_ANIMATION))
        }
        val settled = {
            lastChangeAt = SystemClock.uptimeMillis()
            afterSettled(SystemClock.uptimeMillis()) { captureFresh(show) }
        }
        fun dispatch(gesture: GestureDescription, next: () -> Unit) {
            val sent = dispatchGesture(gesture, object : GestureResultCallback() {
                override fun onCompleted(gestureDescription: GestureDescription?) = next()

                // Something else touched the screen meanwhile: the app may have moved all the same
                override fun onCancelled(gestureDescription: GestureDescription?) {
                    Log.w(TAG, "Scroll gesture cancelled")
                    settled()
                }
            }, handler)
            if (!sent) {
                Log.w(TAG, "Scroll gesture not dispatched")
                settled()
            }
        }
        afterOverlayGone(SystemClock.uptimeMillis()) {
            Log.d(TAG, "Scrolling: ${strokes.drag.duration} ms${if (strokes.hold != null) ", then held" else ""}")
            dispatch(strokes.dragGesture()) {
                strokes.holdGesture()?.let { dispatch(it, settled) } ?: settled()
            }
        }
    }

    /** Calls [then] once the overlay has closed and its window is off the screen, or after [OVERLAY_GONE_TIMEOUT_MS] */
    private fun afterOverlayGone(since: Long, then: () -> Unit) {
        val gone = !LookupActivity.showing && windows.none { it.root?.packageName == packageName }
        if (gone || SystemClock.uptimeMillis() - since > OVERLAY_GONE_TIMEOUT_MS) {
            if (!gone) Log.w(TAG, "The overlay is still on screen")
            then()
        } else {
            handler.postDelayed({ afterOverlayGone(since, then) }, POLL_MS)
        }
    }

    /**
     * Calls [then] once the app has gone [SETTLED_MS] without scrolling or changing what it shows
     * (a fling can take a while), or after [SETTLE_TIMEOUT_MS] for one that never stops (a video),
     * and no sooner than Android allows another screenshot.
     */
    private fun afterSettled(since: Long, then: () -> Unit) {
        val now = SystemClock.uptimeMillis()
        val still = now - lastChangeAt >= SETTLED_MS || now - since > SETTLE_TIMEOUT_MS
        if (still && now - lastScreenshotAt >= SCREENSHOT_INTERVAL_MS) {
            then()
        } else {
            handler.postDelayed({ afterSettled(since, then) }, POLL_MS)
        }
    }

    /** [capture] without keeping a frozen screen */
    private fun captureFresh(then: () -> Unit) {
        if (keyboardShowing() && softKeyboardController.setShowMode(SHOW_MODE_HIDDEN)) {
            keyboardHidden = true
            afterKeyboardGone(SystemClock.uptimeMillis()) { captureNow(then) }
        } else {
            captureNow(then)
        }
    }

    private fun keyboardShowing() = windows.any { it.type == AccessibilityWindowInfo.TYPE_INPUT_METHOD }

    /** Calls [then] once the keyboard's window is gone and the app below has had time to lay itself out again. */
    private fun afterKeyboardGone(since: Long, then: () -> Unit) {
        if (!keyboardShowing() || SystemClock.uptimeMillis() - since > KEYBOARD_TIMEOUT_MS) {
            handler.postDelayed(then, RELAYOUT_MS)
        } else {
            handler.postDelayed({ afterKeyboardGone(since, then) }, POLL_MS)
        }
    }

    /**
     * Lets the keyboard show again after the overlay that hid it has closed, and opens it again
     * for the field that had it, as a tap on that field would, so typing can go on.
     */
    fun restoreKeyboard() {
        if (!keyboardHidden || scrolling) return
        keyboardHidden = false
        softKeyboardController.setShowMode(SHOW_MODE_AUTO)
        // Once the app has its focus back
        handler.postDelayed({
            if (!LookupActivity.showing) {
                rootInActiveWindow?.findFocus(AccessibilityNodeInfo.FOCUS_INPUT)
                    ?.takeIf { it.isEditable }
                    ?.performAction(AccessibilityNodeInfo.ACTION_CLICK)
            }
        }, REFOCUS_MS)
    }

    private fun captureNow(then: () -> Unit) {
        val capture = AccessibilityCapture.capture(this)
        CaptureStore.update(capture.blocks, capture.ignored, tree = capture.raw, unbuiltPages = capture.unbuiltPages)
        CaptureStore.source = capture.source
        CaptureStore.sourcePackage = rootInActiveWindow?.packageName?.toString()
        CaptureStore.screenshot = null
        lastScreenshotAt = SystemClock.uptimeMillis()
        takeScreenshot(Display.DEFAULT_DISPLAY, mainExecutor, object : TakeScreenshotCallback {
            override fun onSuccess(result: ScreenshotResult) {
                result.hardwareBuffer.use { buffer ->
                    // A software copy: hardware bitmaps can't be read by ML Kit or kept after the buffer closes.
                    CaptureStore.screenshot = Bitmap.wrapHardwareBuffer(buffer, result.colorSpace)
                        ?.copy(Bitmap.Config.ARGB_8888, false)
                }
                then()
            }

            override fun onFailure(errorCode: Int) {
                // e.g. a second trigger within a second (Android's limit) or a window that forbids screenshots
                Log.w(TAG, "No screenshot (error $errorCode)")
                then()
            }
        })
    }

    /**
     * Reads the screen again, on a thread of its own, if one of [pages] (the WebViews a capture had
     * nothing of the page in) has its page's views by now, and calls [then] on the main thread with
     * that capture, or with null if none has, or Android didn't let the service reach their window
     * within [REACH_TIMEOUT_MS]. For the overlay, which makes itself untouchable meanwhile: Android
     * hides from accessibility services the windows a touchable one covers.
     */
    fun readPage(pages: List<AccessibilityNodeInfo>, then: (Capture?) -> Unit) {
        pageReader.execute {
            val started = SystemClock.uptimeMillis()
            var built = AccessibilityCapture.pageBuilt(pages)
            while (built == null && SystemClock.uptimeMillis() - started < REACH_TIMEOUT_MS) {
                Thread.sleep(REACH_POLL_MS)
                built = AccessibilityCapture.pageBuilt(pages)
            }
            // The page's window in the windows the capture walks, once the service has heard it's back
            val ids = pages.map { it.windowId }.toSet()
            while (built == true && windows.none { it.id in ids } && SystemClock.uptimeMillis() - started < REACH_TIMEOUT_MS) Thread.sleep(REACH_POLL_MS)
            val reached = SystemClock.uptimeMillis() - started
            val capture = if (built == true) AccessibilityCapture.capture(this) else null
            when (built) {
                null -> Log.d(TAG, "The page's window not reachable within $REACH_TIMEOUT_MS ms")
                false -> Log.d(TAG, "Page not built yet (reached in $reached ms)")
                true -> Log.d(TAG, "Page built: read again in ${SystemClock.uptimeMillis() - started} ms (reached in $reached ms)")
            }
            handler.post { then(capture) }
        }
    }

    private val pageReader by lazy { Executors.newSingleThreadExecutor() }

    companion object {
        private const val TAG = "HiroiCapture"
        private const val POLL_MS = 30L
        private const val KEYBOARD_TIMEOUT_MS = 1000L

        /** How long apps take to lay themselves out again once the keyboard is gone (its animation is over by then). */
        private const val RELAYOUT_MS = 250L

        /** How long the app below takes to get the focus back once the overlay has closed. */
        private const val REFOCUS_MS = 300L

        /** How long the overlay may take to close before a scroll is handed to the app below anyway */
        private const val OVERLAY_GONE_TIMEOUT_MS = 1000L

        /** How long an app has to stay still after a scroll before the screen is read again */
        private const val SETTLED_MS = 200L
        private const val SETTLE_TIMEOUT_MS = 2000L

        /** How long the overlay's window may take to stop covering the app's for [readPage] */
        private const val REACH_TIMEOUT_MS = 300L
        private const val REACH_POLL_MS = 10L

        /** Android's limit on screenshots, with some margin */
        private const val SCREENSHOT_INTERVAL_MS = 1050L

        /** Set while the user has the service enabled; the assistant session uses it for a full-screen capture. */
        @Volatile
        var instance: HiroiAccessibilityService? = null
            private set

        const val PREFS = "accessibility_service"

        /** Whether the service has been on since Hiroi was installed */
        const val KEY_WAS_ON = "was_on"
    }
}
