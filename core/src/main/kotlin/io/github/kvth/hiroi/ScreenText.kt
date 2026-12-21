package io.github.kvth.hiroi

import io.github.kvth.hiroi.japanese.Japanese
import kotlin.math.abs
import kotlin.math.ceil

/**
 * A piece of text on screen and where it is: core's side of the app's TextBlock. [characters] are
 * where its source text's characters are, if known; [textOffset] is where [text] starts in that
 * source text. [ocr]: read from the screenshot rather than from the app. [selection]: the
 * characters of its source text selected in the app, if any; [cursor]: where the cursor is in
 * it, if it's the field being typed in. [rubies]: the furigana a web page wrote over its source text,
 * [links]: the links it made of it, and [anchor]: the HTML id of the heading it's under, for a link
 * to its section. [look]: how OCR's text looks in the screenshot. [edited]: the text as corrected
 * by hand, if it was (the overlay's Edit); [text] is as it was read. [area]: the area OCR read it
 * from by hand (the overlay's Read area, or Read again), if it was. [removed]: a box marked by
 * hand as not text (the overlay's Not text), which a saved screen keeps to leave it out again.
 */
data class ScreenBlock(
    val text: String,
    val bounds: Box,
    val characters: List<BoxF?>? = null,
    val textOffset: Int = 0,
    val ocr: Boolean = false,
    val selection: IntRange? = null,
    val rubies: List<Ruby> = emptyList(),
    val cursor: Int? = null,
    val look: TextLook? = null,
    val links: List<PageLink> = emptyList(),
    val anchor: String? = null,
    val edited: String? = null,
    val area: Box? = null,
    val removed: Boolean = false,
) {
    fun hasJapanese() = text.any(Japanese::isJapanese)
}

/**
 * How text OCR read looks in the screenshot, so what was read can be drawn over it looking
 * alike: the colour of its [ink] (the strokes' fill) and of the [background] around it (ARGB),
 * and where each character's ink is ([glyphs], indexed as the block's characters are; null where
 * it has none), its outline included. [stroke]: how thick the fill's strokes are, in pixels
 * (bold text's are thicker). [outline]: the colour of the outline around the strokes, if they
 * have one (a subtitle's), [outlineWidth] pixels wide; [shadow] the colour of a soft shadow
 * around them instead, if they have one (a subtitle's on a video). [angle]: how far the text's rows or columns are
 * turned, in degrees clockwise (a sign photographed at a slant); each glyph's box is then as it
 * is upright, centred where its ink is. [alternatives]: what else each character may be, the
 * recognizer's next likeliest readings of it, likeliest first (indexed as [glyphs]), for
 * correcting a character it read wrong (未 for 末).
 */
data class TextLook(
    val ink: Int,
    val background: Int,
    val glyphs: List<BoxF?>,
    val stroke: Float = 0f,
    val outline: Int? = null,
    val outlineWidth: Float = 0f,
    val angle: Float = 0f,
    val shadow: Int? = null,
    val alternatives: List<List<String>> = emptyList(),
)

/**
 * A view of the accessibility tree as it was captured, with what reading the screen takes from
 * it: [viewId] is the whole resource name ("com.android.chrome:id/url_bar"); [state] what a
 * control says about its state; [hint]: its text is only the hint of an empty field;
 * [characters] where its text's characters are, as the app reported them (asked for visible
 * views with Japanese text); [selection] the characters of its text selected (not a cursor);
 * [cursor] where the cursor is in its text, if it's the focused field and has text, not a hint;
 * [extras] what else the app said about it, as text: Chrome (and its WebView) says what each
 * element is ([CHROME_ROLE]), a <ruby>'s reading ([CHROME_HINT]) and a link's or an image's
 * address ([CHROME_URL]), and has an element's HTML id as its [viewId]. An
 * invisible view's children aren't captured, except in a web page where none of the views
 * beside it shows, as what's in an element can show outside it: Chrome calls an element off
 * screen by its own box, and the mobile Wikipedia's page is in one a screen high at the top, the
 * article overflowing it. Then only those that show, or have some in them that do, are captured.
 * Also captured: the last heading of a web page before what shows, found among what doesn't,
 * with what's in it (AccessibilityCapture.headingAbove), for the section the text at the top is in.
 */
