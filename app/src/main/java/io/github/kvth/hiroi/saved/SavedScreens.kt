package io.github.kvth.hiroi.saved

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.os.Build
import io.github.kvth.hiroi.Box
import io.github.kvth.hiroi.CaptureStore
import io.github.kvth.hiroi.HIROI_VERSION
import io.github.kvth.hiroi.ScreenSource
import io.github.kvth.hiroi.TextBlock
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.time.OffsetDateTime
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.util.zip.ZipEntry
import java.util.zip.ZipFile
import java.util.zip.ZipOutputStream
import kotlin.math.roundToInt

/**
 * A screen as Hiroi captured it, everything the overlay works from ([CaptureStore]): the boxes
 * (the app's, and those OCR found in [screenshot]), what the app showed about where its text is
 * from, where Android's accessibility button was, the app, the page's address the browser told
 * the assistant, and how it was captured ([CaptureStore.via]). [width] and [height] are the
 * screen's, which the boxes are on. [ocrDone]: OCR had read the whole screenshot.
 */
class Snapshot(
    val blocks: List<TextBlock>,
    val screenshot: Bitmap?,
    val width: Int,
    val height: Int,
    val source: ScreenSource,
    val ignored: List<Rect>,
    val sourcePackage: String?,
    val appLabel: String?,
    val assistUrl: String?,
    val via: String,
    val ocrDone: Boolean,
) {
    /**
     * The same screen on one of [screenWidth] × [screenHeight] (the phone turned, or another
     * phone's): the screenshot scaled to fit in the middle, black around it, and the boxes with it.
     */
    fun fitted(screenWidth: Int, screenHeight: Int): Snapshot {
        if (width <= 0 || height <= 0 || (width == screenWidth && height == screenHeight)) return this
        val scale = minOf(screenWidth.toFloat() / width, screenHeight.toFloat() / height)
        val dx = (screenWidth - width * scale) / 2
        val dy = (screenHeight - height * scale) / 2
        fun x(v: Float) = v * scale + dx
        fun y(v: Float) = v * scale + dy
        fun rect(r: Rect) = Rect(x(r.left.toFloat()).roundToInt(), y(r.top.toFloat()).roundToInt(), x(r.right.toFloat()).roundToInt(), y(r.bottom.toFloat()).roundToInt())
        fun box(b: Box) = Box(x(b.left.toFloat()).roundToInt(), y(b.top.toFloat()).roundToInt(), x(b.right.toFloat()).roundToInt(), y(b.bottom.toFloat()).roundToInt())
        val picture = screenshot?.let { original ->
            Bitmap.createBitmap(screenWidth, screenHeight, Bitmap.Config.ARGB_8888).also { fitted ->
                val canvas = Canvas(fitted)
                canvas.drawColor(Color.BLACK)
                canvas.drawBitmap(original, Matrix().apply { setScale(scale, scale); postTranslate(dx, dy) }, Paint(Paint.FILTER_BITMAP_FLAG))
            }
        }
        return Snapshot(
            blocks.map { block ->
                block.copy(
                    bounds = rect(block.bounds),
                    characters = block.characters?.map { it?.let { r -> RectF(x(r.left), y(r.top), x(r.right), y(r.bottom)) } },
                )
            },
            picture, screenWidth, screenHeight,
            source.copy(pictures = source.pictures.map(::box)),
            ignored.map(::rect), sourcePackage, appLabel, assistUrl, via, ocrDone,
        )
    }
}

/** A saved screen in the list: its file and what its capture.json says */
class SavedScreen(
    val file: File,
    val savedAt: OffsetDateTime,
    val appLabel: String?,
    val title: String?,
    val boxes: Int,
    val ocrBoxes: Int,
    val hiroiVersion: String,
)

