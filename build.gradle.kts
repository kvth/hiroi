import java.net.URI
import java.nio.charset.Charset
import java.security.MessageDigest

plugins {
    id("com.android.application") version "8.7.3" apply false
    id("org.jetbrains.kotlin.android") version "2.1.0" apply false
    id("org.jetbrains.kotlin.jvm") version "2.1.0" apply false
}

/**
 * PaddleOCR's PP-OCRv5 mobile models (Apache-2.0), for the OCR the APK bundles and core's tests:
 * downloaded from Hugging Face at the revisions below, checked against their SHA-256 and kept in
 * Gradle's cache, so only the first build needs the network for them. Writes ocr/det.onnx (finds
 * the lines), ocr/rec.onnx (reads them) and ocr/characters.txt, the characters rec.onnx reads in
 * its order, one a line, from its inference.yml: "+" before those Japanese has, "-" before the
 * kanji only Chinese has (not in JIS X 0213: 魉 for 魎), which Hiroi doesn't let it read.
 */
abstract class OcrModels : DefaultTask() {
    @get:Input
    abstract val detector: Property<String>

    @get:Input
    abstract val recognizer: Property<String>

    @get:Input
    abstract val characters: Property<String>

    /** SHA-256 of each URL's file */
    @get:Input
    abstract val sha256: MapProperty<String, String>

    @get:Internal
    abstract val cache: DirectoryProperty

    @get:OutputDirectory
    abstract val output: DirectoryProperty

    @TaskAction
    fun download() {
        val out = output.get().dir("ocr").asFile.apply { mkdirs() }
        fetch(detector.get()).copyTo(File(out, "det.onnx"), overwrite = true)
        fetch(recognizer.get()).copyTo(File(out, "rec.onnx"), overwrite = true)
        val japanese = Charset.forName("x-SJIS_0213").newEncoder()
        val lines = fetch(characters.get()).readLines().dropWhile { it.trim() != "character_dict:" }.drop(1).takeWhile { it.startsWith("  - ") }
        val list = lines.map { line ->
            val value = line.removePrefix("  - ")
            val character = if (value.length >= 2 && value.startsWith("'") && value.endsWith("'")) value.substring(1, value.length - 1).replace("''", "'") else value
            val chineseOnly = character.codePointCount(0, character.length) == 1 &&
                Character.UnicodeScript.of(character.codePointAt(0)) == Character.UnicodeScript.HAN && !japanese.canEncode(character)
            (if (chineseOnly) "-" else "+") + character
        }
        check(list.size > 18_000) { "${characters.get()}: only ${list.size} characters" }
        File(out, "characters.txt").writeText(list.joinToString("\n"))
    }

    private fun fetch(url: String): File {
        val expected = sha256.get().getValue(url)
        val file = cache.get().file(expected).asFile
        if (file.isFile && hash(file) == expected) return file
        file.parentFile.mkdirs()
        val part = File(file.path + ".part")
        URI(url).toURL().openStream().use { input -> part.outputStream().use { input.copyTo(it) } }
        check(hash(part) == expected) { "$url: SHA-256 isn't $expected" }
        check(part.renameTo(file)) { "can't rename $part" }
        return file
    }

    private fun hash(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { input ->
            val buffer = ByteArray(1 shl 16)
            while (true) {
                val n = input.read(buffer)
                if (n < 0) break
                digest.update(buffer, 0, n)
            }
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }
}

tasks.register<OcrModels>("ocrModels") {
    val det = "https://huggingface.co/PaddlePaddle/PP-OCRv5_mobile_det_onnx/resolve/e6f4fa85f00e168c862bc462aebca69eef9b3d3d"
    val rec = "https://huggingface.co/PaddlePaddle/PP-OCRv5_mobile_rec_onnx/resolve/ed152b8b495f84de93cda5709d768548a9127622"
    detector.set("$det/inference.onnx")
    recognizer.set("$rec/inference.onnx")
    characters.set("$rec/inference.yml")
    sha256.set(
        mapOf(
            "$det/inference.onnx" to "a431985659dc921974177a95adcfbb90fd9e51989a5e04d70d0b75f597b6e61d",
            "$rec/inference.onnx" to "da72dc72ca4dc220df0dfde68c1dedc31c58d3e76a25871122e5056227d50092",
            "$rec/inference.yml" to "5dfeb2777f6d0db8177d8128a8acfcf6e6276dc4ac73ea3bf0dc06d6a5e85d8e",
        ),
    )
    cache.set(File(gradle.gradleUserHomeDir, "caches/hiroi-ocr-models"))
    output.set(layout.buildDirectory.dir("ocr-models"))
}
