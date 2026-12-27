package io.github.kvth.hiroi

import android.accessibilityservice.AccessibilityButtonController
import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Bitmap
import android.util.Log
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.Display
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import android.view.accessibility.AccessibilityEvent
import io.github.kvth.hiroi.ocr.PaddleScreenOcr

class HiroiAccessibilityService : AccessibilityService() {

    private val buttonCallback = object : AccessibilityButtonController.AccessibilityButtonCallback() {
        override fun onClicked(controller: AccessibilityButtonController) = captureAndShow()
    }

    private val handler = Handler(Looper.getMainLooper())

    /** Whether Hiroi hid the keyboard for the overlay; it's given back when the overlay closes. */
    private var keyboardHidden = false

    /** While the overlay is closed to open again ([showAgain]): the keyboard isn't given back meanwhile. */
    private var reopening = false

    /** The round button on the screen while the overlay is closed, if it's kept there; null while the service is off */
    private var keptButton: KeptButton? = null

    /** When the last screenshot was taken: Android allows one a second. */
    private var lastScreenshotAt = 0L

    /** When the app the screen is from last scrolled or changed what it shows, for [moveAndShow] */
    private var lastChangeAt = 0L

    /** When the overlay last closed */
    private var overlayClosedAt = 0L

    override fun onServiceConnected() {
        instance = this
        // For Setup to tell, once it's off, that it was on: the phone stopping Hiroi switches it off
        getSharedPreferences(PREFS, MODE_PRIVATE).edit().putBoolean(KEY_WAS_ON, true).apply()
        accessibilityButtonController.registerAccessibilityButtonCallback(buttonCallback)
        WakeGuard.watch(this)
        // In case Hiroi stopped while it had the keyboard hidden
        softKeyboardController.setShowMode(SHOW_MODE_AUTO)
        keptButton?.stop()
        keptButton = KeptButton(this, ::openFromKeptButton).apply { start() }
    }

    override fun onUnbind(intent: Intent?): Boolean {
        accessibilityButtonController.unregisterAccessibilityButtonCallback(buttonCallback)
        restoreKeyboard()
        stopKeptButton()
        instance = null
        return super.onUnbind(intent)
    }

    override fun onDestroy() {
        stopKeptButton()
        instance = null
        super.onDestroy()
    }

    private fun stopKeptButton() {
        keptButton?.stop()
        keptButton = null
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        keptButton?.onConfigurationChanged()
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        if (event == null) return
        keptButton?.onEvent(event)
        if (event.eventType and (AccessibilityEvent.TYPE_VIEW_SCROLLED or AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED) == 0) return
        val app = event.packageName?.toString() ?: return
        if (app != packageName && (CaptureStore.sourcePackage == null || app == CaptureStore.sourcePackage)) lastChangeAt = SystemClock.uptimeMillis()
    }

    override fun onInterrupt() {}

    private fun captureAndShow() {
        // The volume keys' shortcut works on the lock screen
        if (!WakeGuard.allowsOpening(this)) return
        // Not opened as the assistant: no page address from the browser this time (a frozen screen keeps its own)
        if (!LookupActivity.keepsFrozen(this)) CaptureStore.assistUrl = null
        capture {
            CaptureStore.onClosed = null
            startActivity(LookupActivity.intent(this))
        }
    }

    /**
     * The kept round button tapped: the overlay opened on the screen as it is now. It may have
     * closed only just before (a page turned in a reader), so its window is waited for, and the
     * screenshot until Android allows another, as without one OCR has nothing to read.
     */
    private fun openFromKeptButton() {
        if (!WakeGuard.allowsOpening(this)) return
        keptButton?.hideForCapture()
        CaptureStore.assistUrl = null
        PaddleScreenOcr.prepareInBackground(this)
        val show = showAgain()
        afterOverlayGone(overlayClosedAt) { afterScreenshotAllowed { captureFresh(show) } }
    }

    /** The overlay opened, or is closing ([LookupActivity.open]): the kept round button goes, or is back */
    fun overlayChanged() {
        if (!LookupActivity.open) overlayClosedAt = SystemClock.uptimeMillis()
        // Closed to open again: not back meanwhile
        if (reopening) keptButton?.hideForCapture() else keptButton?.overlayChanged()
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
        // OCR loads its models (the first time) meanwhile
        PaddleScreenOcr.prepareInBackground(this)
        captureFresh(then)
    }