/**
 * Screens saved from the overlay, to replay later: one zip each, in the app's files.
 *
 * - capture.json: the format, Hiroi's version, when, the app, the screen and the phone, the boxes' count
 * - blocks.json: the boxes, the app's and OCR's, with their characters' positions
 * - source.json: what the app showed about where its text is from, and the areas left out
 * - screenshot.webp (lossless) and thumbnail.jpg, if there was a screenshot
 */
class SavedScreens(private val context: Context) {
    private val dir = File(context.filesDir, "saved-screens")

    fun list(): List<SavedScreen> =
        files().mapNotNull { file -> runCatching { info(file) }.getOrNull() }.sortedByDescending { it.savedAt }

    fun count() = files().size

    private fun files() = dir.listFiles { file -> file.name.endsWith(EXTENSION) }.orEmpty().toList()

    /** Saves [snapshot]; what the list shows of it */
    fun save(snapshot: Snapshot): SavedScreen {
        dir.mkdirs()
        val now = OffsetDateTime.now().truncatedTo(ChronoUnit.SECONDS)
        val name = now.format(FILE_TIME) + (snapshot.appLabel ?: snapshot.sourcePackage)?.let { "_" + fileName(it) }.orEmpty()
        val file = unused(name)
        val partial = File(dir, file.name + ".partial")
        ZipOutputStream(partial.outputStream().buffered()).use { zip ->
            fun entry(name: String, write: (OutputStream) -> Unit) {
                zip.putNextEntry(ZipEntry(name))
                write(zip)
                zip.closeEntry()
            }
            fun json(name: String, json: Any) = entry(name) { it.write(json.toString().toByteArray()) }
            json(CAPTURE, captureJson(snapshot, now))
            json(BLOCKS, JSONArray(snapshot.blocks.map(::blockJson)))
            json(SOURCE, sourceJson(snapshot.source, snapshot.ignored))
            snapshot.screenshot?.let { picture ->
                entry(SCREENSHOT) { picture.compress(Bitmap.CompressFormat.WEBP_LOSSLESS, SCREENSHOT_EFFORT, it) }
                val width = minOf(THUMBNAIL_WIDTH, picture.width)
                val thumbnail = Bitmap.createScaledBitmap(picture, width, picture.height * width / picture.width, true)
                entry(THUMBNAIL) { thumbnail.compress(Bitmap.CompressFormat.JPEG, 80, it) }
            }
        }
        if (!partial.renameTo(file)) {
            partial.delete()
            error("Couldn't save ${file.name}")
        }
        return info(file)
    }

    fun load(file: File): Snapshot = ZipFile(file).use { zip ->
        val capture = JSONObject(zip.text(CAPTURE))
        checkFormat(capture)
        val source = JSONObject(zip.text(SOURCE))
        val app = capture.optJSONObject("app")
        val screen = capture.getJSONObject("screen")
        Snapshot(
            blocks = JSONArray(zip.text(BLOCKS)).let { a -> List(a.length()) { block(a.getJSONObject(it)) } },
            screenshot = zip.getEntry(SCREENSHOT)?.let { entry -> zip.getInputStream(entry).use(BitmapFactory::decodeStream) },
            width = screen.getInt("width"),
            height = screen.getInt("height"),
            source = ScreenSource(
                title = source.string("title"),
                url = source.string("url"),
                pictures = source.optJSONArray("pictures").rects().map { Box(it.left, it.top, it.right, it.bottom) },
                playbackTime = source.string("playbackTime"),
            ),
            ignored = source.optJSONArray("ignored").rects(),
            sourcePackage = app?.string("package"),
            appLabel = app?.string("label"),
            assistUrl = capture.string("assistUrl"),
            via = capture.optString("via", CaptureStore.VIA_ACCESSIBILITY),
            ocrDone = capture.optBoolean("ocrDone", true),
        )
    }

    fun thumbnail(file: File): Bitmap? = runCatching {
        ZipFile(file).use { zip -> zip.getEntry(THUMBNAIL)?.let { zip.getInputStream(it).use(BitmapFactory::decodeStream) } }
    }.getOrNull()

