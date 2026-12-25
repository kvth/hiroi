package io.github.kvth.hiroi

import android.app.KeyguardManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.Uri
import android.os.SystemClock
import android.provider.MediaStore
import android.util.Log
import android.view.accessibility.AccessibilityWindowInfo
import io.github.kvth.hiroi.settings.Profiles
import io.github.kvth.hiroi.settings.profilePreferences

/**
 * Keeps a trigger from opening the overlay when the phone was only being woken: pressing the power
 * button to turn the screen on a little too long is the assistant's long press, which opened Hiroi
 * on the lock screen. So it doesn't open while the phone is locked (unless [KEY_LOCK_SCREEN] is on,
 * or the camera is what shows there: [cameraOnLockScreen]), nor in the first [WAKE_MS] after the
 * screen turned on, for a power button that unlocks with a fingerprint.
 */
object WakeGuard {
    private const val TAG = "HiroiWakeGuard"

    /** How long after the screen turns on a trigger is taken for the press that woke the phone */
    const val WAKE_MS = 500L

    /** Open on the lock screen, for all profiles (kept in the default one's settings) */
    const val KEY_LOCK_SCREEN = "open_on_lock_screen"

    /** When the screen last turned on (elapsedRealtime), 0 if not since Hiroi started */
    @Volatile
    private var screenOnAt = 0L

    private var watching = false

    /** Starts noting when the screen turns on. The services call it: they run while it's off. */
    fun watch(context: Context) {
        synchronized(this) {
            if (watching) return
            watching = true
        }
        context.applicationContext.registerReceiver(object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                screenOnAt = SystemClock.elapsedRealtime()
            }
        }, IntentFilter(Intent.ACTION_SCREEN_ON))
    }

    /**
     * The overlay opens over the lock screen: the last trigger came while the phone was locked, and
     * [KEY_LOCK_SCREEN] is on or the camera was in front ([cameraInFront]). LookupActivity then
     * shows over the keyguard (setShowWhenLocked); what it starts beyond that asks to unlock first.
     */
    @Volatile
    var onLockScreen = false
        private set

    /** Whether a trigger now opens the overlay */
    fun allowsOpening(context: Context): Boolean {
        onLockScreen = false
        val sinceScreenOn = SystemClock.elapsedRealtime() - screenOnAt
        if (screenOnAt != 0L && sinceScreenOn < WAKE_MS) {
            Log.d(TAG, "not opening: the screen turned on $sinceScreenOn ms ago")
            return false
        }
        if (!context.getSystemService(KeyguardManager::class.java).isKeyguardLocked) return true
        if (opensOnLockScreen(context)) {
            onLockScreen = true
            return true
        }
        val camera = cameraInFront(context)
        if (camera == null) {
            Log.d(TAG, "not opening on the lock screen")
            return false
        }
        Log.d(TAG, "opening on the lock screen over the camera ($camera)")
        onLockScreen = true
        return true
    }

    /**
     * The camera app in front, over the lock screen, if it's that: the app of the window that's
     * active (as the accessibility service sees them; null without it) is one that takes photos
     * from the lock screen (the camera that double-pressing power or the lock screen's shortcut
     * opens), or at all, or shows the photos it took there ([cameraApps]). On the lock screen
     * itself the active window is the system's, so a camera only counts while it shows.
     */
    private fun cameraInFront(context: Context): String? {
        val service = HiroiAccessibilityService.instance ?: return null
        val active = service.windows.firstOrNull { it.isActive && it.type == AccessibilityWindowInfo.TYPE_APPLICATION }
            ?: return null
        val app = active.root?.packageName?.toString() ?: return null
        return app.takeIf { it in cameraApps(context) }
    }

    /**
     * The apps that take photos or videos, on the lock screen or not ([KEY_LOCK_SCREEN]'s
     * exception), and those that show the photos a camera took on the lock screen
     * (ACTION_REVIEW_SECURE: a gallery app a camera hands its photo to, which shows over the lock screen too)
     */
    private fun cameraApps(context: Context): Set<String> {
        val photo = Uri.parse("content://media/external/images/media/1")
        val intents = CAMERA_ACTIONS.map(::Intent) +
            MediaStore.ACTION_REVIEW_SECURE.let { action ->
                listOf(Intent(action), Intent(action).setType("image/jpeg"), Intent(action).setDataAndType(photo, "image/jpeg"))
            }
        return intents.flatMapTo(mutableSetOf()) { intent ->
            context.packageManager.queryIntentActivities(intent, 0).map { it.activityInfo.packageName }
        }
    }

    private val CAMERA_ACTIONS = listOf(
        MediaStore.INTENT_ACTION_STILL_IMAGE_CAMERA_SECURE,
        MediaStore.INTENT_ACTION_STILL_IMAGE_CAMERA,
        MediaStore.INTENT_ACTION_VIDEO_CAMERA,
        MediaStore.ACTION_IMAGE_CAPTURE_SECURE,
    )

    fun opensOnLockScreen(context: Context): Boolean = settings(context).getBoolean(KEY_LOCK_SCREEN, false)

    fun setOpensOnLockScreen(context: Context, opens: Boolean) {
        settings(context).edit().putBoolean(KEY_LOCK_SCREEN, opens).apply()
    }

    private fun settings(context: Context) = context.profilePreferences(LookupActivity.PREFS, Profiles(context).default)
}