    /**
     * Does [move] in the app below once the overlay has closed and the app has the focus back,
     * which keys go to, waits until the app has answered it and is still, then opens the overlay
     * again on the screen as it is then. The keyboard stays as it was.
     */
    fun moveAndShow(move: AppMove) {
        val show = showAgain()
        val closing = SystemClock.uptimeMillis()
        afterOverlayGone(closing) {
            afterAppFocused(closing) {
                lastChangeAt = 0
                perform(move) {
                    afterAnswer(SystemClock.uptimeMillis()) { afterSettled(SystemClock.uptimeMillis()) { captureFresh(show) } }
                }
            }
        }
    }

    /** Does [move] in the app that has the focus, then calls [then], also if it couldn't be done */
    private fun perform(move: AppMove, then: () -> Unit) {
        if (!move.isArrow) {
            val scroll = PageScroll.of(this, down = move == AppMove.PAGE_DOWN) ?: return then()
            dispatch(scroll.drag, then) { dispatch(scroll.hold, then, then) }
            return
        }
        val pressed = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            performGlobalAction(if (move == AppMove.ARROW_LEFT) GLOBAL_ACTION_DPAD_LEFT else GLOBAL_ACTION_DPAD_RIGHT)
        if (!pressed) Log.w(TAG, "$move not pressed")
        then()
    }

    /** Touches the app as [gesture] says, then calls [then], or [failed] if something else touched the screen meanwhile */
    private fun dispatch(gesture: GestureDescription, failed: () -> Unit, then: () -> Unit) {
        val sent = dispatchGesture(gesture, object : GestureResultCallback() {
            override fun onCompleted(gestureDescription: GestureDescription?) = then()

            override fun onCancelled(gestureDescription: GestureDescription?) {
                Log.w(TAG, "Scroll gesture cancelled")
                failed()
            }
        }, handler)
        if (!sent) {
            Log.w(TAG, "Scroll gesture not dispatched")
            failed()
        }
    }

    /** Calls [then] once another app's window has the focus, or after [OVERLAY_GONE_TIMEOUT_MS] */
    private fun afterAppFocused(since: Long, then: () -> Unit) {
        val focused = windows.any { it.type == AccessibilityWindowInfo.TYPE_APPLICATION && it.isFocused && it.root?.packageName != packageName }
        if (focused || SystemClock.uptimeMillis() - since > OVERLAY_GONE_TIMEOUT_MS) {
            if (!focused) Log.w(TAG, "The app below has no focus")
            then()
        } else {
            handler.postDelayed({ afterAppFocused(since, then) }, POLL_MS)
        }
    }

    /** Calls [then] once the app has changed what it shows since [lastChangeAt] was cleared, or after [ANSWER_TIMEOUT_MS] from [since] for one that doesn't */
    private fun afterAnswer(since: Long, then: () -> Unit) {
        if (lastChangeAt > 0 || SystemClock.uptimeMillis() - since > ANSWER_TIMEOUT_MS) {
            then()
        } else {
            handler.postDelayed({ afterAnswer(since, then) }, POLL_MS)
        }
    }

    /**
     * Reads the screen again as the app shows it now, once the overlay has closed, and opens the
     * overlay again on it: through the overlay, neither the app's text nor a screenshot without
     * it can be had. A web page is waited for as on a trigger ([captureNow]), and the screenshot
     * until Android allows another, but not the app to be still: a video's subtitle is read as it is.
     */
    fun captureAgainAndShow() {
        val show = showAgain()
        afterOverlayGone(SystemClock.uptimeMillis()) { afterScreenshotAllowed { captureFresh(show) } }
    }

    /** What opens the overlay again once it has closed for the app below; the keyboard isn't given back meanwhile. */
    private fun showAgain(): () -> Unit {
        reopening = true
        return {
            reopening = false
            // The closed overlay's, if it hasn't gone all the way yet (an assistant session ends with it)
            CaptureStore.onClosed?.invoke()
            CaptureStore.onClosed = null
            startActivity(LookupActivity.intent(this).addFlags(Intent.FLAG_ACTIVITY_NO_ANIMATION))
        }
    }