    fun delete(files: List<File>) = files.forEach { it.delete() }

    /** [files] into [out]: one as it is, several in a zip of their own */
    fun export(files: List<File>, out: OutputStream) {
        if (files.size == 1) {
            files.single().inputStream().use { it.copyTo(out) }
            return
        }
        ZipOutputStream(out.buffered()).use { zip ->
            for (file in files) {
                zip.putNextEntry(ZipEntry(file.name))
                file.inputStream().use { it.copyTo(zip) }
                zip.closeEntry()
            }
        }
    }

    /** The name an export of [files] is offered under */
    fun exportName(files: List<SavedScreen>): String =
        files.singleOrNull()?.file?.name ?: "hiroi-screens-${files.size}.zip"

    /**
     * Saved screens from [input]: one saved screen, or a zip of them as [export] makes; each is
     * checked before it's added. What was added.
     */
    fun import(input: InputStream): List<SavedScreen> {
        dir.mkdirs()
        val temp = File.createTempFile("import", ".zip", context.cacheDir)
        try {
            temp.outputStream().use { input.copyTo(it) }
            val single = runCatching { ZipFile(temp).use { it.getEntry(CAPTURE) != null } }.getOrElse { error("Not a saved screen, nor a zip of them") }
            if (single) return listOf(add(temp, null))
            val added = mutableListOf<SavedScreen>()
            ZipFile(temp).use { zip ->
                for (entry in zip.entries().toList().filter { !it.isDirectory && it.name.endsWith(EXTENSION) }) {
                    val inner = File.createTempFile("import", ".zip", context.cacheDir)
                    try {
                        zip.getInputStream(entry).use { from -> inner.outputStream().use { from.copyTo(it) } }
                        added += add(inner, entry.name.substringAfterLast('/'))
                    } finally {
                        inner.delete()
                    }
                }
            }
            if (added.isEmpty()) error("No saved screens in it")
            return added
        } finally {
            temp.delete()
        }
    }

    /** [zip] (a saved screen, checked) copied in, under its [name] if it has one, else when it was saved */
    private fun add(zip: File, name: String?): SavedScreen {
        val info = info(zip)
        val base = name?.removeSuffix(EXTENSION)?.let(::fileName)?.takeIf { it.isNotEmpty() } ?: info.savedAt.format(FILE_TIME)
        val file = unused(base)
        zip.copyTo(file)
        return info(file)
    }

    private fun info(file: File): SavedScreen = ZipFile(file).use { zip ->
        val capture = JSONObject(zip.text(CAPTURE))
        checkFormat(capture)
        zip.getEntry(BLOCKS) ?: error("No boxes in ${file.name}")
        SavedScreen(
            file,
            OffsetDateTime.parse(capture.getString("savedAt")),
            capture.optJSONObject("app")?.let { it.string("label") ?: it.string("package") },
            capture.string("title"),
            capture.optInt("boxes"),
            capture.optInt("ocrBoxes"),
            capture.optString("hiroiVersion"),
        )
    }

    private fun checkFormat(capture: JSONObject) {
        val format = capture.optInt("format", -1)
        if (format !in 1..FORMAT) error(if (format > FORMAT) "Saved by a newer Hiroi (format $format)" else "Not a saved screen")
    }

    private fun captureJson(snapshot: Snapshot, savedAt: OffsetDateTime) = JSONObject()
        .put("format", FORMAT)
        .put("hiroiVersion", HIROI_VERSION)
        .put("savedAt", savedAt.toString())
        .put("via", snapshot.via)
        .put("app", JSONObject().putOpt("package", snapshot.sourcePackage).putOpt("label", snapshot.appLabel))
        .putOpt("title", snapshot.source.title)
        .putOpt("assistUrl", snapshot.assistUrl)
        .put("screen", JSONObject().put("width", snapshot.width).put("height", snapshot.height).put("density", context.resources.displayMetrics.density.toDouble()))
        .put("device", JSONObject().put("manufacturer", Build.MANUFACTURER).put("model", Build.MODEL).put("android", Build.VERSION.RELEASE))
        .put("boxes", snapshot.blocks.size)
        .put("ocrBoxes", snapshot.blocks.count { it.ocr })
        .put("ocrDone", snapshot.ocrDone)
        .put("screenshot", snapshot.screenshot != null)

