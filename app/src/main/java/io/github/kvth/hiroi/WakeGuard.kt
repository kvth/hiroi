package io.github.kvth.hiroi

import android.app.KeyguardManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.SystemClock
import android.util.Log
import io.github.kvth.hiroi.settings.Profiles
import io.github.kvth.hiroi.settings.profilePreferences

/**
 * Keeps a trigger from opening the overlay when the phone was only being woken: pressing the power
 * button to turn the screen on a little too long is the assistant's long press, which opened Hiroi
 * on the lock screen. So it doesn't open while the phone is locked (unless [KEY_LOCK_SCREEN] is on),
 * nor in the first [WAKE_MS] after the screen turned on, for a power button that unlocks with a
 * fingerprint.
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

    /** Whether a trigger now opens the overlay */
    fun allowsOpening(context: Context): Boolean {
        val sinceScreenOn = SystemClock.elapsedRealtime() - screenOnAt
        if (screenOnAt != 0L && sinceScreenOn < WAKE_MS) {
            Log.d(TAG, "not opening: the screen turned on $sinceScreenOn ms ago")
            return false
        }
        if (context.getSystemService(KeyguardManager::class.java).isKeyguardLocked && !opensOnLockScreen(context)) {
            Log.d(TAG, "not opening on the lock screen")
            return false
        }
        return true
    }

    fun opensOnLockScreen(context: Context): Boolean = settings(context).getBoolean(KEY_LOCK_SCREEN, false)

    fun setOpensOnLockScreen(context: Context, opens: Boolean) {
        settings(context).edit().putBoolean(KEY_LOCK_SCREEN, opens).apply()
    }

    private fun settings(context: Context) = context.profilePreferences(LookupActivity.PREFS, Profiles(context).default)
}