data class RawNode(
    val className: String? = null,
    val viewId: String? = null,
    val text: String? = null,
    val description: String? = null,
    val state: String? = null,
    val box: Box = Box(0, 0, 0, 0),
    val visible: Boolean = true,
    val editable: Boolean = false,
    val clickable: Boolean = false,
    val hint: Boolean = false,
    val characters: List<BoxF?>? = null,
    val selection: IntRange? = null,
    val cursor: Int? = null,
    val extras: Map<String, String> = emptyMap(),
    val children: List<RawNode> = emptyList(),
) {
    /** Whether this view or one in it is [predicate]'s */
    fun any(predicate: (RawNode) -> Boolean): Boolean = predicate(this) || children.any { it.any(predicate) }

    /** The reading a web page wrote over its text, if it's a <ruby>'s base */
    val rubyReading get() = extras[CHROME_HINT]?.takeIf { extras[CHROME_ROLE] == "ruby" && it.isNotBlank() }

    /** The address a web page's link goes to, if it's one */
    val linkUrl get() = extras[CHROME_URL]?.takeIf { extras[CHROME_ROLE] == "link" && it.isNotBlank() }

    /** Whether it's a web page's heading (<h1> to <h6>) */
    val isHeading get() = extras[CHROME_ROLE] == "heading"

    /**
     * The HTML id a link to it would go to, if it's a web page's heading: its own (Wikipedia's
     * <h2 id="沿革">), else the first of an element in it that Chrome passes on (<h2><span
     * id="沿革">). Chrome gives an element's id as its view's ID, without a package; it leaves out
     * Aozora Bunko's <h4><a id="midashi10">, an <a> without an href, so its headings have none.
     */
    val headingId: String? get() = if (!isHeading) null else htmlId ?: firstId(children)

    private val htmlId get() = viewId?.takeIf { it.isNotBlank() && ":id/" !in it }

    private fun firstId(nodes: List<RawNode>): String? = nodes.firstNotNullOfOrNull { it.htmlId ?: firstId(it.children) }

    /**
     * Its text, unless that's only the name of the file it shows: Chrome names an image without
     * alt text after it (960px-Fuji_Plain.jpg?utm_source=… on Wikipedia).
     */
    val shownText get() = text?.takeUnless { extras[CHROME_ROLE] == "image" && extras[CHROME_URL]?.contains(it) == true }

    companion object {
        const val CHROME_ROLE = "AccessibilityNodeInfo.chromeRole"
        const val CHROME_HINT = "AccessibilityNodeInfo.hint"
        const val CHROME_URL = "AccessibilityNodeInfo.targetUrl"
        const val CHROME_DISPLAY = "AccessibilityNodeInfo.cssDisplay"
    }
}

/** A window on screen, as Android's AccessibilityWindowInfo has it: its [type] is one of its TYPE_ constants */
data class RawWindow(
    val type: Int,
    val active: Boolean,
    val title: String?,
    val packageName: String?,
    val box: Box,
    val root: RawNode,
) {
    companion object {
        const val TYPE_APPLICATION = 1
        const val TYPE_INPUT_METHOD = 2
        const val TYPE_SYSTEM = 3
        const val TYPE_MAGNIFICATION_OVERLAY = 6
    }
}

/**
 * The screen's windows as the accessibility service captured them, top to bottom as Android
 * lists them, without Hiroi's overlay. [accessibilityButtonLabel] is Hiroi's label, which Android's
 * accessibility button shows ([ScreenTextReader.read] leaves that window out).
 */
data class RawScreen(val windows: List<RawWindow>, val accessibilityButtonLabel: String? = null)

/** The text on screen as [ScreenTextReader] read it, what the app showed about where it's from, and the areas OCR leaves out */
class ScreenText(val blocks: List<ScreenBlock>, val source: ScreenSource, val ignored: List<Box>)

/**
 * Reads the text on a captured screen: every visible view's text, in all windows. The app in
 * front (its active window) also tells where its text is from ([ScreenSource]).
 */
