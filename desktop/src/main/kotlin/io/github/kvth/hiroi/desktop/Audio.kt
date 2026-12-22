package io.github.kvth.hiroi.desktop

import javafx.application.Platform
import javafx.scene.media.Media
import javafx.scene.media.MediaPlayer
import java.io.File
import java.util.concurrent.TimeUnit

/** Word audio and Yomitan's fallback sounds, with JavaFX's media player; text-to-speech with speech-dispatcher's spd-say */
object Audio {
    /** Kept while it plays, or it stops */
    private var player: MediaPlayer? = null

    fun play(audio: ByteArray, volume: Int) {
        val file = File.createTempFile("hiroi-audio", sniff(audio), File(Paths.cache, "audio").apply { mkdirs() })
        file.writeBytes(audio)
        file.deleteOnExit()
        play(file.toURI().toString(), volume) { file.delete() }
    }

    fun playFallback(sound: String, volume: Int) {
        if (sound == "none") return
        val url = Audio::class.java.classLoader.getResource("audio/fallback-$sound.mp3") ?: return
        play(url.toExternalForm(), volume) {}
    }

    private fun play(url: String, volume: Int, done: () -> Unit) = Platform.runLater {
        runCatching {
            player?.dispose()
            player = MediaPlayer(Media(url)).apply {
                this.volume = volume.coerceIn(0, 100) / 100.0
                setOnEndOfMedia { dispose(); done() }
                setOnError { log("Can't play audio: $error"); done() }
                play()
            }
        }.onFailure { log("Can't play audio", it); done() }
    }

    /** Says [text] in Japanese with spd-say; [onFailure] if there's none */
    fun speak(text: String, volume: Int, onFailure: () -> Unit) {
        if (!ScreenGrabber.onPath("spd-say")) return onFailure()
        Thread {
            val ok = runCatching {
                val process = ProcessBuilder("spd-say", "-w", "-l", "ja", "-i", ((volume - 50) * 2).coerceIn(-100, 100).toString(), "--", text)
                    .redirectErrorStream(true).redirectOutput(ProcessBuilder.Redirect.DISCARD).start()
                process.waitFor(10, TimeUnit.SECONDS) && process.exitValue() == 0
            }.getOrDefault(false)
            if (!ok) Platform.runLater(onFailure)
        }.apply { isDaemon = true }.start()
    }

    /** The file's extension by its first bytes, for the player to tell MP3 from the rest */
    private fun sniff(audio: ByteArray): String = when {
        audio.size > 4 && audio[0] == 'O'.code.toByte() && audio[1] == 'g'.code.toByte() -> ".ogg"
        audio.size > 12 && String(audio, 8, 4, Charsets.US_ASCII) == "WAVE" -> ".wav"
        audio.size > 8 && String(audio, 4, 4, Charsets.US_ASCII) == "ftyp" -> ".m4a"
        else -> ".mp3"
    }
}
