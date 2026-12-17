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
import io.github.kvth.hiroi.RawScreen
import io.github.kvth.hiroi.ScreenJson
import io.github.kvth.hiroi.ScreenSource
import io.github.kvth.hiroi.ScreenTextReader
import io.github.kvth.hiroi.TextBlock
import io.github.kvth.hiroi.box
import io.github.kvth.hiroi.rect
import io.github.kvth.hiroi.screenBlock
import io.github.kvth.hiroi.textBlock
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
 * screen's, which the boxes are on. [ocrDone]: OCR had read the whole screenshot; [ocr]: the OCR
 * that read it, [OCR_PADDLE] or "mlkit" (Hiroi's OCR before PaddleOCR, which it no longer has). [tree]: the windows and
 * views the app's boxes were read from; null from the assistant (or saved before).
 */
data class Snapshot(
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
    val tree: RawScreen? = null,
    val ocr: String = SavedScreens.OCR_PADDLE,
    /** Saved with lossy compression: a photo, which takes megabytes saved losslessly */
    val lossy: Boolean = false,
    /** Boxes marked by hand as not text ([BoxFixes.removed]), left out again when it's replayed */
    val removed: List<TextBlock> = emptyList(),
) {
    /**
     * The app's boxes, where the text is from and the areas left out as Hiroi reads [tree] now,
     * which may have changed since; as saved without a tree. Without OCR's boxes: OCR reads the
     * screenshot again.
     */
    fun reread(): Snapshot {
        val text = ScreenTextReader.read(tree ?: return this)
        return copy(blocks = ScreenTextReader.boxes(text.blocks).map { it.textBlock() }, source = text.source, ignored = text.ignored.map { it.rect() })
    }

    /**
     * The same screen on one of [screenWidth] × [screenHeight] (the phone turned, or another
     * phone's): the screenshot scaled to fit in the middle, black around it, and the boxes with it.
     * The tree stays as it was captured.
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
        // A box corrected by hand along with the one it was read as, one read by hand with its area
        fun fitted(block: TextBlock): TextBlock = block.copy(
            bounds = rect(block.bounds),
            characters = block.characters?.map { it?.let { r -> RectF(x(r.left), y(r.top), x(r.right), y(r.bottom)) } },
            original = block.original?.let(::fitted),
            area = block.area?.let(::rect),
        )
        return copy(
            blocks = blocks.map(::fitted),
            removed = removed.map(::fitted),
            screenshot = picture, width = screenWidth, height = screenHeight,
            source = source.copy(pictures = source.pictures.map(::box)),
            ignored = ignored.map(::rect),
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
    /** It has the windows and views it was read from, so it can be read again as Hiroi reads screens now */
    val hasTree: Boolean,
)

/**
 * A saved screen the overlay shows: [savedBlocks] are its boxes as saved, the app's and OCR's
 * (fitted to the screen as the boxes shown are), [savedRemoved] those marked as not text,
 * [savedOcrDone] whether OCR had read it all; [reread]: its tree was read again
 * ([Snapshot.reread]) rather than shown as saved.
 */
class Replay(val saved: SavedScreen, val savedBlocks: List<TextBlock>, val savedRemoved: List<TextBlock>, val savedOcrDone: Boolean, val reread: Boolean) {
    /** How many boxes the app had when it was saved */
    val savedBoxes get() = savedBlocks.count { !it.ocr }
}

/**
 * Screens saved from the overlay, to replay later: one zip each, in the app's files.
 *
 * - capture.json: the format, Hiroi's version, when, the app, the screen and the phone, the boxes' count
 * - blocks.json: the boxes, the app's and OCR's, with their characters' positions
 * - source.json: what the app showed about where its text is from, and the areas left out
 * - tree.json: the windows and views the app's boxes were read from ([RawScreen]), if they were
 * - screenshot.webp (lossless) and thumbnail.jpg, if there was a screenshot
 *
 * [recent]: the last screens the overlay opened on, kept on their own ([KEEP_RECENT]) until newer
 * ones take their place or one is kept ([keep]).
 */
class SavedScreens(private val context: Context, private val recent: Boolean = false) {
    private val dir = File(context.filesDir, if (recent) "saved-screens/recent" else "saved-screens")

    fun list(): List<SavedScreen> =
        files().mapNotNull { file -> runCatching { info(file) }.getOrNull() }.sortedByDescending { it.savedAt }

    fun count() = files().size

    private fun files() = dir.listFiles { file -> file.name.endsWith(EXTENSION) }.orEmpty().toList()

    /** Saves [snapshot]; what the list shows of it */
    fun save(snapshot: Snapshot): SavedScreen {
        dir.mkdirs()
        val now = OffsetDateTime.now().truncatedTo(ChronoUnit.SECONDS)
        val file = unused(name(snapshot, now))
        val partial = File(dir, file.name + ".partial")
        write(snapshot, now, partial)
        if (!partial.renameTo(file)) {
            partial.delete()
            error("Couldn't save ${file.name}")
        }
        if (recent) files().sortedByDescending { it.name }.drop(RECENT).forEach { it.delete() }
        return info(file)
    }

    /**
     * [snapshot] written as [save] writes it, into the file [file] gives for the name it would be
     * saved under, but not kept among the saved screens: to send it to an app.
     */
    fun write(snapshot: Snapshot, file: (name: String) -> File): File {
        val now = OffsetDateTime.now().truncatedTo(ChronoUnit.SECONDS)
        return file(name(snapshot, now) + EXTENSION).also { write(snapshot, now, it) }
    }

    private fun name(snapshot: Snapshot, savedAt: OffsetDateTime) =
        savedAt.format(FILE_TIME) + (snapshot.appLabel ?: snapshot.sourcePackage)?.let { "_" + fileName(it) }.orEmpty()

    private fun write(snapshot: Snapshot, now: OffsetDateTime, file: File) {
        ZipOutputStream(file.outputStream().buffered()).use { zip ->
            fun entry(name: String, write: (OutputStream) -> Unit) {
                zip.putNextEntry(ZipEntry(name))
                write(zip)
                zip.closeEntry()
            }
            fun json(name: String, json: Any) = entry(name) { it.write(json.toString().toByteArray()) }
            json(CAPTURE, captureJson(snapshot, now))
            json(BLOCKS, ScreenJson.blocks(snapshot.blocks.map { it.screenBlock() } + snapshot.removed.map { it.screenBlock().copy(removed = true) }))
            json(SOURCE, ScreenJson.source(snapshot.source, snapshot.ignored.map { it.box() }))
            snapshot.tree?.let { json(TREE, ScreenJson.tree(it)) }
            snapshot.screenshot?.let { picture ->
                entry(SCREENSHOT) {
                    if (snapshot.lossy) picture.compress(Bitmap.CompressFormat.WEBP_LOSSY, PICTURE_QUALITY, it)
                    else picture.compress(Bitmap.CompressFormat.WEBP_LOSSLESS, SCREENSHOT_EFFORT, it)
                }
                val width = minOf(THUMBNAIL_WIDTH, picture.width)
                val thumbnail = Bitmap.createScaledBitmap(picture, width, picture.height * width / picture.width, true)
                entry(THUMBNAIL) { thumbnail.compress(Bitmap.CompressFormat.JPEG, 80, it) }
            }
        }
    }

    /** One of the recent screens moved to the saved ones; what the list shows of it there */
    fun keep(screen: SavedScreen): SavedScreen {
        val saved = SavedScreens(context)
        saved.dir.mkdirs()
        val file = saved.unused(screen.file.name.removeSuffix(EXTENSION))
        if (!screen.file.renameTo(file)) error("Couldn't keep ${screen.file.name}")
        return saved.info(file)
    }

    /** Deletes all of them (the recent ones, when they're no longer kept) */
    fun clear() = files().forEach { it.delete() }

    fun load(file: File): Snapshot = ZipFile(file).use { zip ->
        val capture = JSONObject(zip.text(CAPTURE))
        checkFormat(capture)
        val (source, ignored) = ScreenJson.source(JSONObject(zip.text(SOURCE)))
        val app = capture.optJSONObject("app")
        val screen = capture.getJSONObject("screen")
        val (removed, blocks) = ScreenJson.blocks(JSONArray(zip.text(BLOCKS))).partition { it.removed }
        Snapshot(
            blocks = blocks.map { it.textBlock() },
            removed = removed.map { it.copy(removed = false).textBlock() },
            screenshot = zip.getEntry(SCREENSHOT)?.let { entry -> zip.getInputStream(entry).use(BitmapFactory::decodeStream) },
            width = screen.getInt("width"),
            height = screen.getInt("height"),
            source = source,
            ignored = ignored.map { it.rect() },
            sourcePackage = app?.string("package"),
            appLabel = app?.string("label"),
            assistUrl = capture.string("assistUrl"),
            via = capture.optString("via", CaptureStore.VIA_ACCESSIBILITY),
            ocrDone = capture.optBoolean("ocrDone", true),
            tree = zip.getEntry(TREE)?.let { ScreenJson.tree(JSONObject(zip.text(TREE))) },
            ocr = capture.string("ocr") ?: "mlkit",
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
            zip.getEntry(TREE) != null,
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
        .put("ocr", snapshot.ocr)
        .put("screenshot", snapshot.screenshot != null)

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

        /** [Snapshot.ocr] of a screen read with PaddleOCR */
        const val OCR_PADDLE = "paddle"

        /** The setting (in LookupActivity's preferences) to keep the last [RECENT] screens the overlay opened on */
        const val KEEP_RECENT = "keep_recent_screens"
        const val RECENT = 5

        /** The setting (in LookupActivity's preferences) to save every picture opened in Hiroi once OCR has read it */
        const val SAVE_PICTURES = "save_pictures"
        private const val CAPTURE = "capture.json"
        private const val BLOCKS = "blocks.json"
        private const val SOURCE = "source.json"
        private const val TREE = "tree.json"
        private const val SCREENSHOT = "screenshot.webp"
        private const val THUMBNAIL = "thumbnail.jpg"
        private const val THUMBNAIL_WIDTH = 270

        /** Lossless either way; lower is faster and a bit bigger */
        private const val SCREENSHOT_EFFORT = 30

        /** A picture's quality, saved lossily ([Snapshot.lossy]) */
        private const val PICTURE_QUALITY = 90
        private val FILE_TIME = DateTimeFormatter.ofPattern("yyyy-MM-dd_HH-mm-ss")
    }
}
