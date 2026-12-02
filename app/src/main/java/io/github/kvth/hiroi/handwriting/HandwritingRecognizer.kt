package io.github.kvth.hiroi.handwriting

import com.google.mlkit.common.model.DownloadConditions
import com.google.mlkit.common.model.RemoteModelManager
import com.google.mlkit.vision.digitalink.recognition.DigitalInkRecognition
import com.google.mlkit.vision.digitalink.recognition.DigitalInkRecognitionModel
import com.google.mlkit.vision.digitalink.recognition.DigitalInkRecognitionModelIdentifier
import com.google.mlkit.vision.digitalink.recognition.DigitalInkRecognizer
import com.google.mlkit.vision.digitalink.recognition.DigitalInkRecognizerOptions
import com.google.mlkit.vision.digitalink.recognition.Ink
import com.google.mlkit.vision.digitalink.recognition.RecognitionContext
import com.google.mlkit.vision.digitalink.recognition.WritingArea

/**
 * ML Kit's on-device handwriting recognition for Japanese: kanji, kana and Latin letters, in any
 * stroke order. Its model is downloaded from Google once, on first use; recognizing then needs
 * no network. Callbacks come on the main thread.
 */
class HandwritingRecognizer {
    private val model = DigitalInkRecognitionModel.builder(DigitalInkRecognitionModelIdentifier.JA).build()
    private val models = RemoteModelManager.getInstance()
    private var recognizer: DigitalInkRecognizer? = null
    private var closed = false

    /** Whether [prepare] found the model or downloaded it */
    val isReady get() = recognizer != null

    /**
     * Calls [ready] once the model is on the phone, downloading it first if it isn't (saying so
     * with [downloading]), or [failed] with why not (no connection, for instance).
     */
    fun prepare(downloading: () -> Unit, ready: () -> Unit, failed: (String) -> Unit) {
        fun open() {
            if (closed) return
            if (recognizer == null) {
                recognizer = DigitalInkRecognition.getClient(DigitalInkRecognizerOptions.builder(model).setMaxResultCount(MAX_CANDIDATES).build())
            }
            ready()
        }
        val fail = { error: Exception -> if (!closed) failed(error.message ?: error.javaClass.simpleName) }
        models.isModelDownloaded(model)
            .addOnSuccessListener { downloaded ->
                if (downloaded) return@addOnSuccessListener open()
                if (closed) return@addOnSuccessListener
                downloading()
                models.download(model, DownloadConditions.Builder().build())
                    .addOnSuccessListener { open() }
                    .addOnFailureListener(fail)
            }
            .addOnFailureListener(fail)
    }

    /**
     * What [ink], written in an area of [width] × [height], may be: the likeliest first, without
     * repeats. [preContext] is the text before where it goes, which helps tell look-alikes apart
     * (ロ and 口, へ and ヘ).
     */
    fun recognize(ink: Ink, width: Float, height: Float, preContext: String, done: (List<String>) -> Unit, failed: (String) -> Unit) {
        val recognizer = recognizer ?: return failed("Not ready")
        val context = RecognitionContext.builder().setPreContext(preContext.takeLast(PRE_CONTEXT_LENGTH)).setWritingArea(WritingArea(width, height)).build()
        recognizer.recognize(ink, context)
            .addOnSuccessListener { result -> if (!closed) done(result.candidates.map { it.text }.filter { it.isNotBlank() }.distinct()) }
            .addOnFailureListener { error -> if (!closed) failed(error.message ?: error.javaClass.simpleName) }
    }

    fun close() {
        closed = true
        recognizer?.close()
        recognizer = null
    }

    private companion object {
        const val MAX_CANDIDATES = 10
        /** ML Kit looks at about the last 20 characters */
        const val PRE_CONTEXT_LENGTH = 20
    }
}
