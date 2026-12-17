package io.github.kvth.hiroi

import android.accessibilityservice.AccessibilityService
import android.app.assist.AssistStructure
import android.graphics.Rect
import android.graphics.RectF
import android.os.Build
import android.os.Bundle
import android.os.Parcelable
import android.os.SystemClock
import android.util.Log
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.EXTRA_DATA_TEXT_CHARACTER_LOCATION_ARG_LENGTH
import android.view.accessibility.AccessibilityNodeInfo.EXTRA_DATA_TEXT_CHARACTER_LOCATION_ARG_START_INDEX
import android.view.accessibility.AccessibilityNodeInfo.EXTRA_DATA_TEXT_CHARACTER_LOCATION_KEY
import android.view.accessibility.AccessibilityWindowInfo
import io.github.kvth.hiroi.japanese.Japanese

/**
 * The text on screen, and what the app it's from showed about where it's from (for cards).
 * [ignored]: where Android's accessibility button is, whose labels aren't the screen's text, and
 * the status and navigation bars, which OCR leaves out.
 * [raw]: the windows and views it was read from, for a saved screen; null from the assistant.
 * [unbuiltPages]: the WebViews shown with nothing of their page in them yet, which the service
 * waits for before the overlay opens (HiroiAccessibilityService.awaitPage); [showsPage]: a web
 * page with its views is shown, which the service reads again until it's the same.
 */
class Capture(
    val blocks: List<TextBlock>,
    val source: ScreenSource = ScreenSource(),
    val ignored: List<Rect> = emptyList(),
    val raw: RawScreen? = null,
    val unbuiltPages: List<AccessibilityNodeInfo> = emptyList(),
    val showsPage: Boolean = false,
)

/**
 * Captures every window's views ([snapshot]) and reads their text ([ScreenTextReader]). Hiroi's
 * own windows count too (its example section), except while the overlay is showing, so the
 * overlay never reads itself.
 */
object AccessibilityCapture {
    /**
     * [typing]: the keyboard was up when the overlay was asked for (or Hiroi hid it for that), so
     * the focused field is being typed in, and the overlay starts on the word its cursor is in.
     * Without it, a focused field's cursor counts for nothing: an editor that keeps the focus
     * while its text is only read (a notes app's, Flutter's after Back closed the keyboard) shows
     * its boxes as any text does.
     */
    fun capture(service: AccessibilityService, typing: Boolean): Capture {
        this.typing = typing
        val (raw, unbuilt, built) = snapshot(service)
        val text = ScreenTextReader.read(raw)
        return Capture(text.blocks.map(ScreenBlock::textBlock), text.source, text.ignored.map(Box::rect), raw, unbuilt, built)
    }

    /**
     * Whether one of [pages] (a capture's [Capture.unbuiltPages]) has its page's views now, or
     * is gone, so the screen is worth reading again. Chrome (and its WebView) builds a page's
     * accessibility tree when first asked for it, and again once it has gone unused a while
     * (AnkiDroid's card, a Jitendex entry left to OCR); asking is what this does.
     */
    fun pageBuilt(pages: List<AccessibilityNodeInfo>): Boolean = pages.any { !it.refresh() || it.childCount > 0 }