    private fun blockJson(block: TextBlock) = JSONObject()
        .put("text", block.text)
        .put("bounds", rectJson(block.bounds))
        .put("characters", block.characters?.let { characters -> JSONArray(characters.map { r -> r?.let { rectJson(it) } ?: JSONObject.NULL }) } ?: JSONObject.NULL)
        .put("textOffset", block.textOffset)
        .put("ocr", block.ocr)

    private fun block(o: JSONObject) = TextBlock(
        text = o.getString("text"),
        bounds = rect(o.getJSONArray("bounds")),
        characters = o.optJSONArray("characters")?.let { a ->
            List(a.length()) { i -> a.optJSONArray(i)?.let { r -> RectF(r.getDouble(0).toFloat(), r.getDouble(1).toFloat(), r.getDouble(2).toFloat(), r.getDouble(3).toFloat()) } }
        },
        textOffset = o.optInt("textOffset"),
        ocr = o.optBoolean("ocr"),
    )

    private fun sourceJson(source: ScreenSource, ignored: List<Rect>) = JSONObject()
        .putOpt("title", source.title)
        .putOpt("url", source.url)
        .put("pictures", JSONArray(source.pictures.map { JSONArray(listOf(it.left, it.top, it.right, it.bottom)) }))
        .putOpt("playbackTime", source.playbackTime)
        .put("ignored", JSONArray(ignored.map(::rectJson)))

    private fun rectJson(r: Rect) = JSONArray(listOf(r.left, r.top, r.right, r.bottom))

    private fun rectJson(r: RectF) = JSONArray(listOf(r.left.toDouble(), r.top.toDouble(), r.right.toDouble(), r.bottom.toDouble()))

    private fun rect(a: JSONArray) = Rect(a.getInt(0), a.getInt(1), a.getInt(2), a.getInt(3))

    private fun JSONArray?.rects(): List<Rect> = if (this == null) emptyList() else List(length()) { rect(getJSONArray(it)) }

    private fun JSONObject.string(key: String): String? = if (isNull(key)) null else optString(key).takeIf { it.isNotEmpty() }

    private fun ZipFile.text(name: String): String =
        getInputStream(getEntry(name) ?: error("No $name in it")).use { String(it.readBytes()) }

    /** [name] as a file name: letters (any script), digits, - and _ */
    private fun fileName(name: String) = name.replace(Regex("[^\\p{L}\\p{N}_-]+"), "-").trim('-').take(40)

    /** A file named [base] that isn't taken yet, with a number after it if need be */
    private fun unused(base: String): File {
        var file = File(dir, base + EXTENSION)
        var n = 2
        while (file.exists()) file = File(dir, "$base-${n++}$EXTENSION")
        return file
    }

    companion object {
        /** The version of the files' format; a newer Hiroi still reads older ones */
        const val FORMAT = 1
        const val EXTENSION = ".hiroi.zip"
        private const val CAPTURE = "capture.json"
        private const val BLOCKS = "blocks.json"
        private const val SOURCE = "source.json"
        private const val SCREENSHOT = "screenshot.webp"
        private const val THUMBNAIL = "thumbnail.jpg"
        private const val THUMBNAIL_WIDTH = 270

        /** Lossless either way; lower is faster and a bit bigger */
        private const val SCREENSHOT_EFFORT = 30
        private val FILE_TIME = DateTimeFormatter.ofPattern("yyyy-MM-dd_HH-mm-ss")
    }
}