object ScreenTextReader {
    fun read(screen: RawScreen): ScreenText {
        val found = mutableListOf<Found>()
        val source = ScreenSourceCollector()
        var windowTitle: String? = null
        val ignored = mutableListOf<Box>()
        val label = screen.accessibilityButtonLabel
        val whole = screen.windows.map { it.box }.fold(Box(0, 0, 0, 0), Box::union)
        val shortSide = minOf(whole.width, whole.height)
        // The windows above the one read now, which cover what's under them
        val above = mutableListOf<Box>()
        // For each view found, the windows above its own
        val coveredBy = mutableListOf<List<Box>>()
        for (window in screen.windows) {
            val system = window.type == RawWindow.TYPE_SYSTEM
            // Android's accessibility button (floating, with Hiroi's icon) lists its features by
            // their labels, Hiroi's (Hiroi 拾い screen text) and others' (拡大): none of it is text
            // on screen. It's the system's window that has Hiroi's label.
            if (system && label != null && window.root.any { it.description == label }) {
                ignored += window.box
                above += window.box
                continue
            }
            // The status and navigation bars, thin and across the screen: OCR reads their icons
            // as text (20:06イb), so it leaves them out; their text (the clock) is read as any other.
            val bar = minOf(window.box.width, window.box.height) <= shortSide / 6 && maxOf(window.box.width, window.box.height) >= shortSide
            if (system && window.packageName == SYSTEM_UI && bar) ignored += window.box
            val app = window.active && window.type == RawWindow.TYPE_APPLICATION
            if (app) windowTitle = window.title
            val first = found.size
            collect(window.root, found, source.takeIf { app }, false, Labels(!system, shortSide), Sections())
            repeat(found.size - first) { coveredBy += above.toList() }
            // The magnifier's frame is drawn around the screen, over nothing
            if (window.type != RawWindow.TYPE_MAGNIFICATION_OVERLAY) above += window.box
        }
        // A dialog's or a floating button's window hides the text under it, which a tap there
        // would otherwise find (the smallest box under it); the status bar, a list scrolled under it.
        val shown = found.indices.mapNotNull { i -> found[i].uncovered(coveredBy[i]) }
        val blocks = shown.map { f ->
            if (f.text != null) {
                ScreenBlock(
                    f.text, f.box, f.characters, selection = f.node.selection?.takeIf { it.last < f.text.length },
                    rubies = listOfNotNull(f.node.rubyReading?.let { Ruby(0, f.text.length, it) }),
                    cursor = f.node.cursor?.takeIf { it <= f.text.length },
                    links = listOfNotNull(f.link?.let { PageLink(0, f.text.length, it) }), anchor = f.anchor,
                )
            } else {
                ScreenBlock(f.description!!, f.box, links = listOfNotNull(f.link?.let { PageLink(0, f.description.length, it) }), anchor = f.anchor)
            }
        }
        val joined = blocks.indices.groupBy { shown[it].lines ?: -1 - it }.values.flatMap { group ->
            joinLines(group.map(blocks::get), placed = group.all { shown[it].node.extras[RawNode.CHROME_DISPLAY] == "inline-block" })
        }
        return ScreenText(joined, source.result(windowTitle), ignored)
    }

    /**
     * The boxes the overlay shows of [raw]: without invisible characters ([visible]), trimmed,
     * only those with Japanese text, one per text and place, no containers that only repeat
     * a box inside them, and a box per paragraph ([Paragraphs]).
     */
    fun boxes(raw: List<ScreenBlock>): List<ScreenBlock> = raw
        .map(::visible)
        .map { it.copy(text = it.text.trim(), textOffset = it.textOffset + it.text.length - it.text.trimStart().length) }
        .filter { it.hasJapanese() && !it.bounds.isEmpty }
        .let(::withoutDuplicates)
        .let(::withoutRepeats)
        .flatMap(Paragraphs::split)

