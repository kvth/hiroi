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
import io.github.kvth.hiroi.R

/**
 * ML Kit's on-device handwriting recognition for Japanese: kanji, kana and Latin letters, in any
 * stroke order (the [HandwritingPad] keeps the kanji). Its model is downloaded from Google once, on first use; recognizing then needs
 * no network. Callbacks come on the main thread.
 */
class HandwritingRecognizer : KanjiRecognizer {
    private val model = DigitalInkRecognitionModel.builder(DigitalInkRecognitionModelIdentifier.JA).build()
    private val models = RemoteModelManager.getInstance()
    private var recognizer: DigitalInkRecognizer? = null
    private var closed = false

    /** Whether [prepare] found the model or downloaded it */
    override val isReady get() = recognizer != null

    override val waitMessage = R.string.handwriting_downloading

    /**
     * Calls [ready] once the model is on the phone, downloading it first if it isn't (saying so
     * with [waiting]), or [failed] with why not (no connection, for instance).
     */
    override fun prepare(waiting: () -> Unit, ready: () -> Unit, failed: (String) -> Unit) {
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
                waiting()
                models.download(model, DownloadConditions.Builder().build())
                    .addOnSuccessListener { open() }
                    .addOnFailureListener(fail)
            }
            .addOnFailureListener(fail)
    }

    /** What [strokes], written alone in an area of [width] × [height], may be: the likeliest first, without repeats */
    override fun recognize(strokes: List<List<InkPoint>>, width: Float, height: Float, done: (List<String>) -> Unit, failed: (String) -> Unit) {
        val recognizer = recognizer ?: return failed("Not ready")
        val ink = Ink.builder().apply {
            for (stroke in strokes) addStroke(Ink.Stroke.builder().apply { stroke.forEach { addPoint(Ink.Point.create(it.x, it.y, it.time)) } }.build())
        }.build()
        val context = RecognitionContext.builder().setPreContext("").setWritingArea(WritingArea(width, height)).build()
        recognizer.recognize(ink, context)
            .addOnSuccessListener { result -> if (!closed) done(result.candidates.map { it.text }.filter { it.isNotBlank() }.distinct()) }
            .addOnFailureListener { error -> if (!closed) failed(error.message ?: error.javaClass.simpleName) }
    }

    override fun close() {
        closed = true
        recognizer?.close()
        recognizer = null
    }

    private companion object {
        /** Kana and letters among them are dropped, so more than are shown */
        const val MAX_CANDIDATES = 20
    }
}
