package io.github.kvth.hiroi.audio

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager

/**
 * Pauses the video or music playing while the overlay is open, and lets it play on when it
 * closes: Hiroi holds audio focus for a moment (AUDIOFOCUS_GAIN_TRANSIENT), which players take
 * as their cue to pause, and gives it back after, when they play on. Only players that follow
 * audio focus do (YouTube, ExoPlayer's), and only while they make sound: a muted one has no
 * focus to lose. Kept here, not by the activity, so the overlay opening again (another profile)
 * keeps the video paused rather than letting it play for a moment.
 */
object MediaPause {
    private var request: AudioFocusRequest? = null

    /** Takes audio focus, if Hiroi doesn't have it already. Call from the main thread. */
    fun hold(context: Context) {
        if (request != null) return
        val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
            .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
            // Someone pressing play in the player takes focus back; nothing to do then
            .setOnAudioFocusChangeListener { }
            .build()
        if (audio(context).requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED) request = focus
    }

    /** Gives audio focus back, so a player Hiroi paused plays on. */
    fun release(context: Context) {
        val focus = request ?: return
        request = null
        audio(context).abandonAudioFocusRequest(focus)
    }

    private fun audio(context: Context) = context.getSystemService(AudioManager::class.java)
}
