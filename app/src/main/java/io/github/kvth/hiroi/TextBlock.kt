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
 * was read over it alike. [original]: the box as it was before its text was corrected by hand
 * ([editedTo]); null if it wasn't. [area]: the area (in screen coordinates) OCR read it from by
 * hand, which it takes the place of the boxes in ([BoxFixes]); null for a box read with the screen.
 * [description]: what the app says of a view for screen readers (a picture's description), not text
 * it draws there: OCR's boxes of what's in the picture go over it.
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
    val original: TextBlock? = null,
    val area: Rect? = null,
    val description: Boolean = false,
)

/** The boxes as captured that this one is: its [TextBlock.parts], or itself */
fun TextBlock.captured(): List<TextBlock> = parts.ifEmpty { listOf(this) }

/** The boxes as read from the screen that this one was made of: before they were joined and corrected by hand */
fun TextBlock.sources(): List<TextBlock> = when {
    parts.isNotEmpty() -> parts.flatMap { it.sources() }
    original != null -> original.sources()
    else -> listOf(this)
}

/** Whether OCR read this box from an area marked by hand ([TextBlock.area]), corrected since or not */
fun TextBlock.fromArea() = area != null || original?.area != null

/** Whether this box was joined or corrected by hand, rather than as read from the screen */
fun TextBlock.byHand() = parts.isNotEmpty() || original != null

/**
 * This box with its text corrected by hand to [newText] (the panel's Edit), [original] the box
 * as it was read. What was known about its characters goes with them ([TextEdit]): where they
 * are, how OCR saw them, the page's links over them, and its furigana over those left as they
 * were. A character typed in place of others is where they were; one typed among them shares
 * the place of the one before it (the Rust core's TextEdit says, [RustScreen.edit]). A box joined by hand has each of its boxes corrected as their
 * part of the text says, and is joined again; one whose text is all gone is left out (only one
 * left: that one corrected). Back as it was read when the text is.
 */
fun TextBlock.editedTo(newText: String): TextBlock {
    val first = original ?: this
    if (newText == first.text) return first
    if (newText == text) return this
    if (parts.isNotEmpty()) return joinedEditedTo(newText, first)
    val vertical = isVertical()
    fun own(list: List<RectF?>) = text.indices.map { list.getOrNull(textOffset + it) }
    val characters = characters?.let(::own)
    val glyphs = look?.glyphs?.map { it?.rectF() }?.let(::own)
    val rubies = textRubies()
    val links = textLinks()
    val edit = RustScreen.edit(
        text, newText, places = listOfNotNull(characters, glyphs).map { it to vertical },
        unchanged = rubies.map { it.start until it.end }, spans = links.map { it.start until it.end },
    )
    val placed = edit.places.iterator()
    val newCharacters = characters?.let { placed.next() }
    val newGlyphs = glyphs?.let { placed.next() }
    return TextBlock(
        text = newText,
        bounds = bounds,
        characters = newCharacters?.takeIf { list -> list.any { it != null } },
        ocr = ocr,
        rubies = rubies.indices.mapNotNull { i -> edit.unchanged[i]?.let { rubies[i].copy(start = it.first, end = it.last + 1) } },
        look = look?.let { it.copy(glyphs = newGlyphs.orEmpty().map { g -> g?.boxF() }) },
        links = links.indices.mapNotNull { i -> edit.spans[i]?.let { links[i].copy(start = it.first, end = it.last + 1) } },
        anchor = anchor,
        original = first,
        description = description,
    )
}

/** [editedTo] for a box joined by hand: each of its boxes gets the characters that are or take the place of its own */
private fun TextBlock.joinedEditedTo(newText: String, first: TextBlock): TextBlock {
    // Where each box's text starts in this one's: after the others', and the space joining put between
    val starts = mutableListOf(0)
    parts.drop(1).fold(parts.first()) { joined, part -> joined.joinedWith(part).also { starts += it.text.length - part.text.length } }
    val edit = RustScreen.edit(text, newText)
    val texts = parts.map { StringBuilder() }
    for (i in newText.indices) {
        val origin = edit.origins[i].takeIf { it >= 0 } ?: 0
        val part = starts.indexOfLast { it <= origin }.coerceAtLeast(0)
        // A space joining put there, which joining them again puts back
        if (edit.kept[i] && origin >= starts[part] + parts[part].text.length) continue
        texts[part].append(newText[i])
    }
    val edited = parts.indices.filter { texts[it].isNotEmpty() }.map { parts[it].editedTo(texts[it].toString()) }
    if (edited.size <= 1) return edited.singleOrNull() ?: this
    return edited.drop(1).fold(edited.first()) { joined, part -> joined.joinedWith(part) }.copy(anchor = anchor, original = first)
}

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

/**
 * Screen rectangles of [text]'s characters [start] to [end], one per line, or per column of
 * vertical text (core's [TextLines], called as the overlay draws: until the app no longer has the
 * Kotlin core, then Kotlin of its own); empty without character positions.
 */
fun TextBlock.lineRects(start: Int, end: Int): List<RectF> {
    val characters = characters ?: return emptyList()
    return TextLines.of((start until end).map { characters.getOrNull(textOffset + it)?.boxF() }, isVertical()).map { it.rectF() }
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

    /** The windows and views the text was read from (a saved screen's tree.json); null from the assistant */
    @Volatile
    var tree: String? = null
        private set

    /** The saved screen the overlay replays ([restore]); null for a capture of the screen now */
    @Volatile
    var replay: Replay? = null
        private set

    /** A picture opened in Hiroi ([showPicture]: picked, shared or photographed), not a screen: shown as a saved screen is */
    @Volatile
    var picture = false
        private set

    /** What the [picture] is (the file's name, or Camera), as an app's name is for a screen */
    @Volatile
    var pictureLabel: String? = null
        private set

    /** The [picture] bigger than fitted to the screen, to draw zoomed in; null if it isn't */
    @Volatile
    var pictureDetail: PictureDetail? = null
        private set

    /** The overlay shows a saved screen or a picture, with no app below it to scroll or pause */
    val notLive get() = replay != null || picture

    /** [raw] boxes as the overlay shows them ([RustScreen.boxes]) */
    fun update(raw: List<TextBlock>, ignored: List<Rect> = emptyList(), via: String = VIA_ACCESSIBILITY, tree: String? = null) {
        replay = null
        picture = false
        pictureLabel = null
        pictureDetail = null
        this.via = via
        this.tree = tree
        this.ignored = ignored
        blocks = RustScreen.boxes(raw)
    }

    /** A saved screen, to replay: the app's boxes as [replay] says, OCR reads the screenshot again. */
    fun restore(snapshot: Snapshot, replay: Replay) {
        this.replay = replay
        picture = false
        pictureLabel = null
        pictureDetail = null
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

    /** A picture fitted to the screen ([Snapshot.fitted]), with no boxes: OCR reads it */
    fun showPicture(fitted: Snapshot, label: String?, detail: PictureDetail?) {
        replay = null
        picture = true
        pictureLabel = label
        pictureDetail = detail
        via = VIA_ACCESSIBILITY
        tree = null
        ignored = emptyList()
        blocks = emptyList()
        source = ScreenSource()
        sourcePackage = null
        assistUrl = null
        screenshot = fitted.screenshot
        onClosed = null
    }

    /** The screenshot and the picture's bigger copy let go of, once the overlay showing them closes */
    fun releasePixels() {
        screenshot = null
        pictureDetail = null
    }

    const val VIA_ACCESSIBILITY = "accessibility"
    const val VIA_ASSISTANT = "assistant"
}
