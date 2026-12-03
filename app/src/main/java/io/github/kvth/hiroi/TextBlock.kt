package io.github.kvth.hiroi

import android.graphics.Bitmap
import android.graphics.Rect
import android.graphics.RectF
import io.github.kvth.hiroi.japanese.Japanese
import io.github.kvth.hiroi.saved.Replay
import io.github.kvth.hiroi.saved.Snapshot

/**
 * A piece of on-screen text and where it is, in screen coordinates. [characters] are the screen
 * positions of its source text's characters, if known; [textOffset] is where [text] starts within
 * that source text. [ocr] marks text read from the screenshot rather than from the app.
 * [selection]: the characters of the source text selected in the app, if any; [cursor]: where
 * the cursor is in it, if it's the field being typed in. [rubies]: the furigana a web page wrote
 * over the source text.
 */
data class TextBlock(
    val text: String,
    val bounds: Rect,
    val characters: List<RectF?>? = null,
    val textOffset: Int = 0,
    val ocr: Boolean = false,
    val selection: IntRange? = null,
    val rubies: List<Ruby> = emptyList(),
    val cursor: Int? = null,
)

/** [rubies] over [text] itself */
fun TextBlock.textRubies(): List<Ruby> =
    rubies.map { it.copy(start = it.start - textOffset, end = it.end - textOffset) }.filter { it.start >= 0 && it.end <= text.length }

/** Screen rectangles of [text]'s characters [start] to [end], one per line; empty without character positions. */
fun TextBlock.lineRects(start: Int, end: Int): List<RectF> {
    val characters = characters ?: return emptyList()
    val lines = mutableListOf<RectF>()
    for (i in start until end) {
        val rect = characters.getOrNull(textOffset + i) ?: continue
        val last = lines.lastOrNull()
        if (last != null && rect.centerY() in last.top..last.bottom) last.union(rect) else lines += RectF(rect)
    }
    return lines
}

/**
 * The text inside [region] (screen coordinates), top to bottom: of boxes with character
 * positions, from the first character whose centre is inside to the last (so a sentence
 * wrapped over lines reads on, as a selection would); of
 * others, the whole text if at least half of the box is inside. A box's text that another
 * picked box's text already has (a container around its items) comes once.
 */
fun regionText(blocks: List<TextBlock>, region: Rect): String {
    val area = RectF(region)
    class Piece(val block: TextBlock, val text: String)
    val pieces = blocks.mapNotNull { block ->
        val characters = block.characters
        val text = if (characters != null && block.text.indices.any { characters.getOrNull(block.textOffset + it) != null }) {
            val inside = block.text.indices.filter { i ->
                characters.getOrNull(block.textOffset + i)?.let { area.contains(it.centerX(), it.centerY()) } == true
            }
            if (inside.isEmpty()) "" else block.text.substring(inside.first(), inside.last() + 1)
        } else {
            val inside = Rect(block.bounds)
            val covered = if (inside.intersect(region)) inside.width().toLong() * inside.height() else 0L
            block.text.takeIf { covered * 2 >= block.bounds.width().toLong() * block.bounds.height() }.orEmpty()
        }
        text.trim().takeIf { it.isNotEmpty() }?.let { Piece(block, it) }
    }
    return pieces
        .filterNot { piece -> pieces.any { other -> other.text.length > piece.text.length && piece.text in other.text } }
        .sortedWith(compareBy({ it.block.bounds.top }, { it.block.bounds.left }))
        .map { it.text }
        .distinct()
        .joinToString("\n")
}

/**
 * Whether the text runs down the screen (manga's): its first two characters with positions are
 * one under the other; one alone, if its box is twice as tall as wide.
 */
fun TextBlock.isVertical(): Boolean {
    val boxes = characters?.filterNotNull().orEmpty()
    if (boxes.size < 2) return bounds.height() > bounds.width() * 2
    val (a, b) = boxes
    return kotlin.math.abs(b.centerY() - a.centerY()) > kotlin.math.abs(b.centerX() - a.centerX())
}

/** Only text with Japanese in it gets a box; the rest (English labels, numbers, icons) is noise here. */
fun TextBlock.hasJapanese() = text.any(Japanese::isJapanese)

/** Hands the latest capture from the trigger (accessibility button or assistant) to [LookupActivity]. */
object CaptureStore {
    @Volatile
    var blocks: List<TextBlock> = emptyList()
        private set

    /** The app the text came from (for a card's {document-title}). */
    @Volatile
    var sourcePackage: String? = null

    /** The page's address as its browser told the assistant (Chrome does), for a card's {url} */
    @Volatile
    var assistUrl: String? = null

    /** What the app showed about where the text is from: title, address bar, pictures, playback time */
    @Volatile
    var source: ScreenSource = ScreenSource()

    /** The address of the page the text is from, if it's from one: the browser's own, else its address bar's */
    val pageUrl get() = assistUrl ?: source.url

    /** Where Android's accessibility button and the status and navigation bars are, which OCR leaves out ([Capture.ignored]) */
    @Volatile
    var ignored: List<Rect> = emptyList()
        private set

    /** The screen as it was when the overlay was triggered, for OCR; null if there is none. */
    @Volatile
    var screenshot: Bitmap? = null

    /** Called once when [LookupActivity] goes away, so an assistant session can end itself. */
    @Volatile
    var onClosed: (() -> Unit)? = null

    /** How the text was captured: [VIA_ACCESSIBILITY] or [VIA_ASSISTANT] (the assist structure) */
    @Volatile
    var via: String = VIA_ACCESSIBILITY
        private set

    /** The windows and views the text was read from (for a saved screen); null from the assistant */
    @Volatile
    var tree: RawScreen? = null
        private set

    /** The saved screen the overlay replays ([restore]); null for a capture of the screen now */
    @Volatile
    var replay: Replay? = null
        private set

    /** [raw] boxes as the overlay shows them ([ScreenTextReader.boxes]) */
    fun update(raw: List<TextBlock>, ignored: List<Rect> = emptyList(), via: String = VIA_ACCESSIBILITY, tree: RawScreen? = null) {
        replay = null
        this.via = via
        this.tree = tree
        this.ignored = ignored
        blocks = ScreenTextReader.boxes(raw.map { it.screenBlock() }).map { it.textBlock() }
    }

    /** A saved screen, to replay: the app's boxes as [replay] says, OCR reads the screenshot again. */
    fun restore(snapshot: Snapshot, replay: Replay) {
        this.replay = replay
        via = snapshot.via
        tree = snapshot.tree
        ignored = snapshot.ignored
        blocks = snapshot.blocks.filterNot { it.ocr }
        source = snapshot.source
        sourcePackage = snapshot.sourcePackage
        assistUrl = snapshot.assistUrl
        screenshot = snapshot.screenshot
        onClosed = null
    }

    const val VIA_ACCESSIBILITY = "accessibility"
    const val VIA_ASSISTANT = "assistant"
}
