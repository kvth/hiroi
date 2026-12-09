package io.github.kvth.hiroi.ocr

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtLoggingLevel
import ai.onnxruntime.OrtSession
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Rect
import android.graphics.RectF
import android.os.SystemClock
import android.util.Log
import io.github.kvth.hiroi.TextBlock
import java.nio.FloatBuffer

/**
 * PaddleOCR's models ([PaddleOcr]) run with ONNX Runtime from the APK's assets (ocr/, which the
 * build downloads: the root build.gradle.kts), so reading needs no network. Loaded the first time
 * a screen is read, which takes a moment, and kept after.
 */
object PaddleScreenOcr {
    @Volatile
    private var ocr: PaddleOcr? = null

    /** Blocks until it's read, so call it off the main thread. */
    fun recognize(context: Context, screenshot: Bitmap): List<TextBlock> {
        val ocr = load(context)
        val started = SystemClock.elapsedRealtime()
        // A screenshot from Android is a hardware bitmap, whose pixels can't be read
        val bitmap = if (screenshot.config == Bitmap.Config.HARDWARE) screenshot.copy(Bitmap.Config.ARGB_8888, false) else screenshot
        val pixels = IntArray(bitmap.width * bitmap.height)
        bitmap.getPixels(pixels, 0, bitmap.width, 0, 0, bitmap.width, bitmap.height)
        val copied = SystemClock.elapsedRealtime()
        val lines = ocr.read(Picture(bitmap.width, bitmap.height, pixels))
        Log.d(TAG, "Pixels in ${copied - started} ms, read in ${SystemClock.elapsedRealtime() - copied} ms")
        return lines.map { line ->
            TextBlock(
                line.text,
                Rect(line.bounds.left, line.bounds.top, line.bounds.right, line.bounds.bottom),
                line.characters.map { it?.let { box -> RectF(box.left, box.top, box.right, box.bottom) } },
                ocr = true,
                look = line.look,
            )
        }
    }

    private const val TAG = "HiroiOcr"

    @Synchronized
    private fun load(context: Context): PaddleOcr = ocr ?: run {
        val started = SystemClock.elapsedRealtime()
        val env = OrtEnvironment.getEnvironment()
        val options = OrtSession.SessionOptions().apply {
            setIntraOpNumThreads(Runtime.getRuntime().availableProcessors().coerceIn(1, 4))
            // Not its warnings about the models' unused values
            setSessionLogLevel(OrtLoggingLevel.ORT_LOGGING_LEVEL_ERROR)
        }
        fun model(name: String): OcrModel {
            val session = env.createSession(context.assets.open("ocr/$name").use { it.readBytes() }, options)
            val input = session.inputNames.first()
            return OcrModel { values, shape ->
                OnnxTensor.createTensor(env, FloatBuffer.wrap(values), shape).use { tensor ->
                    session.run(mapOf(input to tensor)).use { result ->
                        val out = result[0] as OnnxTensor
                        // A copy already (the recognizer's is megabytes a line): its array, not another copy
                        val buffer = out.floatBuffer
                        val values = if (buffer.hasArray() && buffer.arrayOffset() == 0 && buffer.array().size == buffer.remaining()) buffer.array()
                        else FloatArray(buffer.remaining()).also { buffer.get(it) }
                        Tensor(values, out.info.shape)
                    }
                }
            }
        }
        val characters = context.assets.open("ocr/characters.txt").use { it.readBytes().decodeToString() }
        PaddleOcr(model("det.onnx"), model("rec.onnx"), characters).also {
            ocr = it
            Log.d(TAG, "Models loaded in ${SystemClock.elapsedRealtime() - started} ms")
        }
    }
}
