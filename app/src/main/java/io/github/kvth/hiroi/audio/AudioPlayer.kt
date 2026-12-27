package io.github.kvth.hiroi.audio

import android.content.Context
import android.media.AudioAttributes
import android.media.MediaPlayer
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.util.Log
import java.io.File
import java.util.Locale

/**
 * Plays word audio: downloaded recordings, the phone's Japanese text-to-speech, and Yomitan's
 * fallback sounds. One thing at a time, as Yomitan stops the playing audio for the next.
 * Call from the main thread; [release] when done.
 */
class AudioPlayer(context: Context) {
    private val context = context.applicationContext
    private var player: MediaPlayer? = null
    private var tts: TextToSpeech? = null
    private var ttsReady = false
    private val main = Handler(Looper.getMainLooper())

    /** What's being said, or will be once the engine has started */
    private var speech: Speech? = null
    private var speeches = 0

    private class Speech(val number: Int, val text: String, val volume: Int, val onEnd: () -> Unit, val onFailed: () -> Unit)

    fun play(bytes: ByteArray, volume: Int) {
        stop()
        // MediaPlayer plays files; the cache keeps the last recording.
        val file = File(context.cacheDir, "word-audio").apply { writeBytes(bytes) }
        start(volume) { setDataSource(file.path) }
    }

    /** Yomitan's fallback sound ("click" or "bloop"), for a word no source has audio for. */
    fun playFallback(sound: String, volume: Int) {
        if (sound !in listOf("click", "bloop")) return
        stop()
        start(volume) { context.assets.openFd("audio/fallback-$sound.mp3").use { setDataSource(it.fileDescriptor, it.startOffset, it.length) } }
    }

    /**
     * Speaks [text] with the phone's Japanese voice; the engine starts on first use. [onEnd] runs
     * once it's over, whether all was said, something else plays or it failed; [onFailed] (after
     * it) if there's no text-to-speech engine, it has no Japanese voice or it couldn't say it.
     * Both on the main thread.
     */
    fun speak(text: String, volume: Int, onEnd: () -> Unit = {}, onFailed: () -> Unit = {}) {
        stop()
        val speech = Speech(++speeches, text, volume, onEnd, onFailed).also { this.speech = it }
        if (ttsReady) say(speech) else if (tts == null) startEngine()
    }

    private fun startEngine() {
        lateinit var engine: TextToSpeech
        // Posted: without an engine, the constructor itself says so, before there's one to shut down
        engine = TextToSpeech(context) { status -> main.post { if (tts === engine) engineStarted(engine, status) } }
        tts = engine
    }

    private fun engineStarted(engine: TextToSpeech, status: Int) {
        val language = if (status == TextToSpeech.SUCCESS) engine.setLanguage(Locale.JAPANESE) else null
        ttsReady = language != null && language >= TextToSpeech.LANG_AVAILABLE
        if (ttsReady) {
            engine.setOnUtteranceProgressListener(progress)
            speech?.let(::say)
        } else {
            Log.w(TAG, "No Japanese text-to-speech (status $status, language $language)")
            engine.shutdown()
            tts = null
            speech?.let { speechOver(it.number, failed = true) }
        }
    }

    /** Told on the engine's threads; only a speech's last part has its number, but any may fail */
    private val progress = object : UtteranceProgressListener() {
        override fun onStart(id: String) {}

        override fun onDone(id: String) {
            id.toIntOrNull()?.let { main.post { speechOver(it, failed = false) } }
        }

        override fun onStop(id: String, interrupted: Boolean) {
            main.post { speechOver(numberOf(id), failed = false) }
        }

        @Deprecated("The engine's older way to say it failed")
        override fun onError(id: String) = onError(id, TextToSpeech.ERROR)

        override fun onError(id: String, errorCode: Int) {
            Log.w(TAG, "Text-to-speech failed ($errorCode)")
            main.post { speechOver(numberOf(id), failed = true) }
        }

        private fun numberOf(id: String) = id.substringBefore(':').toInt()
    }

    private fun say(speech: Speech) {
        val params = Bundle().apply { putFloat(TextToSpeech.Engine.KEY_PARAM_VOLUME, speech.volume / 100f) }
        val parts = SpeechParts.of(speech.text, TextToSpeech.getMaxSpeechInputLength())
        if (parts.isEmpty()) return speechOver(speech.number, failed = false)
        parts.forEachIndexed { i, part ->
            val id = if (i == parts.lastIndex) "${speech.number}" else "${speech.number}:$i"
            val queue = if (i == 0) TextToSpeech.QUEUE_FLUSH else TextToSpeech.QUEUE_ADD
            if (tts?.speak(part, queue, params, id) != TextToSpeech.SUCCESS) return speechOver(speech.number, failed = true)
        }
    }

    /** Speech [number] is over, unless another took its place */
    private fun speechOver(number: Int, failed: Boolean) {
        val over = speech?.takeIf { it.number == number } ?: return
        speech = null
        // What's left of it, if a part of it failed
        if (failed) tts?.stop()
        over.onEnd()
        if (failed) over.onFailed()
    }

    private fun start(volume: Int, source: MediaPlayer.() -> Unit) {
        player = runCatching {
            MediaPlayer().apply {
                setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
                source()
                setVolume(volume / 100f, volume / 100f)
                setOnCompletionListener {
                    Log.d(TAG, "Played ${it.duration} ms")
                    it.release()
                    if (player === it) player = null
                }
                prepare()
                start()
            }
        }.onFailure { Log.w(TAG, "Couldn't play audio", it) }.getOrNull()
    }

    fun stop() {
        player?.runCatching { stop(); release() }
        player = null
        tts?.stop()
        speech?.let { speechOver(it.number, failed = false) }
    }

    fun release() {
        stop()
        tts?.shutdown()
        tts = null
        ttsReady = false
    }

    private companion object {
        const val TAG = "HiroiAudio"
    }
}
