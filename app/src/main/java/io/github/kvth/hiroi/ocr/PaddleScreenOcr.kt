package io.github.kvth.hiroi.ocr

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Rect
import android.os.SystemClock
import android.util.Log
import android.view.WindowManager
import io.github.kvth.hiroi.HiroiNative
import io.github.kvth.hiroi.TextBlock
import kotlin.concurrent.thread

/**
 * PaddleOCR's models run by Hiroi's Rust core ([RustOcr]) from the APK's assets (ocr/, which the
 * build downloads: the root build.gradle.kts), so reading needs no network. Loaded the first time
 * a screen is read, which takes a moment, and kept after.
 */
object PaddleScreenOcr {
    @Volatile
    private var ocr: RustOcr? = null

    /** Blocks until it's read, so call it off the main thread. */
    /** [onFound]: where the lines are on the screen, as soon as they're found, before they're read */
    fun recognize(context: Context, screenshot: Bitmap, onFound: (List<Rect>) -> Unit = {}): List<TextBlock> {
        val ocr = load(context)
        val started = SystemClock.elapsedRealtime()
        val (pixels, width, height) = pixels(screenshot)
        val copied = SystemClock.elapsedRealtime()
        val lines = ocr.read(pixels, width, height, onFound)
        Log.d(TAG, "Pixels in ${copied - started} ms, read in ${SystemClock.elapsedRealtime() - copied} ms")
        return lines
    }

    /**
     * The lines in [area] of [picture], read from it alone ([RustOcr.readArea]), where they are
     * on the screen: [picture] drawn there [scale] times as big, its top left at ([dx], [dy]).
     * Blocks until it's read, so call it off the main thread.
     */
    fun recognizeArea(context: Context, picture: Bitmap, area: Rect, scale: Float = 1f, dx: Float = 0f, dy: Float = 0f): List<TextBlock> {
        val ocr = load(context)
        val started = SystemClock.elapsedRealtime()
        val (pixels, width, height) = pixels(picture)
        val lines = ocr.readArea(pixels, width, height, area, scale, dx, dy)
        Log.d(TAG, "Area ${area.width()}x${area.height()} read in ${SystemClock.elapsedRealtime() - started} ms")
        return lines
    }

    /** Loads the models, if they aren't yet. Blocks for a moment the first time, so call it off the main thread. */
    fun loadModels(context: Context) {
        load(context)
    }

    /**
     * What [strokes] (each one's x, y, x, y…) written by hand in a box [width] × [height] may be,
     * read as a picture of one character ([RustOcr.readCharacter]): the likeliest first. Blocks, so
     * call it off the main thread.
     */
    fun readCharacter(context: Context, strokes: List<FloatArray>, width: Float, height: Float): List<String> {
        val ocr = load(context)
        val started = SystemClock.elapsedRealtime()
        return ocr.readCharacter(strokes, width, height).also {
            Log.d(TAG, "Handwriting (${strokes.size} strokes) read in ${SystemClock.elapsedRealtime() - started} ms")
        }
    }

    /** [bitmap]'s pixels; a screenshot from Android is a hardware bitmap, whose pixels can't be read */
    private fun pixels(bitmap: Bitmap): Triple<IntArray, Int, Int> {
        val readable = if (bitmap.config == Bitmap.Config.HARDWARE) bitmap.copy(Bitmap.Config.ARGB_8888, false) else bitmap
        val pixels = IntArray(readable.width * readable.height)
        readable.getPixels(pixels, 0, readable.width, 0, 0, readable.width, readable.height)
        return Triple(pixels, readable.width, readable.height)
    }

    private const val TAG = "HiroiOcr"

    @Synchronized
    private fun load(context: Context): RustOcr = ocr ?: run {
        val started = SystemClock.elapsedRealtime()
        fun asset(name: String) = context.assets.open("ocr/$name").use { it.readBytes() }
        RustOcr(asset("det.onnx"), asset("rec.onnx"), asset("characters.txt").decodeToString()).also {
            ocr = it
            Log.d(TAG, "Models loaded (${HiroiNative.ocrEngine()}) in ${SystemClock.elapsedRealtime() - started} ms")
        }
    }

    /**
     * Loads the models and gets them ready for screenshots [width] by [height], so the first
     * screen read doesn't wait for them. Blocks for a while, so call it off the main thread.
     */
    fun prepare(context: Context, width: Int, height: Int) {
        val ocr = load(context)
        val started = SystemClock.elapsedRealtime()
        ocr.warmUp(width, height)
        Log.d(TAG, "Ready for ${width}x$height in ${SystemClock.elapsedRealtime() - started} ms")
    }

    /** The screen size [prepareInBackground] got the models ready for last */
    @Volatile
    private var preparedFor: Pair<Int, Int>? = null

    /**
     * [prepare] for the screen as it is now, on a thread of its own, unless that's done already:
     * called as Hiroi is about to read the screen (capturing it, the camera page opening), so the
     * models load and the detector gets ready for the screenshot's size meanwhile
     */
    fun prepareInBackground(context: Context) {
        val size = runCatching { context.getSystemService(WindowManager::class.java).maximumWindowMetrics.bounds.let { it.width() to it.height() } }
            .getOrElse { context.resources.displayMetrics.let { it.widthPixels to it.heightPixels } }
        if (preparedFor == size) return
        preparedFor = size
        val app = context.applicationContext
        thread(name = "HiroiOcrPrepare", isDaemon = true) {
            runCatching { prepare(app, size.first, size.second) }.onFailure {
                preparedFor = null
                Log.e(TAG, "Getting OCR ready failed", it)
            }
        }
    }
}