    /**
     * [block] without the characters that show nothing ([Japanese.isInvisible]), so a word can be
     * looked up across them. What's left is its source text: its characters' positions,
     * selection, cursor, furigana and links are where they were in that; a selection, furigana or
     * link over nothing else goes.
     */
    internal fun visible(block: ScreenBlock): ScreenBlock {
        val text = block.text
        if (text.none(Japanese::isInvisible)) return block
        val kept = text.indices.filterNot { Japanese.isInvisible(text[it]) }
        // Where the character at [source] (or the cursor before it) is in what's left
        fun at(source: Int): Int {
            val i = source - block.textOffset
            var n = 0
            while (n < kept.size && kept[n] < i) n++
            return n
        }
        // Those from [start] up to [end] (exclusive), if any, and all inside the text
        fun range(start: Int, end: Int): IntRange? =
            (at(start) until at(end)).takeIf { !it.isEmpty() && start >= block.textOffset && end <= block.textOffset + text.length }
        return block.copy(
            text = kept.joinToString("") { text[it].toString() },
            characters = block.characters?.let { characters -> kept.map { characters.getOrNull(block.textOffset + it) } },
            textOffset = 0,
            selection = block.selection?.let { range(it.first, it.last + 1) },
            cursor = block.cursor?.takeIf { it in block.textOffset..block.textOffset + text.length }?.let(::at),
            rubies = block.rubies.mapNotNull { ruby -> range(ruby.start, ruby.end)?.let { ruby.copy(start = it.first, end = it.last + 1) } },
            links = block.links.mapNotNull { link -> range(link.start, link.end)?.let { link.copy(start = it.first, end = it.last + 1) } },
        )
    }

    /** Every character in the same place, which is no answer: Chrome's before it has loaded them. */
    fun placeholder(characters: List<BoxF?>?): Boolean =
        characters != null && characters.size > 1 && characters.all { it == characters[0] }

    /**
     * A view with text (or, for want of it, a description). Views that are the [lines] of one web
     * page element share its number. [box] and [characters] are the view's, less what's covered.
     * [link]: the address of the web page's link it's in; [anchor]: the HTML id of the heading it's under.
     */
    private class Found(
        val node: RawNode, val text: String?, val description: String?, val lines: Int?, val link: String?, val anchor: String?,
        val box: Box = node.box, val characters: List<BoxF?>? = node.characters,
    ) {
        /**
         * What of it [covers] leave to be seen: its box cut down ([uncovered]), and no position
         * for a character whose middle is covered, which a tap there can't mean. Null if
         * nothing's left: the box, or every character it knew the position of.
         */
        fun uncovered(covers: List<Box>): Found? {
            val box = uncovered(box, covers) ?: return null
            val characters = characters?.map { c -> c?.takeUnless { covers.any { it.contains(c.centerX, c.centerY) } } }
            if (characters != null && this.characters!!.any { it != null } && characters.all { it == null }) return null
            return Found(node, text, description, lines, link, anchor, box, characters)
        }
    }

    /**
     * What's left to see of [box] under [covers]: null if one hides all of it; cut down to the
     * rest where one covers it from side to side up to an edge (the status bar over the top of a
     * paragraph), else as it is (a floating button over its corner, a band over its middle).
     */
    internal fun uncovered(box: Box, covers: List<Box>): Box? {
        var rest = box
        for (cover in covers) {
            if (!cover.intersects(rest)) continue
            if (cover.contains(rest)) return null
            val across = cover.left <= rest.left && cover.right >= rest.right
            val down = cover.top <= rest.top && cover.bottom >= rest.bottom
            rest = when {
                across && cover.top <= rest.top -> rest.copy(top = cover.bottom)
                across && cover.bottom >= rest.bottom -> rest.copy(bottom = cover.top)
                down && cover.left <= rest.left -> rest.copy(left = cover.right)
                down && cover.right >= rest.right -> rest.copy(right = cover.left)
                else -> rest
            }
        }
        return rest
    }

    /**
     * Which descriptions to take, for want of text: none in the system's windows (the status
     * bar's 電波状態:レベル3), and none that [isLabel] says are only for screen readers.
     * [shortSide]: the screen's shorter side.
     */
    private class Labels(val inWindow: Boolean, val shortSide: Int)

    /**
     * Whether [description] of [node] is only what a screen reader says, not text on screen: an
     * icon's (the back arrow; Instagram's heart, いいね！, a small square button), or one that
     * would have to be drawn huge to fill its view (Instagram's リール動画です。ダブルタップで再生… over
     * the whole reel), as no text is.
     */
    internal fun isLabel(node: RawNode, description: String, shortSide: Int): Boolean {
        if (node.className?.contains("Image") == true) return true
        val box = node.box
        val long = maxOf(box.width, box.height)
        if (node.clickable && long <= shortSide / 7 && long * 2 <= minOf(box.width, box.height) * 3) return true
        return largestCharacter(description, box) > shortSide / 10.0
    }

