package io.github.kvth.hiroi.handwriting

import android.content.Context
import android.os.Handler
import android.os.Looper
import io.github.kvth.hiroi.R
import io.github.kvth.hiroi.RustSetup
import io.github.kvth.hiroi.ocr.PaddleScreenOcr
import io.github.kvth.hiroi.settings.KanjiPageSettings
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/** A point of a stroke as it was written: where, and when (ms) */
class InkPoint(val x: Float, val y: Float, val time: Long)

/**
 * What tells which kanji the strokes written in the [HandwritingPad] may be: ML Kit
 * ([HandwritingRecognizer]), the strokes compared with KanjiVG's ([StrokeRecognizer]) or OCR's
 * recognizer reading them as a picture ([OcrRecognizer]). Callbacks come on the main thread, and
 * none after [close].
 */
interface KanjiRecognizer {
    /** Whether [prepare] got it ready */
    val isReady: Boolean

    /** What the pad says while [prepare] takes a while (a download, models loading) */
    val waitMessage: Int

    /** Calls [ready] once it can recognize (saying it takes a while with [waiting] first, if it does), or [failed] with why not */
    fun prepare(waiting: () -> Unit, ready: () -> Unit, failed: (String) -> Unit)

    /** What [strokes], written alone in a box [width] × [height], may be: the likeliest first, without repeats (kana and letters too, which the pad leaves out) */
    fun recognize(strokes: List<List<InkPoint>>, width: Float, height: Float, done: (List<String>) -> Unit, failed: (String) -> Unit)

    fun close()

    companion object {
        /** The recognizer [KanjiPageSettings.handwriting] names, strict as [KanjiPageSettings.strictStrokeOrder] says */
        fun of(context: Context, settings: KanjiPageSettings): KanjiRecognizer = when (settings.handwriting) {
            KanjiPageSettings.STROKES -> StrokeRecognizer(settings.strictStrokeOrder)
            KanjiPageSettings.OCR -> OcrRecognizer(context.applicationContext)
            else -> HandwritingRecognizer()
        }

        /** [strokes] as the core takes them: each stroke's x, y, x, y… */
        fun coordinates(strokes: List<List<InkPoint>>): List<FloatArray> = strokes.map { stroke ->
            FloatArray(stroke.size * 2).also { a -> stroke.forEachIndexed { i, p -> a[2 * i] = p.x; a[2 * i + 1] = p.y } }
        }
    }
}

/** A recognizer whose work blocks: done on a thread of its own, one thing after another, its answers handed to the main thread */
abstract class BackgroundRecognizer : KanjiRecognizer {
    private val main = Handler(Looper.getMainLooper())
    private val worker: ExecutorService = Executors.newSingleThreadExecutor { Thread(it, "HiroiHandwriting").apply { isDaemon = true } }

    @Volatile
    private var closed = false

    @Volatile
    final override var isReady = false
        private set

    /** Gets ready, blocking; throws why it can't */
    protected abstract fun load()

    /** What [strokes] may be, blocking */
    protected abstract fun read(strokes: List<List<InkPoint>>, width: Float, height: Float): List<String>

    /** Runs [work] on the worker, [done] with its result on the main thread, or [failed] with why it threw */
    protected fun <T> background(work: () -> T, done: (T) -> Unit, failed: (String) -> Unit) {
        if (closed) return
        worker.execute {
            val result = runCatching(work)
            main.post {
                if (closed) return@post
                result.fold(done) { failed(it.message ?: it.javaClass.simpleName) }
            }
        }
    }

    override fun prepare(waiting: () -> Unit, ready: () -> Unit, failed: (String) -> Unit) {
        if (isReady) return ready()
        waiting()
        background({ load() }, { isReady = true; ready() }, failed)
    }

    override fun recognize(strokes: List<List<InkPoint>>, width: Float, height: Float, done: (List<String>) -> Unit, failed: (String) -> Unit) {
        if (!isReady) return failed("Not ready")
        background({ read(strokes, width, height) }, done, failed)
    }

    override fun close() {
        closed = true
        worker.shutdown()
    }
}

/**
 * The strokes compared with each kanji's as KanjiVG has them, in the core (handwriting.rs): no
 * download, and it knows each kanji's stroke order. [strict]: kanji written in their stroke order,
 * each stroke the right way round, come first, and [check] says which strokes weren't.
 */
class StrokeRecognizer(val strict: Boolean) : BackgroundRecognizer() {
    override val waitMessage = R.string.handwriting_preparing_strokes

    /** Of the kanji found last, those the strokes were written wrongly for (in strict mode, to mark) */
    @Volatile
    var wrong: Set<String> = emptySet()
        private set

    override fun load() = RustSetup.handwritingPrepare()

    override fun read(strokes: List<List<InkPoint>>, width: Float, height: Float): List<String> {
        val found = RustSetup.handwritingKanji(KanjiRecognizer.coordinates(strokes), width, height, strict, CANDIDATES)
        wrong = found.wrong
        return found.kanji
    }

    /** How [strokes] differ from [kanji] written as it's meant to be; null to [done] if its strokes aren't known */
    fun check(strokes: List<List<InkPoint>>, width: Float, height: Float, kanji: String, done: (RustSetup.StrokeCheck?) -> Unit) =
        background({ RustSetup.handwritingCheck(KanjiRecognizer.coordinates(strokes), width, height, kanji) }, done) {}

    private companion object {
        const val CANDIDATES = 20
    }
}

/**
 * What's written drawn as a picture and read by the OCR's recognizer (PaddleOCR's, as the screen is
 * read), its likeliest characters: no download, as the models are in the APK; loading them the first
 * time takes a moment.
 */
class OcrRecognizer(private val context: Context) : BackgroundRecognizer() {
    override val waitMessage = R.string.handwriting_preparing_ocr

    override fun load() = PaddleScreenOcr.loadModels(context)

    override fun read(strokes: List<List<InkPoint>>, width: Float, height: Float) =
        PaddleScreenOcr.readCharacter(context, KanjiRecognizer.coordinates(strokes), width, height)
}
