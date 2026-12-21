package io.github.kvth.hiroi.ocr

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Rect
import io.github.kvth.hiroi.OcrBlocks
import io.github.kvth.hiroi.OcrCheck
import io.github.kvth.hiroi.Paragraphs
import io.github.kvth.hiroi.PictureDetail
import io.github.kvth.hiroi.TextBlock
import io.github.kvth.hiroi.hasJapanese
import io.github.kvth.hiroi.screenBlock
import io.github.kvth.hiroi.textBlock
import java.text.Normalizer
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
     * their characters are ([appText]) are kept only if OCR read their text there ([OcrCheck]),
     * unless the screenshot is black (an app that forbids screenshots); one OCR placed the
     * characters of is a box per paragraph ([Paragraphs]). The lines added are
     * Japanese, not text the app already provides (see [duplicates]; in pieces, [OcrCheck.spelledOut]),
     * not furigana over or beside text there is ([OcrCheck.isFurigana]), not a Latin line with a symbol read as
     * kana ([OcrCheck.isMisreadSymbol]), and not in an area left out
     * ([ignored]: Android's accessibility button, the status bar). Those left are put together
     * into the blocks they're lines of ([OcrBlocks]: a speech bubble's columns, a paragraph's
     * rows). Blocks until it's read, so call it off the main thread. With [read], the lines a
     * scan of the same screenshot read ([Scan.lines]), it isn't read again. [onFound]: where it
     * found lines, as soon as it has, before it reads them.
     */
    fun scan(context: Context, screenshot: Bitmap, appText: List<TextBlock>, ignored: List<Rect>, check: Boolean, read: List<TextBlock>? = null, onFound: (List<Rect>) -> Unit = {}): Scan {
        val all = read ?: PaddleScreenOcr.recognize(context, screenshot, onFound)
        val lines = all.filter { line -> ignored.none { it.contains(line.bounds.centerX(), line.bounds.centerY()) } }
        var app = appText
        var used = emptySet<Int>()
        if (check && !isBlack(screenshot)) {
            val asScreen = appText.map { it.screenBlock() }
            val checked = OcrCheck.check(asScreen, lines.map { it.screenBlock() })
            // A box OCR placed the characters of (a note scrolled through) is split into its paragraphs
            // now, as boxes knowing where their characters are were ([ScreenTextReader.boxes])
            app = appText.indices.flatMap { i ->
                val box = checked.boxes[i] ?: return@flatMap emptyList()
                if (box === asScreen[i]) listOf(appText[i]) else Paragraphs.split(box).map { it.textBlock() }
            }
            used = checked.used
        }
        // OCR's own lines too: the furigana a picture has over its text
        val appBlocks = app.map { it.screenBlock() }
        val lineBlocks = lines.map { it.screenBlock() }
        val newLines = lineBlocks.filterIndexed { i, line ->
            i !in used && line.hasJapanese() && !OcrCheck.isMisreadSymbol(line) && !duplicates(lines[i], app) &&
                !OcrCheck.spelledOut(line, appBlocks) && !OcrCheck.isFurigana(line, appBlocks + lineBlocks)
        }
        return Scan(app, OcrBlocks.group(newLines).map { it.textBlock() }, all)
    }

    /**
     * The text in [area] of the screen (an area marked by hand, or a box read again), read from
     * it alone ([PaddleScreenOcr.recognizeArea]): from the picture's bigger copy ([detail]) where
     * there is one, else from [screenshot]. Its lines put together into blocks ([OcrBlocks]), each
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
        return OcrBlocks.group(lines.map { it.screenBlock() }).map { it.textBlock().copy(area = Rect(area)) }
    }

    /** Whether [picture] is black all over, as apps that forbid screenshots give it */
    fun isBlack(picture: Bitmap) = (1..9).all { i ->
        (1..9).all { j ->
            val pixel = picture.getPixel(picture.width * i / 10, picture.height * j / 10)
            Color.red(pixel) < 16 && Color.green(pixel) < 16 && Color.blue(pixel) < 16
        }
    }

    /**
     * Whether [block] (from OCR) repeats text the app already provides: it mostly lies inside an
     * app box that has the same text, or on the app's own characters. Lying inside isn't enough:
     * apps like Instagram describe a whole picture ("写真、…"), and the text in the picture must
     * still count.
     */
    fun duplicates(block: TextBlock, appText: List<TextBlock>): Boolean {
        val area = block.bounds.width().toLong() * block.bounds.height()
        if (area <= 0) return true
        val text = compact(block.text)
        return appText.any { other ->
            val overlap = Rect()
            overlap.setIntersect(block.bounds, other.bounds) &&
                overlap.width().toLong() * overlap.height() * 2 >= area &&
                compact(other.text).let { it.contains(text) || text.contains(it) }
        } || coveredByAppCharacters(block, text, appText)
    }

    /**
     * Whether the app drew most of the line itself: nearly as many of the app's characters lie
     * inside it as it has letters, though in several boxes (a web page's paragraph is split at
     * its links and bold words). Which characters they are doesn't matter, since OCR misreads
     * text an app draws in a font of its own (mokuro's columns: F今日も大猟! for 今日も大猟！),
     * and only letters count: punctuation is what it reads worst (これは、 for これは…).
     */
    private fun coveredByAppCharacters(block: TextBlock, text: String, appText: List<TextBlock>): Boolean {
        if (text.isEmpty()) return true
        var there = 0
        for (other in appText) {
            val characters = other.characters ?: continue
            if (!Rect.intersects(block.bounds, other.bounds)) continue
            for (i in other.text.indices) {
                if (other.text[i].isWhitespace()) continue
                val box = characters.getOrNull(other.textOffset + i) ?: continue
                if (block.bounds.contains(box.centerX().toInt(), box.centerY().toInt())) there++
            }
        }
        return there > 0 && there >= text.count(Char::isLetterOrDigit) * COVERED
    }

    private const val COVERED = 0.8

    /** Without spaces, and full-width forms as their usual ones (！ as !, ５ as 5), as OCR often reads them */
    private fun compact(text: String) = Normalizer.normalize(text, Normalizer.Form.NFKC).filterNot { it.isWhitespace() }
}