    /**
     * The biggest characters [text] could be drawn in to fit in [box], in as many lines as
     * that takes: square, a line apart, and half as wide outside Japanese (Latin letters, digits).
     */
    internal fun largestCharacter(text: String, box: Box): Double {
        val size = text.sumOf { if (it.isWhitespace()) 0.0 else if (Japanese.isJapanese(it)) 1.0 else 0.5 }
        if (size == 0.0 || box.isEmpty) return 0.0
        return (1..ceil(size).toInt()).maxOf { lines -> minOf(box.height.toDouble() / lines, box.width / ceil(size / lines)) }
    }

    /**
     * The section of a web page the views collected now are in: the HTML id of the last heading
     * before them, as headings come in the page ([RawNode.headingId]); null before the first, or
     * after one without an id, whose section can't be linked to.
     */
    private class Sections {
        var anchor: String? = null
    }

    /**
     * [source]: the app in front's window, whose views also go there; [inToolbar]: [node] is in its
     * app bar; [labels]: which descriptions count; [sections]: the window's, which [node]'s section
     * is in, as far as it's been read; [web]: it's in a web page; [lines]: it's a line of the
     * element with that number; [link]: it's in a web page's link to that address.
     */
    private fun collect(
        node: RawNode, out: MutableList<Found>, source: ScreenSourceCollector?, inToolbar: Boolean, labels: Labels, sections: Sections,
        web: Boolean = false, lines: Int? = null, link: String? = null,
    ) {
        if (node.className == ScreenSourceCollector.WEB_VIEW) sections.anchor = null
        if (web && node.isHeading) sections.anchor = node.headingId
        // Every address on the page tells what its address bar leaves out
        if (web && source != null) node.extras[RawNode.CHROME_URL]?.let(source::address)
        // A <br> among a paragraph's pieces is where its text breaks: Chrome says it's off
        // screen, as it's no wider than the cursor
        if (lines != null && isLineBreak(node)) {
            out += Found(node, "\n", null, lines, link, sections.anchor)
            return
        }
        // An element of a web page off screen can have what shows in it (see RawNode): not its
        // own text, but theirs
        if (!node.visible) {
            if (web) for (child in node.children) collect(child, out, source, inToolbar, labels, sections, web = true)
            return
        }
        val inWeb = web || node.className == ScreenSourceCollector.WEB_VIEW
        val inLink = node.linkUrl ?: link
        val text = node.shownText
        // A link around an image named after its file is described by that name too
        val description = node.description?.takeIf { d ->
            labels.inWindow && !isLabel(node, d, labels.shortSide) && !node.any { it.text == d && it.shownText == null }
        }
        val hasText = !text.isNullOrBlank() || !description.isNullOrBlank()
        // Chrome reports a block's lines as nodes of their own when the page sets each line
        // apart, as mokuro's speech bubbles do: one text-less node with only lines in it. It
        // also cuts a paragraph into pieces around each <ruby> (今日は, 漢字, を…), and a link
        // among them is a node with its own pieces in it, which are the paragraph's too. An
        // element with blocks in it as well has each run of pieces in a line between them as a
        // paragraph's (an Anki card's word, <ruby>聞</ruby>こえる, before the <div> of its meaning).
        val pieces = inWeb && text.isNullOrBlank() && node.children.isNotEmpty() && node.children.all(::isPiece)
        val childLines = when {
            pieces && lines != null -> lines
            pieces && node.children.size > 1 -> out.size
            else -> null
        }
        // A link's description only repeats its pieces' text
        if (hasText && childLines == null) out += Found(node, text?.takeIf { it.isNotBlank() }, description, lines, inLink, sections.anchor.takeIf { inWeb })
        var toolbar = inToolbar
        if (source != null) {
            val view = SourceNode(
                node.className, node.viewId?.substringAfter(":id/"), node.text, node.description, node.state, node.box, node.editable, node.hint,
            )
            toolbar = inToolbar || source.toolbar(view)
            source.visit(view, toolbar)
        }
        val runs = inWeb && text.isNullOrBlank() && !pieces
        var run: Int? = null
        for (child in node.children) {
            val inRun = runs && isPiece(child) && inLine(child)
            if (!inRun) run = null else if (run == null) run = out.size
            collect(child, out, source, toolbar, labels, sections, inWeb, if (runs) run else childLines, inLink)
        }
    }

