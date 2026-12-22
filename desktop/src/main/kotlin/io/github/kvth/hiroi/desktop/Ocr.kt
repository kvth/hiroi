package io.github.kvth.hiroi.desktop

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtLoggingLevel
import ai.onnxruntime.OrtSession
import io.github.kvth.hiroi.Box
import io.github.kvth.hiroi.OcrBlocks
import io.github.kvth.hiroi.ScreenBlock
import io.github.kvth.hiroi.ocr.OcrModel
import io.github.kvth.hiroi.ocr.PaddleOcr
import io.github.kvth.hiroi.ocr.Picture
import io.github.kvth.hiroi.ocr.Tensor
import java.nio.FloatBuffer

/**
 * PaddleOCR's models ([PaddleOcr]) with ONNX Runtime, from the jar's resources (ocr/, which the
 * build downloads), as the app runs them. Loaded the first time, in the background as Hiroi
 * starts ([preload]), and kept.
 */
object Ocr {
    @Volatile
    private var ocr: PaddleOcr? = null

    /** Loads the models now, off the main thread, so the first screen is read sooner */
    fun preload() = Thread({ runCatching { load() } }, "hiroi-ocr-load").apply { isDaemon = true }.start()

    /** The text of [picture], in blocks ([OcrBlocks.ofPicture]). Blocks until it's read. */
    fun read(picture: Picture): List<ScreenBlock> {
        val started = System.currentTimeMillis()
        val lines = load().read(picture)
        log("${picture.width}x${picture.height} read in ${System.currentTimeMillis() - started} ms")
        return OcrBlocks.ofPicture(lines)
    }

    /** The text in [area] of [picture], read from it alone ([PaddleOcr.readArea]), in blocks, each with [area] */
    fun readArea(picture: Picture, area: Box): List<ScreenBlock> =
        OcrBlocks.ofPicture(load().readArea(picture, area)).map { it.copy(area = area) }

    @Synchronized
    private fun load(): PaddleOcr = ocr ?: run {
        val started = System.currentTimeMillis()
        val env = OrtEnvironment.getEnvironment()
        val options = OrtSession.SessionOptions().apply {
            setIntraOpNumThreads(Runtime.getRuntime().availableProcessors().coerceIn(1, 8))
            setSessionLogLevel(OrtLoggingLevel.ORT_LOGGING_LEVEL_ERROR)
        }
        fun model(name: String): OcrModel {
            val session = env.createSession(resource("ocr/$name"), options)
            val input = session.inputNames.first()
            return OcrModel { values, shape ->
                OnnxTensor.createTensor(env, FloatBuffer.wrap(values), shape).use { tensor ->
                    session.run(mapOf(input to tensor)).use { result ->
                        val out = result[0] as OnnxTensor
                        val buffer = out.floatBuffer
                        Tensor(FloatArray(buffer.remaining()).also { buffer.get(it) }, out.info.shape)
                    }
                }
            }
        }
        PaddleOcr(model("det.onnx"), model("rec.onnx"), resource("ocr/characters.txt").decodeToString()).also {
            ocr = it
            log("Models loaded in ${System.currentTimeMillis() - started} ms")
        }
    }

    private fun resource(path: String): ByteArray =
        Ocr::class.java.classLoader.getResourceAsStream(path)?.use { it.readBytes() } ?: error("$path isn't in the build (:ocrModels)")
}

fun log(message: String, error: Throwable? = null) {
    System.err.println("hiroi: $message")
    error?.printStackTrace()
}