    /**
     * The windows on screen and their views, with what reading the text takes from them, and
     * where the characters of visible Japanese text are. An invisible view's children are left
     * out, except in a web page where nothing else shows ([walkChildren]), and the heading before
     * what shows of one ([headingAbove]). With them, the WebViews still without their page's views
     * ([Walked.unbuiltPage]), except one under a page shown full screen, and whether a page with
     * its views is shown.
     */
    private fun snapshot(service: AccessibilityService): Triple<RawScreen, List<AccessibilityNodeInfo>, Boolean> {
        val windows = mutableListOf<Pair<AccessibilityWindowInfo, Walked>>()
        val walking = SystemClock.uptimeMillis()
        visited = 0
        for (window in service.windows) {
            val root = window.root ?: continue
            if (root.packageName == service.packageName && LookupActivity.showing) continue
            windows += window to walk(root)
        }
        Log.d(TAG, "Captured ${windows.sumOf { (_, root) -> root.all().size }} of $visited views in ${SystemClock.uptimeMillis() - walking} ms")
        val searching = SystemClock.uptimeMillis()
        val pages = windows.flatMap { (_, root) -> root.all() }.filter { it.node.className == ScreenSourceCollector.WEB_VIEW && it.node.visible && it.children.isNotEmpty() }
        val asked = pages.sumOf(::headingAbove)
        if (asked > 0) Log.d(TAG, "Looked at $asked views for the heading above the page in ${SystemClock.uptimeMillis() - searching} ms")
        val withText = windows.flatMap { (_, root) -> root.all() }.filter { it.node.visible && !it.node.text.isNullOrBlank() }
        for (view in withText) view.characters = characterBounds(view.info, view.node.text!!)
        // Chrome (and its WebView) loads where a page's characters are on the first request, and
        // answers that with the whole node's bounds for each one: ask those again once it has them.
        val started = SystemClock.uptimeMillis()
        var waiting = withText.filter { ScreenTextReader.placeholder(it.characters) }
        while (waiting.isNotEmpty() && SystemClock.uptimeMillis() - started < LOAD_TIMEOUT_MS) {
            Thread.sleep(LOAD_POLL_MS)
            for (view in waiting) view.characters = characterBounds(view.info, view.node.text!!)
            waiting = waiting.filter { ScreenTextReader.placeholder(it.characters) }
        }
        if (waiting.isNotEmpty()) Log.d(TAG, "${waiting.size} boxes without character positions after ${LOAD_TIMEOUT_MS} ms")
        for (view in waiting) view.characters = null
        val label = service.serviceInfo?.resolveInfo?.loadLabel(service.packageManager)?.toString()
        val raw = RawScreen(
            windows.map { (window, root) ->
                RawWindow(window.type, window.isActive, window.title?.toString(), root.info.packageName?.toString(), Rect().also(window::getBoundsInScreen).box(), root.raw())
            },
            label,
        )
        // A WebView showing a page full screen (mokuro's reader) shows it in a view of its own, over
        // the WebView in the app's layout, which stays there without the page's views
        val unbuilt = windows.flatMap { (_, root) -> root.all().filter(Walked::unbuiltPage) }
            .filter { page -> pages.none { it.node.box.contains(page.node.box) } }
        return Triple(raw, unbuilt.map(Walked::info), pages.isNotEmpty())
    }

    /**
     * A view captured, with its children ([node] has none yet) and where its characters are;
     * [index]: its place among its parent's views
     */
    private class Walked(val info: AccessibilityNodeInfo, val node: RawNode, var children: List<Walked>, val index: Int = 0) {
        var characters: List<BoxF?>? = null

        fun all(): List<Walked> = listOf(this) + children.flatMap { it.all() }

        /** Whether it shows, or has what shows in it (RawNode) */
        fun shows() = node.visible || children.isNotEmpty()

        /** A WebView shown, with nothing of its page in it yet */
        fun unbuiltPage() = node.className == ScreenSourceCollector.WEB_VIEW && node.visible && !node.box.isEmpty && children.isEmpty()

        fun raw(): RawNode = node.copy(characters = characters, children = children.map { it.raw() })
    }

    /** [info] and what's in it; [web]: it's in a web page; [index]: its place among its parent's views */
    private fun walk(info: AccessibilityNodeInfo, web: Boolean = false, index: Int = 0): Walked {
        val node = rawNode(info)
        visited++
        val inWeb = web || node.className == ScreenSourceCollector.WEB_VIEW
        val children = if (!node.visible) emptyList() else walkChildren(info, inWeb)
        return Walked(info, node, children, index)
    }