    /** A web page's <br> */
    private fun isLineBreak(node: RawNode) = node.extras[RawNode.CHROME_ROLE] == "lineBreak" && node.children.isEmpty()

    /** Set in a line: text, a <ruby>, a <br>, or an element displayed inline (a <span>, a link), not a block or a table's cell */
    private fun inLine(node: RawNode) =
        node.extras[RawNode.CHROME_ROLE] in INLINE_ROLES || node.extras[RawNode.CHROME_DISPLAY]?.startsWith("inline") == true

    /** Plain text with nothing in it: not a link, a button or a field */
    private fun isLine(node: RawNode) =
        node.visible && node.children.isEmpty() && !node.shownText.isNullOrBlank() && !node.clickable && !node.editable

    /**
     * A line, or a link or an element in a line (<sup>, <span>) with only pieces in it (its text
     * is theirs): Wikipedia's [28] is a link in a <sup>, its [, 28 and ] in a <span>. Also such a
     * line or element scrolled off screen, with nothing in it captured: the rest of a paragraph
     * that runs on past the screen's edge. And a <br> between them.
     */
    private fun isPiece(node: RawNode): Boolean = isLine(node) || isLineBreak(node) ||
        (!node.visible && node.children.isEmpty() && (node.extras[RawNode.CHROME_DISPLAY] == "inline" || !node.shownText.isNullOrBlank())) ||
        (node.visible && (node.clickable || node.extras[RawNode.CHROME_DISPLAY] == "inline") && !node.editable && node.shownText.isNullOrBlank() &&
            node.children.isNotEmpty() && node.children.all(::isPiece))

    /**
     * Joins the [lines] of one element into a block, if they read on from each other ([readsOn]):
     * each line within three quarters of a character of the next (the next column of a bubble, the
     * next row; mokuro sets a column in a smaller font where it's narrower), so paragraphs, a line
     * apart, stay apart. If none knows where its characters are, they stay as they are.
     *
     * Lines the page [placed] one by one (each an inline-block) are where the page put them, as
     * mokuro's reader puts each line of a bubble where it found it in the picture: those are a
     * block by the page's own reckoning, a character and a half apart at most, as a scan's columns
     * can be (お and 来てるな of one bubble, 0.8 characters apart).
     *
     * Chrome may not have loaded where some pieces' characters are by the time the capture stops
     * waiting (a Jitendex example sentence's もっと and べきです。 around its <ruby>, the first time
     * it's on screen): those pieces still join, each with its characters spread over its box
     * ([estimated]), so a word across pieces (果物) isn't cut.
     *
     * A <br>'s line break among them is in the text, but not where the lines are: Chrome puts it
     * anywhere in the element. Without the lines around it, it goes.
     */
    private fun joinLines(lines: List<ScreenBlock>, placed: Boolean = false): List<ScreenBlock> {
        val shown = lines.filter { it.text.isNotBlank() }
        if (shown.size < 2) return shown
        val known = shown.flatMap { it.characters.orEmpty().filterNotNull() }
        if (known.isEmpty()) return shown
        val size = known.map { minOf(it.width, it.height) }.sorted()[known.size / 2]
        val slack = if (placed) size * 3 / 2 else size * 3 / 4
        if (!shown.zipWithNext().all { (a, b) -> readsOn(a.bounds.toBoxF(), b.bounds.toBoxF(), slack) }) return shown
        val text = StringBuilder()
        val joined = mutableListOf<BoxF?>()
        var selection: IntRange? = null
        val rubies = mutableListOf<Ruby>()
        val links = mutableListOf<PageLink>()
        var bounds = shown[0].bounds
        for (piece in lines) {
            if (piece.text.isBlank()) {
                text.append(piece.text)
                piece.text.forEach { _ -> joined += null }
                continue
            }
            val line = if (piece.characters == null && piece.hasJapanese()) estimated(piece, size) else piece
            val first = line.text.first()
            // A space only between two words in Latin script, never inside Japanese
            if (text.isNotEmpty() && text.last().isLetterOrDigit() && first.isLetterOrDigit() &&
                !Japanese.isJapanese(text.last()) && !Japanese.isJapanese(first)
            ) {
                text.append(' ')
                joined += null
            }
            // The first selected: a selection is in one view
            if (selection == null) selection = line.selection?.let { (it.first + text.length)..(it.last + text.length) }
            line.rubies.mapTo(rubies) { it.copy(start = it.start + text.length, end = it.end + text.length) }
            line.links.mapTo(links) { it.copy(start = it.start + text.length, end = it.end + text.length) }
            text.append(line.text)
            joined += line.text.indices.map { line.characters?.getOrNull(it) }
            bounds = bounds.union(line.bounds)
        }
        return listOf(ScreenBlock(text.toString(), bounds, joined, selection = selection, rubies = rubies, links = links, anchor = shown[0].anchor))
    }

