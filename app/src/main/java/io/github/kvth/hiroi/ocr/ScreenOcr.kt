package io.github.kvth.hiroi.ocr

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Rect
import android.graphics.RectF
import com.google.android.gms.tasks.Tasks
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.Text
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.japanese.JapaneseTextRecognizerOptions
import io.github.kvth.hiroi.OcrBlocks
import io.github.kvth.hiroi.OcrCheck
import io.github.kvth.hiroi.TextBlock
import io.github.kvth.hiroi.hasJapanese
import io.github.kvth.hiroi.screenBlock
import io.github.kvth.hiroi.textBlock
import io.github.kvth.hiroi.japanese.Japanese
import java.text.Normalizer

/**
 * Reads text in a screenshot on the phone (bundled models, no network or Play Services), with the
 * [OcrEngine] chosen: PaddleOCR's models ([PaddleScreenOcr]) or ML Kit's Japanese recognizer.
 * Each line read becomes a [TextBlock] with a box per character, so tapping it works like tapping
 * app text.
 */
object ScreenOcr {
    private val recognizer by lazy { TextRecognition.getClient(JapaneseTextRecognizerOptions.Builder().build()) }

    /** Blocks until it's read, so call it off the main thread. */
    fun recognize(context: Context, screenshot: Bitmap, engine: OcrEngine): List<TextBlock> = when (engine) {
        OcrEngine.PADDLE -> PaddleScreenOcr.recognize(context, screenshot)
        OcrEngine.MLKIT -> Tasks.await(recognizer.process(InputImage.fromBitmap(screenshot, 0))).textBlocks.flatMap { it.lines }.mapNotNull(::toBlock)
    }

    /** The app's boxes once OCR has checked them ([appText]), and the text OCR adds ([newLines]: its lines, put together into blocks) */
    class Scan(val appText: List<TextBlock>, val newLines: List<TextBlock>)

    /**
     * Reads [screenshot] for the overlay. With [check], the app's boxes that don't say where
     * their characters are ([appText]) are kept only if OCR read their text there ([OcrCheck]),
     * unless the screenshot is black (an app that forbids screenshots). The lines added are
     * Japanese, not text the app already provides (see [duplicates]; in pieces, [OcrCheck.spelledOut]),
     * not furigana over or beside text there is ([OcrCheck.isFurigana]), not a Latin line with a symbol read as
     * kana ([OcrCheck.isMisreadSymbol]), and not in an area left out
     * ([ignored]: Android's accessibility button, the status bar). Those left are put together
     * into the blocks they're lines of ([OcrBlocks]: a speech bubble's columns, a paragraph's
     * rows). Read with [engine], unless [read] has its lines already. Blocks like [recognize].
     */
    fun scan(
        context: Context,
        screenshot: Bitmap,
        appText: List<TextBlock>,
        ignored: List<Rect>,
        check: Boolean,
        engine: OcrEngine,
        read: List<TextBlock> = recognize(context, screenshot, engine),
    ): Scan {
        val lines = read.filter { line -> ignored.none { it.contains(line.bounds.centerX(), line.bounds.centerY()) } }
        var app = appText
        var used = emptySet<Int>()
        if (check && !isBlack(screenshot)) {
            val asScreen = appText.map { it.screenBlock() }
            val checked = OcrCheck.check(asScreen, lines.map { it.screenBlock() })
            app = appText.indices.mapNotNull { i -> checked.boxes[i]?.let { if (it === asScreen[i]) appText[i] else it.textBlock() } }
            used = checked.used
        }
        // OCR's own lines too: the furigana a picture has over its text
        val appBlocks = app.map { it.screenBlock() }
        val lineBlocks = lines.map { it.screenBlock() }
        val newLines = lineBlocks.filterIndexed { i, line ->
            i !in used && line.hasJapanese() && !OcrCheck.isMisreadSymbol(line) && !duplicates(lines[i], app) &&
                !OcrCheck.spelledOut(line, appBlocks) && !OcrCheck.isFurigana(line, appBlocks + lineBlocks)
        }
        return Scan(app, OcrBlocks.group(newLines).map { it.textBlock() })
    }

    /** Whether [picture] is black all over, as apps that forbid screenshots give it */
    fun isBlack(picture: Bitmap) = (1..9).all { i ->
        (1..9).all { j ->
            val pixel = picture.getPixel(picture.width * i / 10, picture.height * j / 10)
            Color.red(pixel) < 16 && Color.green(pixel) < 16 && Color.blue(pixel) < 16
        }
    }

    /**
     * ML Kit's line: builds its text from its symbols (characters) rather than taking Line.text,
     * so every character has its box. ML Kit splits lines into elements; a space goes between two
     * elements only where both sides are Latin (words), never inside Japanese.
     */
    private fun toBlock(line: Text.Line): TextBlock? {
        val bounds = line.boundingBox ?: return null
        val text = StringBuilder()
        val characters = mutableListOf<RectF?>()
        for (element in line.elements) {
            val symbols = element.symbols
            if (symbols.isEmpty() || symbols.any { it.boundingBox == null }) {
                return TextBlock(line.text, bounds, ocr = true) // no character boxes: tap opens the panel
            }
            val first = symbols.first().text.firstOrNull()
            if (text.isNotEmpty() && first != null && !Japanese.isJapanese(text.last()) && !Japanese.isJapanese(first)) {
                text.append(' ')
                characters += null
            }
            for (symbol in symbols) {
                text.append(symbol.text)
                repeat(symbol.text.length) { characters += RectF(symbol.boundingBox) }
            }
        }
        if (text.isBlank()) return null
        return TextBlock(text.toString(), bounds, characters, ocr = true)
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