    /** [info] as captured, without its children */
    private fun rawNode(info: AccessibilityNodeInfo): RawNode {
        val bounds = Rect()
        info.getBoundsInScreen(bounds)
        return RawNode(
            className = info.className?.toString(),
            viewId = info.viewIdResourceName,
            text = info.text?.toString(),
            description = info.contentDescription?.toString(),
            state = info.stateDescription?.toString(),
            box = bounds.box(),
            visible = info.isVisibleToUser,
            editable = info.isEditable,
            clickable = info.isClickable,
            hint = info.isShowingHintText,
            selection = selection(info),
            cursor = if (typing) cursor(info) else null,
            extras = extras(info.extras),
        )
    }

    /**
     * The views in [info]. In a web page, what's in an element can show outside it (RawNode): if
     * none of them is visible, what shows in those that aren't, and in theirs if none of those
     * is. Not when one is, so the rest of a page scrolled off screen (its header, its footer)
     * isn't walked through.
     */
    private fun walkChildren(info: AccessibilityNodeInfo, web: Boolean): List<Walked> {
        val children = (0 until info.childCount).mapNotNull { i -> info.getChild(i)?.let { walk(it, web, i) } }
        if (!web || children.isEmpty() || children.any { it.node.visible }) return children
        return children.map { Walked(it.info, it.node, walkChildren(it.info, web = true), it.index) }.filter { it.children.isNotEmpty() }
    }

    /**
     * Puts the last heading of a web [page] before what of it shows into the tree, if that's
     * scrolled off screen, so the text at the top knows the section it's in (RawNode.headingId):
     * looked for from the first view that shows up to the page, among the elements before it that
     * don't show, the nearest first, and only in those that can have headings in them (not
     * paragraphs, lists, links…), asking for [MAX_HEADING_SEARCH] views at most. Nothing if a
     * heading shows at the top. How many views it asked for.
     */
    private fun headingAbove(page: Walked): Int {
        val path = generateSequence(page) { it.children.firstOrNull(Walked::shows) }.toList()
        if (path.any { it.node.isHeading }) return 0
        val budget = intArrayOf(MAX_HEADING_SEARCH)
        for (depth in path.lastIndex downTo 1) {
            val parent = path[depth - 1]
            val next = path[depth]
            for (i in next.index - 1 downTo 0) {
                if (budget[0]-- <= 0) return MAX_HEADING_SEARCH
                val sibling = parent.info.getChild(i) ?: continue
                val heading = lastHeading(sibling, budget) ?: continue
                // In the view it's in, which takes the place of the view captured there, if one was
                val holder = if (heading.info == sibling) Walked(sibling, heading.node, heading.children, i) else Walked(sibling, rawNode(sibling), listOf(heading), i)
                val kept = parent.children.indexOfFirst { it.index == i }
                parent.children = parent.children.toMutableList().apply { if (kept >= 0) set(kept, holder) else add(indexOf(next), holder) }
                return MAX_HEADING_SEARCH - budget[0]
            }
        }
        return MAX_HEADING_SEARCH - budget[0]
    }

    /** The last heading in [info], or [info] if it's one, with all that's in it (its text, the element with its id); null if there's none */
    private fun lastHeading(info: AccessibilityNodeInfo, budget: IntArray): Walked? {
        val node = rawNode(info)
        if (node.isHeading) return Walked(info, node, whole(info, budget))
        if (node.extras[RawNode.CHROME_ROLE] !in HEADING_CONTAINERS) return null
        for (i in info.childCount - 1 downTo 0) {
            if (budget[0]-- <= 0) return null
            val child = info.getChild(i) ?: continue
            lastHeading(child, budget)?.let { return it }
        }
        return null
    }

    /** All that's in [info], as far as [budget] goes */
    private fun whole(info: AccessibilityNodeInfo, budget: IntArray): List<Walked> = (0 until info.childCount).mapNotNull { i ->
        if (budget[0]-- <= 0) null else info.getChild(i)?.let { Walked(it, rawNode(it), whole(it, budget), i) }
    }

    /** The characters of [info]'s text selected, whichever way they were (not a cursor's place, nor none's -1) */
    private fun selection(info: AccessibilityNodeInfo): IntRange? {
        val start = minOf(info.textSelectionStart, info.textSelectionEnd)
        val end = maxOf(info.textSelectionStart, info.textSelectionEnd)
        return (start until end).takeIf { start >= 0 && end > start && end <= (info.text?.length ?: 0) }
    }

