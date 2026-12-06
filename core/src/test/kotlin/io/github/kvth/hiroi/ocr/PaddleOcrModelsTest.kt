package io.github.kvth.hiroi.ocr

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtLoggingLevel
import ai.onnxruntime.OrtSession
import org.json.JSONObject
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File
import java.nio.FloatBuffer
import java.text.Normalizer
import java.util.zip.ZipFile
import javax.imageio.ImageIO

/**
 * PaddleOcr with the real models (the build downloads them: the root build.gradle.kts) on the pages
 * in test resources' ocr/ and the saved screens' screenshots in captures/: how many of the
 * Japanese characters ocr/truth.json says each has it reads. The pages are ocr/p1.html to
 * p7.html as Android's WebView shows them: small text and rare kanji, vertical
 * text with furigana, lone kanji, subtitles on busy backgrounds, speech bubbles, vertical text
 * with ー, small kana and ……, a big lone kanji as a reel's title.
 */
class PaddleOcrModelsTest {
    private val models = System.getProperty("hiroi.ocrModels")?.let(::File)?.takeIf { File(it, "rec.onnx").isFile }

    @Test
    fun readsThePagesAndSavedScreens() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        val ocr = ocr(models!!)
        val truth = JSONObject(javaClass.getResource("/ocr/truth.json")!!.readText())
        var found = 0
        var total = 0
        val report = StringBuilder()
        for (name in truth.keys().asSequence().sorted()) {
            val picture = picture(name) ?: continue
            val started = System.nanoTime()
            val lines = ocr.read(picture)
            val ms = (System.nanoTime() - started) / 1_000_000
            val expected = truth.getJSONArray(name).let { list -> (0 until list.length()).flatMap { japanese(list.getString(it)) } }
            val read = lines.flatMap { japanese(it.text) }.groupingBy { it }.eachCount().toMutableMap()
            val hits = expected.count { c -> (read[c] ?: 0).let { if (it > 0) { read[c] = it - 1; true } else false } }
            found += hits
            total += expected.size
            report.appendLine("$name: $hits/${expected.size} in $ms ms: ${lines.joinToString(" | ") { it.text }}")
            assertTrue("$name: $hits of ${expected.size}\n$report", hits >= expected.size * 0.85)
        }
        println(report)
        println("PaddleOcr read $found of $total")
        assertTrue("$found of $total\n$report", found >= total * 0.96)
    }

    @Test
    fun readsALoneKanji() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        val ocr = ocr(models!!)
        // 犇 on its own, big as a reel's title, which ML Kit doesn't find at all; and on cards
        val title = ocr.read(picture("p7")!!)
        assertTrue(title.joinToString { it.text }, title.any { it.text == "犇" && it.bounds.height > 200 })
        val cards = ocr.read(picture("p3")!!).map { it.text }
        for (kanji in listOf("犇", "轟", "猫", "龍", "雪", "薔薇")) assertTrue("$kanji: $cards", kanji in cards)
    }

    @Test
    fun verticalTextKeepsItsSmallKanaAndPunctuation() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        // The page's own lines, not the browser's buttons around it
        val lines = ocr(models!!).read(picture("p6")!!).filter { japanese(it.text).isNotEmpty() }
        val texts = lines.map { it.text }
        assertTrue(texts.toString(), lines.all { it.vertical })
        // The detector may cut a column at a wide gap (after 、), so in pieces
        for (expected in listOf("シャワーを浴びた。", "やっぱり、", "ゆっくりしていってね", "ちょっと待ってよ！")) {
            assertTrue("$expected: $texts", texts.any { expected in it })
        }
        // Each character has its glyph's box, one under the other
        val line = lines.first { "やっぱり" in it.text }
        val boxes = line.characters.filterNotNull()
        assertTrue(boxes.zipWithNext().all { (a, b) -> b.top >= a.top })
    }

    private fun ocr(dir: File): PaddleOcr {
        val env = OrtEnvironment.getEnvironment()
        fun model(file: String): OcrModel {
            // Not its warnings about the models' unused values
            val options = OrtSession.SessionOptions().apply { setSessionLogLevel(OrtLoggingLevel.ORT_LOGGING_LEVEL_ERROR) }
            val session = env.createSession(File(dir, file).path, options)
            return OcrModel { input, shape ->
                OnnxTensor.createTensor(env, FloatBuffer.wrap(input), shape).use { tensor ->
                    session.run(mapOf(session.inputNames.first() to tensor)).use { result ->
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
        return PaddleOcr(model("det.onnx"), model("rec.onnx"), File(dir, "characters.txt").readText())
    }

    /** A page in ocr/, or a saved screen's screenshot in captures/ */
    private fun picture(name: String): Picture? {
        val image = javaClass.getResource("/ocr/$name.png")?.let { ImageIO.read(it) }
            ?: javaClass.getResource("/captures/$name.hiroi.zip")?.let { url ->
                ZipFile(File(url.toURI())).use { zip -> zip.getInputStream(zip.getEntry("screenshot.webp")).use { ImageIO.read(it) } }
            }
            ?: return null
        return Picture(image.width, image.height, image.getRGB(0, 0, image.width, image.height, null, 0, image.width))
    }

    private fun japanese(text: String) = Normalizer.normalize(text, Normalizer.Form.NFKC).filter { c ->
        c in '぀'..'ヿ' || c in '一'..'鿿' || c in '㐀'..'䶿' || c in "ー々〆"
    }.toList()
}