    /**
     * Whether [b] reads on from [a], [slack] apart at most: they touch, given the slack (the next
     * piece of a row, the next column of a bubble), or [b] starts the next row, wherever on it, as
     * a wrapped paragraph's does after a <ruby> at the end of a row (a centred one's further left
     * than that ruby): just under [a], starting left of it. Likewise the next column: just left
     * of [a], starting higher up.
     */
    internal fun readsOn(a: BoxF, b: BoxF, slack: Float): Boolean =
        a.outset(slack).intersects(b) ||
            (abs(b.top - a.bottom) <= slack && b.left < a.left) ||
            (abs(a.left - b.right) <= slack && b.top < a.top)

    /**
     * [line] with where its characters would be if it's one line ([size]: a character's, as the
     * others' are): its box shared out along its length, a share for each full-width character
     * (kana, kanji, 。, Ｃ), half one for others (Latin letters, digits, ｶﾅ), a quarter for a space.
     * A line that wraps (its box two lines high) keeps not knowing, as it's unknown where it breaks.
     */
    internal fun estimated(line: ScreenBlock, size: Float): ScreenBlock {
        val box = line.bounds.toBoxF()
        if (minOf(box.width, box.height) >= size * 2) return line
        val shares = line.text.map {
            when {
                it in '\u3000'..'\u30FF' || it in '\uFF01'..'\uFF60' || (Japanese.isJapanese(it) && it !in 'ｦ'..'ﾟ') -> 1f
                it.isWhitespace() -> 0.25f
                else -> 0.5f
            }
        }
        val total = shares.sum().takeIf { it > 0 } ?: return line
        // A column at least two characters long; a short piece is taken as a row's
        val vertical = box.height >= size * 2
        val length = if (vertical) box.height else box.width
        var at = 0f
        val characters = shares.map { share ->
            val from = at
            at += length * share / total
            if (vertical) BoxF(box.left, box.top + from, box.right, box.top + at) else BoxF(box.left + from, box.top, box.left + at, box.bottom)
        }
        return line.copy(characters = characters)
    }

    /**
     * One box per text and place: the first, or the first that knows where its characters are
     * (a web page's link has its text as a description, the text node inside it the positions),
     * with the selection and links of either.
     */
    private fun withoutDuplicates(blocks: List<ScreenBlock>): List<ScreenBlock> {
        val kept = LinkedHashMap<Pair<String, Box>, ScreenBlock>()
        for (block in blocks) {
            val key = block.text to block.bounds
            val other = kept[key]
            if (other == null) kept[key] = block
            else if (other.characters == null && block.characters != null) kept[key] = block.copy(selection = block.selection ?: other.selection, links = block.links.ifEmpty { other.links })
            else if (other.selection == null && block.selection != null) kept[key] = other.copy(selection = block.selection)
        }
        return kept.values.toList()
    }

    /**
     * Drops containers that only repeat the text of a box inside them (a toolbar around its
     * title, a link around its text); of two in the same place, the one without character positions.
     */
    private fun withoutRepeats(blocks: List<ScreenBlock>): List<ScreenBlock> = blocks.filterNot { outer ->
        blocks.any { inner ->
            inner !== outer && inner.text == outer.text && outer.bounds.contains(inner.bounds) &&
                (outer.bounds != inner.bounds || (outer.characters == null && inner.characters != null))
        }
    }

    private const val SYSTEM_UI = "com.android.systemui"

    /** Chrome's roles for what it gives no display: text, a <ruby>'s base and a <br> */
    private val INLINE_ROLES = setOf("staticText", "ruby", "lineBreak")
}
