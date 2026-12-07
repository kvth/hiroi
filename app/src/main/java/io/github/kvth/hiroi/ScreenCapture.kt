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
 * [unbuiltPages]: the WebViews shown with nothing of their page in them yet when the capture
 * stopped waiting for them, which the overlay reads again once they have it (LookupActivity).
 */
class Capture(
    val blocks: List<TextBlock>,
    val source: ScreenSource = ScreenSource(),
    val ignored: List<Rect> = emptyList(),
    val raw: RawScreen? = null,
    val unbuiltPages: List<AccessibilityNodeInfo> = emptyList(),
)

/**
 * Captures every window's views ([snapshot]) and reads their text ([ScreenTextReader]). Hiroi's
 * own windows count too (its example section), except while the overlay is showing, so the
 * overlay never reads itself.
 */
object AccessibilityCapture {
    fun capture(service: AccessibilityService): Capture {
        val (raw, unbuilt) = snapshot(service)
        val text = ScreenTextReader.read(raw)
        return Capture(text.blocks.map(ScreenBlock::textBlock), text.source, text.ignored.map(Box::rect), raw, unbuilt)
    }

    /**
     * Whether one of [pages] (a capture's [Capture.unbuiltPages]) has its page's views now; null
     * while Android doesn't let the service read its window (the overlay covers it). Blocks.
     */
    fun pageBuilt(pages: List<AccessibilityNodeInfo>): Boolean? {
        var reached = false
        for (page in pages) {
            if (!page.refresh()) continue
            reached = true
            if (page.childCount > 0) return true
        }
        return if (reached) false else null
    }

    /**
     * The windows on screen and their views, with what reading the text takes from them, and
     * where the characters of visible Japanese text are. An invisible view's children are left
     * out, except in a web page where nothing else shows ([walkChildren]). With them, the
     * WebViews still without their page's views ([waitForPages]).
     */
    private fun snapshot(service: AccessibilityService): Pair<RawScreen, List<AccessibilityNodeInfo>> {
        val windows = mutableListOf<Pair<AccessibilityWindowInfo, Walked>>()
        val walking = SystemClock.uptimeMillis()
        visited = 0
        for (window in service.windows) {
            val root = window.root ?: continue
            if (root.packageName == service.packageName && LookupActivity.showing) continue
            windows += window to walk(root)
        }
        Log.d(TAG, "Captured ${windows.sumOf { (_, root) -> root.all().size }} of $visited views in ${SystemClock.uptimeMillis() - walking} ms")
        waitForPages(windows)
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
        return raw to windows.flatMap { (_, root) -> root.all().filter(Walked::unbuiltPage).map(Walked::info) }
    }

    /**
     * A WebView's page has no views in it until Chrome has built the page's accessibility tree,
     * which it does when first asked for it, and again once it has gone unused a while (AnkiDroid's
     * card, a Jitendex entry left to OCR): the [windows] with such a WebView are walked again once
     * it has its views, for as long as the characters' positions are waited for. One that takes
     * longer is read again with the overlay open.
     */
    private fun waitForPages(windows: MutableList<Pair<AccessibilityWindowInfo, Walked>>) {
        val started = SystemClock.uptimeMillis()
        var waiting = windows.indices.filter { i -> windows[i].second.all().any(Walked::unbuiltPage) }
        while (waiting.isNotEmpty() && SystemClock.uptimeMillis() - started < LOAD_TIMEOUT_MS) {
            Thread.sleep(LOAD_POLL_MS)
            for (i in waiting) {
                val (window, root) = windows[i]
                if (root.all().filter(Walked::unbuiltPage).none { it.info.refresh() && it.info.childCount > 0 }) continue
                windows[i] = window to walk(window.root ?: continue)
            }
            waiting = waiting.filter { i -> windows[i].second.all().any(Walked::unbuiltPage) }
        }
        if (waiting.isNotEmpty()) Log.d(TAG, "WebView without its page's views after ${LOAD_TIMEOUT_MS} ms")
    }

    /** A view captured, with its children ([node] has none yet) and where its characters are */
    private class Walked(val info: AccessibilityNodeInfo, val node: RawNode, val children: List<Walked>) {
        var characters: List<BoxF?>? = null

        fun all(): List<Walked> = listOf(this) + children.flatMap { it.all() }

        /** A WebView shown, with nothing of its page in it yet */
        fun unbuiltPage() = node.className == ScreenSourceCollector.WEB_VIEW && node.visible && !node.box.isEmpty && children.isEmpty()

        fun raw(): RawNode = node.copy(characters = characters, children = children.map { it.raw() })
    }

    /** [info] and what's in it; [web]: it's in a web page */
    private fun walk(info: AccessibilityNodeInfo, web: Boolean = false): Walked {
        val bounds = Rect()
        info.getBoundsInScreen(bounds)
        val node = RawNode(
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
            cursor = cursor(info),
            extras = extras(info.extras),
        )
        visited++
        val inWeb = web || node.className == ScreenSourceCollector.WEB_VIEW
        val children = if (!node.visible) emptyList() else walkChildren(info, inWeb)
        return Walked(info, node, children)
    }

    /**
     * The views in [info]. In a web page, what's in an element can show outside it (RawNode): if
     * none of them is visible, what shows in those that aren't, and in theirs if none of those
     * is. Not when one is, so the rest of a page scrolled off screen (its header, its footer)
     * isn't walked through.
     */
    private fun walkChildren(info: AccessibilityNodeInfo, web: Boolean): List<Walked> {
        val children = (0 until info.childCount).mapNotNull { i -> info.getChild(i)?.let { walk(it, web) } }
        if (!web || children.isEmpty() || children.any { it.node.visible }) return children
        return children.map { Walked(it.info, it.node, walkChildren(it.info, web = true)) }.filter { it.children.isNotEmpty() }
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

    private const val MAX_CHARACTERS = 5000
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

fun TextBlock.screenBlock() = ScreenBlock(text, bounds.box(), characters?.map { it?.boxF() }, textOffset, ocr, selection, rubies, cursor)

fun ScreenBlock.textBlock() = TextBlock(text, bounds.rect(), characters?.map { it?.rectF() }, textOffset, ocr, selection, rubies, cursor)