    /** Calls [then] once the overlay has closed and its window is off the screen, or after [OVERLAY_GONE_TIMEOUT_MS] */
    private fun afterOverlayGone(since: Long, then: () -> Unit) {
        val gone = !LookupActivity.showing && windows.none { !it.isKeptButton(this) && it.root?.packageName == packageName }
        if (gone || SystemClock.uptimeMillis() - since > OVERLAY_GONE_TIMEOUT_MS) {
            if (!gone) Log.w(TAG, "The overlay is still on screen")
            then()
        } else {
            handler.postDelayed({ afterOverlayGone(since, then) }, POLL_MS)
        }
    }

    /**
     * Calls [then] once the app has gone [SETTLED_MS] without scrolling or changing what it shows
     * (a page turning can take a while), or after [SETTLE_TIMEOUT_MS] for one that never stops (a video),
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

    /** Calls [then] once Android allows another screenshot */
    private fun afterScreenshotAllowed(then: () -> Unit) {
        val wait = lastScreenshotAt + SCREENSHOT_INTERVAL_MS - SystemClock.uptimeMillis()
        if (wait > 0) handler.postDelayed(then, wait) else then()
    }

    /** [capture] without keeping a frozen screen */
    private fun captureFresh(then: () -> Unit) {
        keptButton?.hideForCapture()
        if (keyboardShowing() && softKeyboardController.setShowMode(SHOW_MODE_HIDDEN)) {
            keyboardHidden = true
            afterKeyboardGone(SystemClock.uptimeMillis()) { captureNow(then) }
        } else {
            captureNow(then)
        }
    }

    private fun keyboardShowing() = windows.any { it.type == AccessibilityWindowInfo.TYPE_INPUT_METHOD }

