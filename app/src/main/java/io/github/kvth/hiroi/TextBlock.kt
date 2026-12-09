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
 * over the source text, [links] the links it made of it, and [anchor] the HTML id of the heading
 * it's under. [parts]: the boxes it was joined from by hand ([joinedWith]), in the order they
 * were; empty for a box as captured. [look]: how OCR's text looks in the screenshot, to draw what
 * was read over it alike.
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
    val parts: List<TextBlock> = emptyList(),
    val look: TextLook? = null,
    val links: List<PageLink> = emptyList(),
    val anchor: String? = null,
)

/** The boxes as captured that this one is: its [TextBlock.parts], or itself */
fun TextBlock.captured(): List<TextBlock> = parts.ifEmpty { listOf(this) }

/**
 * This box and [other] as one, joined by hand (a box long-pressed): [other]'s text after this
 * one's, with a space between only where both sides are Latin letters or digits, their
 * characters' positions, furigana and links with them, around both, in this one's section if it
 * has one. Drawn and tapped as the boxes it was joined from ([TextBlock.parts]); OCR's only if both are.
 */
fun TextBlock.joinedWith(other: TextBlock): TextBlock {
    fun latin(c: Char?) = c != null && c.code < 0x80 && c.isLetterOrDigit()
    val separator = if (latin(text.lastOrNull()) && latin(other.text.firstOrNull())) " " else ""
    val otherStart = text.length + separator.length
    fun positions(block: TextBlock) = block.text.indices.map { block.characters?.getOrNull(block.textOffset + it) }
    val characters = (positions(this) + List(separator.length) { null } + positions(other)).takeIf { list -> list.any { it != null } }
    return TextBlock(
        text = text + separator + other.text,
        bounds = Rect(bounds).apply { union(other.bounds) },
        characters = characters,
        ocr = ocr && other.ocr,
        rubies = textRubies() + other.textRubies().map { it.copy(start = it.start + otherStart, end = it.end + otherStart) },
        parts = captured() + other.captured(),
        links = textLinks() + other.textLinks().map { it.copy(start = it.start + otherStart, end = it.end + otherStart) },
        anchor = anchor ?: other.anchor,
    )
}

/** [rubies] over [text] itself */
fun TextBlock.textRubies(): List<Ruby> =
    rubies.map { it.copy(start = it.start - textOffset, end = it.end - textOffset) }.filter { it.start >= 0 && it.end <= text.length }

/** [links] over [text] itself: what's left of them there */
fun TextBlock.textLinks(): List<PageLink> =
    links.map { it.copy(start = maxOf(0, it.start - textOffset), end = minOf(text.length, it.end - textOffset)) }.filter { it.start < it.end }

/** What the web page said about [text] itself: its furigana, links and section */
fun TextBlock.pageMarkup() = PageMarkup(textRubies(), textLinks(), anchor)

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
