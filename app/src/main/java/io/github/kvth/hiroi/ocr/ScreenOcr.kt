package io.github.kvth.hiroi.ocr

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Rect
import io.github.kvth.hiroi.PictureDetail
import io.github.kvth.hiroi.RustScreen
import io.github.kvth.hiroi.TextBlock
import kotlin.math.ceil
import kotlin.math.floor

/**
 * Reads text in a screenshot on the phone (bundled models, no network or Play Services) with
 * PaddleOCR's models ([PaddleScreenOcr]). Each line read becomes a [TextBlock] with a box per
 * character, so tapping it works like tapping app text.
 */
object ScreenOcr {

    /**
     * The app's boxes once OCR has checked them ([appText]), and the text OCR adds ([newLines]: its
     * lines, put together into blocks); [lines], all it read, to scan the same screenshot again with
     * other boxes from the app (none, for OCR only) without reading it again.
     */
    class Scan(val appText: List<TextBlock>, val newLines: List<TextBlock>, val lines: List<TextBlock>? = null)

    /**
     * Reads [screenshot] for the overlay. With [check], the app's boxes that don't say where
     * their characters are ([appText]) are kept only if OCR read their text there, unless the
     * screenshot is black (an app that forbids screenshots); one OCR placed the characters of is
     * a box per paragraph. The lines added are Japanese, not text the app already provides, not
     * furigana over or beside text there is, not a Latin line with a symbol read as kana, and not
     * in an area left out ([ignored]: Android's accessibility button, the status bar); put together
     * into the blocks they're lines of (a speech bubble's columns, a paragraph's rows). The Rust
     * core decides all that ([RustScreen.scan]). Blocks until it's read, so call it off the main
     * thread. With [read], the lines a scan of the same screenshot read ([Scan.lines]), it isn't
     * read again. [onFound]: where it found lines, as soon as it has, before it reads them.
     */
    fun scan(context: Context, screenshot: Bitmap, appText: List<TextBlock>, ignored: List<Rect>, check: Boolean, read: List<TextBlock>? = null, onFound: (List<Rect>) -> Unit = {}): Scan {
        val all = read ?: PaddleScreenOcr.recognize(context, screenshot, onFound)
        val (app, added) = RustScreen.scan(appText, all, ignored, check && !isBlack(screenshot))
        return Scan(app, added, all)
    }

    /**
     * The text in [area] of the screen (an area marked by hand, or a box read again), read from
     * it alone ([PaddleScreenOcr.recognizeArea]): from the picture's bigger copy ([detail]) where
     * there is one, else from [screenshot]. Its lines put together into blocks ([RustScreen.group]), each
     * with [area]. Blocks until it's read, so call it off the main thread.
     */
    fun readArea(context: Context, screenshot: Bitmap, detail: PictureDetail?, area: Rect): List<TextBlock> {
        val lines = if (detail != null && detail.area.width() > 0f) {
            val scale = detail.bitmap.width / detail.area.width()
            val inDetail = Rect(
                floor((area.left - detail.area.left) * scale).toInt(), floor((area.top - detail.area.top) * scale).toInt(),
                ceil((area.right - detail.area.left) * scale).toInt(), ceil((area.bottom - detail.area.top) * scale).toInt(),
            )
            PaddleScreenOcr.recognizeArea(context, detail.bitmap, inDetail, 1 / scale, detail.area.left, detail.area.top)
        } else {
            PaddleScreenOcr.recognizeArea(context, screenshot, area)
        }
        return RustScreen.group(lines).map { it.copy(area = Rect(area)) }
    }

    /** Whether [picture] is black all over, as apps that forbid screenshots give it */
    fun isBlack(picture: Bitmap) = (1..9).all { i ->
        (1..9).all { j ->
            val pixel = picture.getPixel(picture.width * i / 10, picture.height * j / 10)
            Color.red(pixel) < 16 && Color.green(pixel) < 16 && Color.blue(pixel) < 16
        }
    }
}