    /**
     * Where the cursor is in [info]'s text, if it's the field typed in (focused and editable)
     * with text of its own (not its hint) and nothing selected: the overlay starts on the word there
     */
    private fun cursor(info: AccessibilityNodeInfo): Int? {
        if (!info.isEditable || !info.isFocused || info.isShowingHintText) return null
        val start = info.textSelectionStart
        return start.takeIf { it >= 0 && it == info.textSelectionEnd && it <= (info.text?.length ?: 0) }
    }

    /**
     * What else the app put in [extras] that can be told as text (Chrome: each element's role, a
     * <ruby>'s reading), not what's asked for later (where the characters are), nor what's empty
     * or the same for every page (the HTML elements Chrome can move between).
     */
    private fun extras(extras: Bundle): Map<String, String> = extras.keySet().mapNotNull { key ->
        @Suppress("DEPRECATION")
        when (val value = extras.get(key)) {
            is CharSequence, is Boolean, is Number -> value.toString().takeIf { it.isNotEmpty() && key != CHROME_ELEMENTS }?.let { key to it }
            else -> null
        }
    }.toMap()

    private const val CHROME_ELEMENTS = "ACTION_ARGUMENT_HTML_ELEMENT_STRING_VALUES"

    /**
     * Where each character of [text] is on screen, so a tap on a box can look up the word under it
     * (CharacterLocator). Asked for now, while the app is visible: once the overlay covers it,
     * Android no longer lets the service query its window. Only for Japanese text, to keep the
     * capture quick; null if the app doesn't report positions.
     *
     * Apps built on AndroidX's accessibility classes, Chrome and its WebView among them, offer
     * them under AndroidX's names for the same request ([COMPAT_KEYS]), the framework's apps
     * under the framework's.
     */
    private fun characterBounds(node: AccessibilityNodeInfo, text: String): List<BoxF?>? {
        val keys = listOf(FRAMEWORK_KEYS, COMPAT_KEYS).firstOrNull { it.key in node.availableExtraData } ?: return null
        if (text.none(Japanese::isJapanese)) return null
        val args = Bundle().apply {
            putInt(keys.start, 0)
            putInt(keys.length, minOf(text.length, MAX_CHARACTERS))
        }
        if (!node.refreshWithExtraData(keys.key, args)) return null
        val array: Array<out Parcelable?>? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            node.extras.getParcelableArray(keys.key, RectF::class.java)
        } else {
            @Suppress("DEPRECATION")
            node.extras.getParcelableArray(keys.key)
        }
        return array?.map { (it as? RectF)?.boxF() }
    }

    /** The extra data request for character positions: its key, and its arguments' */
    private class LocationKeys(val key: String, val start: String, val length: String)

    private val FRAMEWORK_KEYS = LocationKeys(
        EXTRA_DATA_TEXT_CHARACTER_LOCATION_KEY, EXTRA_DATA_TEXT_CHARACTER_LOCATION_ARG_START_INDEX, EXTRA_DATA_TEXT_CHARACTER_LOCATION_ARG_LENGTH,
    )

    /** AccessibilityNodeInfoCompat's names */
    private val COMPAT_KEYS = LocationKeys(
        "android.core.view.accessibility.extra.DATA_TEXT_CHARACTER_LOCATION_KEY",
        "android.core.view.accessibility.extra.DATA_TEXT_CHARACTER_LOCATION_ARG_START_INDEX",
        "android.core.view.accessibility.extra.DATA_TEXT_CHARACTER_LOCATION_ARG_LENGTH",
    )

    private const val TAG = "HiroiCapture"

    /** The views [walk] looked at in this capture, for the log */
    private var visited = 0

    /** Whether the field focused in this capture is being typed in ([capture]) */
    private var typing = false

    private const val MAX_CHARACTERS = 5000

    /** How many views [AccessibilityCapture.headingAbove] asks for at most */
    private const val MAX_HEADING_SEARCH = 300

    /** Chrome's roles of the elements a heading can be in: <div>, <section>, <article>, <main>… */
    private val HEADING_CONTAINERS = setOf("genericContainer", "section", "sectionWithoutName", "region", "article", "main", "group", "document")
    private const val LOAD_POLL_MS = 50L
    private const val LOAD_TIMEOUT_MS = 600L
}