    /**
     * Whether the focused field is being typed in: the keyboard is up, or Hiroi hid it for the
     * overlay (before this capture, or for the overlay that closed to open again)
     */
    private fun typing() = keyboardHidden || keyboardShowing()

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
        if (!keyboardHidden || reopening) return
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
        // Triggered again while a page is waited for: the overlay opens once it's there
        if (awaitingPage) return
        val capture = AccessibilityCapture.capture(this, typing())
        val since = SystemClock.uptimeMillis()
        val done = { read: Capture ->
            awaitingPage = false
            captured(read, then)
        }
        when {
            capture.unbuiltPages.isNotEmpty() -> {
                awaitingPage = true
                awaitPage(capture, read = false, since, PAGE_TIMEOUT_MS, done)
            }
            // Read once more: Chrome may still have been changing it
            capture.showsPage -> {
                awaitingPage = true
                handler.postDelayed({ awaitPage(capture, read = true, since, PAGE_CHANGING_TIMEOUT_MS, done) }, PAGE_SAME_MS)
            }
            else -> captured(capture, then)
        }
    }

    /** While [awaitPage] waits for a page before the overlay opens */
    private var awaitingPage = false

    /**
     * A web page Chrome hasn't built yet when Hiroi is triggered (AnkiDroid's first card, a
     * Jitendex entry left to OCR) is waited for before the overlay opens: once it shows, Android
     * no longer lets accessibility services read the app below, which an app's activity covers
     * even where its window takes no touches (only the system's own windows don't count). The
     * WebViews in [capture] are asked every [PAGE_POLL_MS] whether they have their page's views
     * ([AccessibilityCapture.pageBuilt]); once one has ([read]), the screen is read again until
     * two reads [PAGE_SAME_MS] apart are the same, as Chrome lays the page out in steps and the
     * app may still be adding to it (AnkiDroid's answer buttons). A page already built is read
     * again the same way ([read]): Chrome puts what changed on a page in its views only once it's
     * asked for them, a moment later, so a page of mokuro's reader read right after it was turned
     * had the lines where Chrome had them before, or not yet, and OCR read the text there instead.
     * After [timeout] the screen is read as it is then, as the screenshot OCR reads is taken then
     * (the app may have changed meanwhile), what's missing left to OCR. Doesn't block, unlike each read.
     */
    private fun awaitPage(capture: Capture, read: Boolean, since: Long, timeout: Long, then: (Capture) -> Unit) {
        val waited = SystemClock.uptimeMillis() - since
        val built = !read && AccessibilityCapture.pageBuilt(capture.unbuiltPages)
        val again = if (read || built) AccessibilityCapture.capture(this, typing()) else null
        when {
            waited >= timeout -> {
                Log.d(TAG, if (read) "The page still changing after $waited ms" else "WebView without its page's views after $waited ms")
                then(again ?: AccessibilityCapture.capture(this, typing()))
            }
            again == null -> handler.postDelayed({ awaitPage(capture, false, since, timeout, then) }, PAGE_POLL_MS)
            read && again.blocks == capture.blocks -> {
                Log.d(TAG, "Page read after ${SystemClock.uptimeMillis() - since} ms")
                then(again)
            }
            // Gone back to nothing: waited for again
            again.unbuiltPages.isNotEmpty() && !AccessibilityCapture.pageBuilt(again.unbuiltPages) -> awaitPage(again, false, since, timeout, then)
            else -> handler.postDelayed({ awaitPage(again, true, since, timeout, then) }, PAGE_SAME_MS)
        }
    }

    /** [capture] as the overlay's, with a screenshot of the screen, then [then] */
    private fun captured(capture: Capture, then: () -> Unit) {
        CaptureStore.update(capture.blocks, capture.ignored, tree = capture.raw)
        CaptureStore.source = capture.source
        CaptureStore.sourcePackage = rootInActiveWindow?.packageName?.toString()
        CaptureStore.screenshot = null
        val button = keptButton ?: return screenshot(then)
        button.afterGone { screenshot(then) }
    }

    private fun screenshot(then: () -> Unit) {
        lastScreenshotAt = SystemClock.uptimeMillis()
        takeScreenshot(Display.DEFAULT_DISPLAY, mainExecutor, object : TakeScreenshotCallback {
            override fun onSuccess(result: ScreenshotResult) {
                result.hardwareBuffer.use { buffer ->
                    // A software copy: hardware bitmaps' pixels can't be read, nor kept after the buffer closes.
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

    companion object {
        private const val TAG = "HiroiCapture"
        private const val POLL_MS = 30L
        private const val KEYBOARD_TIMEOUT_MS = 1000L

        /** How long apps take to lay themselves out again once the keyboard is gone (its animation is over by then). */
        private const val RELAYOUT_MS = 250L

        /** How long the app below takes to get the focus back once the overlay has closed. */
        private const val REFOCUS_MS = 300L

        /** How long the overlay may take to close, and the app below to get the focus, before an arrow key is pressed anyway */
        private const val OVERLAY_GONE_TIMEOUT_MS = 1000L

        /** How long an app may take to start changing what it shows after an arrow key (a page's picture to load) */
        private const val ANSWER_TIMEOUT_MS = 600L

        /** How long an app has to stay still after an arrow key before the screen is read again */
        private const val SETTLED_MS = 200L
        private const val SETTLE_TIMEOUT_MS = 2000L

        /**
         * How often a web page not built yet is asked for, how long apart two reads of it must be
         * the same, and how long it's waited for before the overlay opens without it ([awaitPage])
         */
        private const val PAGE_POLL_MS = 50L
        private const val PAGE_SAME_MS = 150L
        private const val PAGE_TIMEOUT_MS = 3000L

        /** How long a page already built is read again while it changes (a page still animating) */
        private const val PAGE_CHANGING_TIMEOUT_MS = 1000L

        /** Android's limit on screenshots, with some margin */
        private const val SCREENSHOT_INTERVAL_MS = 1050L

        /** Set while the user has the service enabled; the assistant session uses it for a full-screen capture. */
        @Volatile
        var instance: HiroiAccessibilityService? = null
            private set

        const val PREFS = "accessibility_service"

        /** Whether this window is the round button Hiroi keeps on the screen ([KeptButton]), which isn't the screen's */
        fun AccessibilityWindowInfo.isKeptButton(service: AccessibilityService) =
            type == AccessibilityWindowInfo.TYPE_ACCESSIBILITY_OVERLAY && root?.packageName == service.packageName

        /** Whether the service has been on since Hiroi was installed */
        const val KEY_WAS_ON = "was_on"
    }
}