/**
 * Fallback when the accessibility service is off: the view tree the system hands to the assistant.
 * Only covers the foreground app (no status bar or notifications) and ignores view transforms.
 */
object AssistStructureCapture {
    fun capture(structure: AssistStructure): Capture {
        val out = mutableListOf<TextBlock>()
        val source = ScreenSourceCollector()
        var windowTitle: String? = null
        for (i in 0 until structure.windowNodeCount) {
            val window = structure.getWindowNodeAt(i)
            windowTitle = windowTitle ?: window.title?.toString()
            collect(window.rootViewNode, window.left, window.top, out, source, false)
        }
        return Capture(out, source.result(windowTitle))
    }

    /**
     * [originX]/[originY] is where the parent's content (after its scroll offset) starts on
     * screen; a WebView's page is placed as it's scrolled already.
     */
    private fun collect(node: AssistStructure.ViewNode, originX: Int, originY: Int, out: MutableList<TextBlock>, source: ScreenSourceCollector, inToolbar: Boolean) {
        if (node.visibility != View.VISIBLE) return
        val x = originX + node.left
        val y = originY + node.top
        val bounds = Rect(x, y, x + node.width, y + node.height)
        val ownText = node.text?.toString()?.takeIf { it.isNotBlank() }
        val text = ownText ?: node.contentDescription?.toString()
        if (!text.isNullOrBlank()) {
            // What's selected in it, or the cursor in the field typed in, as the accessibility service has them
            val start = minOf(node.textSelectionStart, node.textSelectionEnd)
            val end = maxOf(node.textSelectionStart, node.textSelectionEnd)
            val known = ownText != null && start >= 0 && end <= ownText.length
            val selection = (start until end).takeIf { known && end > start }
            val cursor = start.takeIf { known && end == start && node.isFocused && node.inputType != 0 }
            out += TextBlock(text, bounds, selection = selection, cursor = cursor)
        }
        val view = SourceNode(
            node.className, node.idEntry, node.text?.toString(), node.contentDescription?.toString(), null, bounds.box(), editable = node.inputType != 0,
        )
        val toolbar = inToolbar || source.toolbar(view)
        source.visit(view, toolbar)
        // A WebView's page is where it's shown already: Chromium places its nodes in the view as
        // scrolled (AnkiDroid's card scrolled by 2006 has its text there, not 2006 higher up)
        val web = node.className == ScreenSourceCollector.WEB_VIEW
        for (i in 0 until node.childCount) {
            collect(node.getChildAt(i), x - if (web) 0 else node.scrollX, y - if (web) 0 else node.scrollY, out, source, toolbar)
        }
    }
}

fun Rect.box() = Box(left, top, right, bottom)

fun Box.rect() = Rect(left, top, right, bottom)

fun RectF.boxF() = BoxF(left, top, right, bottom)

fun BoxF.rectF() = RectF(left, top, right, bottom)

/** A box corrected by hand as it was read, with the text it was corrected to ([ScreenBlock.edited]) */
fun TextBlock.screenBlock(): ScreenBlock = original?.takeIf { parts.isEmpty() }?.let { it.screenBlock().copy(edited = text) }
    ?: ScreenBlock(text, bounds.box(), characters?.map { it?.boxF() }, textOffset, ocr, selection, rubies, cursor, look, links, anchor, area = area?.box())

fun ScreenBlock.textBlock(): TextBlock =
    TextBlock(text, bounds.rect(), characters?.map { it?.rectF() }, textOffset, ocr, selection, rubies, cursor, look = look, links = links, anchor = anchor, area = area?.rect())
        .let { block -> edited?.let(block::editedTo) ?: block }
