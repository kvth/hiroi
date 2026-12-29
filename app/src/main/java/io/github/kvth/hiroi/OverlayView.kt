package io.github.kvth.hiroi

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.DashPathEffect
import android.graphics.Insets
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PointF
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Typeface
import android.util.TypedValue
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.VelocityTracker
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.OverScroller
import io.github.kvth.hiroi.marks.MarkSettings
import io.github.kvth.hiroi.marks.MarkStyle
import io.github.kvth.hiroi.translation.ScreenTranslation
import java.util.IdentityHashMap
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin

/** Shows every captured text block as [boxStyle] says, on the screen dimmed if [dim] says; reports which block was tapped, and areas marked. */
@SuppressLint("ViewConstructor")
class OverlayView(
    context: Context,
    blocks: List<TextBlock>,
    /** The tapped block and the tap's screen coordinates */
    private val onBlockTap: (TextBlock, Int, Int) -> Unit,
    /** A tap outside every box, with its screen coordinates */
    private val onEmptyTap: (Int, Int) -> Unit,
    /** A finger dragged to the edge of the screen, or two swiped over it, to turn or scroll the page in the app below */
    private val onSwipe: (AppMove) -> Unit = {},
    /**
     * A box held (a long press on it), for its translation over it, or its text again; again,
     * to let it go, when the finger goes on to mark an area
     */
    private val onBlockHold: (TextBlock) -> Unit = {},
    /** An area marked by hand (in screen coordinates), for OCR to read */
    private val onArea: (Rect) -> Unit = {},
    /** Two taps outside the boxes, which zoom the frozen screen: the first wasn't meant as a tap of its own */
    private val onDoubleTap: () -> Unit = {},
    /** A finger that came down on a box sliding over the boxes: the box it's over (the last one, between them) and its screen coordinates */
    private val onSlide: (TextBlock, Int, Int) -> Unit = { _, _, _ -> },
    /** That finger lifted */
    private val onSlideEnd: () -> Unit = {},
    /**
     * A [handles] handle dragged: the start's or the end's, and the screen point it points at,
     * moved with the finger from where it took it
     */
    private val onHandle: (start: Boolean, x: Int, y: Int) -> Unit = { _, _, _ -> },
    /** That handle let go */
    private val onHandleEnd: () -> Unit = {},
) : View(context) {

    var blocks: List<TextBlock> = blocks
        set(value) {
            field = value
            drawn = drawOrder(value)
            recognized.clear()
            translated.clear()
            lineShapes.clear()
            selected = null
        }

    /** [blocks] in the order they're drawn: the app's descriptions of pictures under the text in them */
    private var drawn = drawOrder(blocks)

    private fun drawOrder(blocks: List<TextBlock>) = blocks.sortedBy { !it.description }

    /**
     * Shows [all] boxes (the app's OCR checked, OCR's added) without losing the selection, if it's
     * still there, nor the boxes joined or corrected by hand whose boxes as read all still are.
     */
    fun showBlocks(all: List<TextBlock>) {
        val keep = selected
        var shown = all
        for (made in blocks) {
            if (!made.byHand()) continue
            val sources = made.sources()
            if (!sources.all { it in shown }) continue
            val at = shown.indexOf(sources.first())
            shown = shown.toMutableList().apply { set(at, made); removeAll { it !== made && it in sources } }
        }
        blocks = shown
        selected = keep?.takeIf { it in shown }
    }

    /**
     * [old] replaced by [new] (its text corrected, or the correction undone), keeping the
     * selection if it's still there: where [old] was, the boxes it takes in again gone, those of
     * [old]'s it leaves out on their own.
     */
    fun replace(old: TextBlock, new: TextBlock) {
        val keep = selected
        val covered = new.sources()
        blocks = blocks.toMutableList().apply {
            val at = indexOfFirst { it === old }
            if (at >= 0) set(at, new) else add(new)
            removeAll { it !== new && it.sources().all { source -> source in covered } }
            addAll(indexOfFirst { it === new } + 1, old.captured().filter { part -> part.sources().none { it in covered } })
        }
        selected = keep?.takeIf { it in blocks }
    }

    /** [first] and [second] replaced by [joined] ([TextBlock.joinedWith]), where [first] was, and it selected */
    fun join(first: TextBlock, second: TextBlock, joined: TextBlock) {
        blocks = blocks.toMutableList().apply {
            set(indexOf(first), joined)
            remove(second)
        }
        selected = joined
    }

    /** The looked-up word's characters on screen, one rectangle per line (column of [vertical] text) */
    class Highlight(val lines: List<RectF>, val vertical: Boolean)

    var highlight: Highlight? = null
        set(value) {
            field = value
            invalidate()
        }

    /**
     * While OCR reads the screen: the pictures it reads (in screen coordinates), and the lines it
     * has found ([found]), outlined faintly until they're read; null when it's done. The round
     * button's ring says it's reading, so nothing moves over the screen.
     */
    var sweep: List<Rect>? = null
        set(value) {
            field = value
            if (value == null) found = emptyList()
            invalidate()
        }
    var found: List<Rect> = emptyList()
        set(value) {
            field = value
            invalidate()
        }
    // As OCR's boxes are outlined, fainter
    private val foundOutline = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1f * resources.displayMetrics.density
        color = 0x404A90FF
        pathEffect = DashPathEffect(floatArrayOf(4 * resources.displayMetrics.density, 4 * resources.displayMetrics.density), 0f)
    }

    /** The lines OCR has found and not read yet, outlined faintly ([sweep]) */
    private fun drawSweep(canvas: Canvas) {
        if (sweep == null) return
        val radius = 4 * dp
        for (line in found) {
            rect.set(line)
            rect.toView()
            rect.inset(-2 * dp, -2 * dp)
            canvas.drawRoundRect(rect, radius, radius, foundOutline)
        }
    }

    /** Whether the [highlight] has a handle at either end, which a finger drags to choose what's selected ([onHandle]) */
    var handles = false
        set(value) {
            if (value == field) return
            field = value
            invalidate()
        }

    /** Called when what's drawn moves on the screen (zoomed, moved zoomed in, two fingers swiping), for what's placed over it */
    var onMoved: () -> Unit = {}

    var selected: TextBlock? = null
        set(value) {
            field = value
            invalidate()
        }

    /** A word marked in its rule's [color] (from Anki, see marks/), one rectangle per line (column of [vertical] text), in [block]. */
    class Mark(val lines: List<RectF>, val color: Int, val block: TextBlock, val vertical: Boolean)

    var marks: List<Mark> = emptyList()
        set(value) {
            field = value
            invalidate()
        }

    /** Which boxes show their [marks] ([MarkSettings.onScreen]); the [selected] one does unless none do */
    var marksOnScreen = MarkSettings.ON_SCREEN_ALL
        set(value) {
            field = value
            invalidate()
        }

    /** How the boxes show on the screen ([LookupActivity.KEY_BOXES]); the [selected] one always does, filled */
    var boxStyle = BoxStyle.OUTLINE
        set(value) {
            field = value
            invalidate()
        }

    /** How the boxes show: [FILLED] and outlined, [OUTLINE]d only, or [HIDDEN] but the one tapped, with OCR's text drawn only over that */
    enum class BoxStyle(val key: String) {
        FILLED("filled"), OUTLINE("outline"), HIDDEN("hidden");

        companion object {
            fun of(key: String?) = entries.firstOrNull { it.key == key } ?: OUTLINE
        }
    }

    /** How much hidden boxes' outlines show while they flash ([flashBoxes]): 1 all, 0 not at all */
    private var flash = 0f
    private var flashAnimation: ValueAnimator? = null

    /** With [BoxStyle.HIDDEN], shows where the boxes are for a moment, then fades them out */
    fun flashBoxes() {
        flashAnimation?.cancel()
        flash = 0f
        if (boxStyle != BoxStyle.HIDDEN || blocks.isEmpty()) return
        flash = 1f
        flashAnimation = ValueAnimator.ofFloat(1f, 0f).apply {
            startDelay = FLASH_SHOWN_MS
            duration = FLASH_FADE_MS
            addUpdateListener {
                flash = it.animatedValue as Float
                invalidate()
            }
            start()
        }
        invalidate()
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        (parent as? ViewGroup)?.overlay?.add(edgeTab)
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        edgeTab.setBounds(0, 0, w, h)
    }

    override fun onDetachedFromWindow() {
        super.onDetachedFromWindow()
        edgeTab.hide()
        (parent as? ViewGroup)?.overlay?.remove(edgeTab)
        flashAnimation?.cancel()
        stopFling()
    }

    /**
     * The screen as it was when Hiroi was triggered, shown instead of the live one so that what
     * the boxes are about stays (a toast or notification that times out, a video, an animation).
     * Null shows the live screen.
     */
    var frozen: Bitmap? = null
        set(value) {
            // Another screen isn't zoomed in where this one was
            if (value !== field) {
                zoomAnimation?.cancel()
                stopFling()
                setZoom(1f, 0f, 0f)
                // OCR's text was taken out of the other's picture
                recognized.clear()
                frozenPixels = null
            }
            field = value
            invalidate()
        }

    /** A bigger copy of the [frozen] picture (one opened in Hiroi), drawn instead while it's zoomed in */
    var detail: PictureDetail? = null
        set(value) {
            field = value
            invalidate()
        }

    /** The colour over the screen, OCR's text and translations ([DIM]), so the boxes stand out; 0 for none */
    var dim: Int = DIM
        set(value) {
            if (value == field) return
            field = value
            // OCR's text and translations are laid out in their colours dimmed
            recognized.clear()
            invalidate()
        }

    /**
     * The frozen screen pinched bigger: drawn [zoomScale] times as big, moved by [zoomX] and
     * [zoomY], with its boxes; Hiroi's own picture, so neither the app nor OCR need do anything.
     */
    private var zoomScale = 1f
    private var zoomX = 0f
    private var zoomY = 0f

    /**
     * How far up the frozen screen is moved, with its boxes, so the box tapped shows above the
     * sheet over the bottom of the screen (the room under it is empty); 0 where it is. The view
     * draws everything [shownY] down; not while a finger peeks ([unveiled]), the sheet hidden then.
     */
    var lift = 0f
        set(value) {
            if (value == field) return
            field = value
            invalidate()
            onMoved()
        }
    private val shownY get() = zoomY - if (unveiled) 0f else lift

    /** How far up one finger dragged outside the boxes can move the screen, while the sheet is open; 0: it can't */
    var maxLift = 0f

    /** [screen] (in screen coordinates) where the overlay shows it, zoomed in or not */
    fun shown(screen: Rect): Rect {
        getLocationOnScreen(screenOffset)
        rect.set(screen)
        rect.toView()
        rect.offset(screenOffset[0].toFloat(), screenOffset[1].toFloat())
        return Rect().also(rect::round)
    }

    /** The system bars, which stay live: the system draws them over the overlay anyway. */
    var liveBars: Insets = Insets.NONE
        set(value) {
            field = value
            edgeTab.bars = value
            invalidate()
        }

    /**
     * A replayed screen compared with when it was saved: where its saved boxes are that aren't
     * there now ([gone], dashed red), and boxes that are new or read differently, in their colour.
     */
    var gone: List<Rect> = emptyList()
        set(value) {
            field = value
            invalidate()
        }

    var flagged: Map<TextBlock, Int> = emptyMap()
        set(value) {
            field = value
            invalidate()
        }

    /**
     * Furigana: [reading] over a word's kanji, which are [lines] (a rectangle per line); with
     * [vertical] text, on their right, top to bottom.
     */
    class Reading(val lines: List<RectF>, val reading: String, val vertical: Boolean)

    var readings: List<Reading> = emptyList()
        set(value) {
            field = value
            invalidate()
        }

    /** A word (a rectangle per line), bracketed on its own: under it, or left of [vertical] text */
    class Word(val lines: List<RectF>, val vertical: Boolean)

    var words: List<Word> = emptyList()
        set(value) {
            field = value
            invalidate()
        }

    /**
     * The boxes translated, as Google Lens does it: each box's text (by its text) translated,
     * drawn over it ([TranslatedText]), the box tapped's too. Marks, furigana and words underlined
     * don't show under translations. Null: the screen as it is.
     */
    var translations: Map<String, String>? = null
        set(value) {
            field = value
            translated.clear()
            invalidate()
        }

    /** The texts of boxes held for their translation that isn't back yet: blanked, with dots, until it is */
    var pending: Set<String> = emptySet()
        set(value) {
            if (value == field) return
            field = value
            invalidate()
        }

    /**
     * Boxes are being joined onto the one [selected] (Join, in its row): the others outlined
     * solid with a + at their corner, shown even with the box style hidden, for a tap to join one.
     */
    var joining = false
        set(value) {
            field = value
            invalidate()
        }

    /** The frozen screen with pixels that can be read (the screenshot's can't), for the colours of the app's text under translations */
    var translationScreen: Bitmap? = null
        set(value) {
            field = value
            translated.clear()
            invalidate()
        }

    /** How marks look: a background of [opacity] percent, or an underline. */
    var markStyle = MarkStyle()
        set(value) {
            field = value
            invalidate()
        }

    private val dp = resources.displayMetrics.density
    private val screenOffset = IntArray(2)
    private val rect = RectF()
    private val characterRect = RectF()

    // Faint, so the text and the marks on it show as they are
    private val outline = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1f * dp
        color = 0x664A90FF
    }
    private val ocrOutline = Paint(outline).apply { pathEffect = DashPathEffect(floatArrayOf(6 * dp, 4 * dp), 0f) }
    // A box whose text was corrected by hand
    private val editedOutline = Paint(outline).apply { color = EDITED }
    private val editedOcrOutline = Paint(ocrOutline).apply { color = EDITED }
    // A box read from an area marked by hand
    private val areaOutline = Paint(ocrOutline).apply { color = AREA }
    // What the app says of a picture ([TextBlock.description]), not text drawn there: dotted, with a badge ([drawDescriptionBadge])
    private val descriptionOutline = Paint(outline).apply {
        strokeWidth = 2 * dp
        strokeCap = Paint.Cap.ROUND
        color = DESCRIPTION
        pathEffect = DashPathEffect(floatArrayOf(0.1f, 6 * dp), 0f)
    }
    private val descriptionBadge = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = DESCRIPTION }
    private val descriptionBadgeText = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.WHITE
        textAlign = Paint.Align.CENTER
        textSize = 10 * dp
        typeface = Typeface.DEFAULT_BOLD
    }
    // The area being marked
    private val markFill = Paint().apply { color = AREA and 0x00FFFFFF or 0x22000000 }
    private val markOutline = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 2 * dp
        color = AREA or 0xFF000000.toInt()
        pathEffect = DashPathEffect(floatArrayOf(8 * dp, 6 * dp), 0f)
    }
    private val fill = Paint().apply { color = 0x1A4A90FF }
    // The box tapped: outlined, not filled, which would cover the marks' backgrounds; thicker under its translation
    private val selectedOutline = Paint(outline).apply {
        strokeWidth = 2 * dp
        color = 0xFF4A90FF.toInt()
    }
    private val translatedOutline = Paint(selectedOutline).apply { strokeWidth = 3 * dp }
    // While joining, the boxes a tap would join, and their + ([drawJoinable])
    private val joinableOutline = Paint(outline).apply {
        strokeWidth = 2 * dp
        color = 0xFF4A90FF.toInt()
    }
    private val joinableBadge = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFF4A90FF.toInt() }
    private val joinablePlus = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 2 * dp
        strokeCap = Paint.Cap.ROUND
        color = Color.WHITE
    }
    // A box whose translation isn't back yet: blanked, with three dots
    private val pendingDot = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFF8A8C96.toInt() }
    private val ocrBackground = Paint().apply { color = 0xEEFFFFFF.toInt() }
    private val ocrText = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = 0xFF1A1A1A.toInt()
        textAlign = Paint.Align.CENTER
    }
    // OCR's text in its own colours ([RecognizedText]), each box's laid out once
    private val recognizedText = Paint(Paint.ANTI_ALIAS_FLAG)
    private val recognizedBackground = Paint()
    // The frozen screen smoothed, not in blocks of pixels, zoomed in
    private val smooth = Paint(Paint.FILTER_BITMAP_FLAG)
    private val recognized = IdentityHashMap<TextBlock, RecognizedText?>()
    // Each box's translation laid out, once per box and translation
    private val translated = IdentityHashMap<TextBlock, List<TranslatedText>>()
    private val translatedBackground = Paint(Paint.ANTI_ALIAS_FLAG)

    /** [frozen] as a bitmap whose pixels can be read (a screenshot is a hardware one), for OCR's text to be taken out of */
    private var frozenPixels: Bitmap? = null
        get() {
            if (field == null) field = frozen?.let { if (it.config == Bitmap.Config.HARDWARE) it.copy(Bitmap.Config.ARGB_8888, false) else it }
            return field
        }

    /**
     * A finger held outside the boxes: the screen shows as it is, without OCR's text,
     * translations, boxes (the app's too), marks or furigana; with the boxes hidden, only where
     * they are. Dragged on, it marks an area, the boxes back.
     */
    private var peeking = false

    /**
     * From a finger held outside the boxes until it's lifted, an area marked from there too: the
     * screen where it is, not moved up for the sheet ([lift]). [onPeek] is told, for what's over
     * the overlay (the round button and its icons, the sheet).
     */
    private var unveiled = false
        set(value) {
            if (field == value) return
            field = value
            onPeek(value)
            invalidate()
            if (lift != 0f) onMoved()
        }

    /** Told when a finger held outside the boxes starts showing the screen as it is ([unveiled]), and when it's lifted */
    var onPeek: (Boolean) -> Unit = {}
    private val markPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val flaggedOutline = Paint(outline).apply { strokeWidth = 3 * dp }
    private val goneOutline = Paint(flaggedOutline).apply {
        color = GONE
        pathEffect = DashPathEffect(floatArrayOf(6 * dp, 4 * dp), 0f)
    }
    // Furigana in dark ink with a light outline, so they read over any picture or text under them;
    // over OCR's text drawn as it looks, in its colours ([recognizedUnder])
    private val rubyInk = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = INK
        textAlign = Paint.Align.CENTER
    }
    private val rubyOutline = Paint(rubyInk).apply {
        style = Paint.Style.STROKE
        strokeJoin = Paint.Join.ROUND
        strokeWidth = 3 * dp
        color = HALO
    }
    // Words' brackets in the furigana's ink, not in a colour, which are the marks'
    private val wordInk = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 0.75f * dp
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
        color = INK
    }
    private val wordOutline = Paint(wordInk).apply {
        strokeWidth = 1.75f * dp
        color = HALO
    }
    private val wordPath = Path()
    private val highlightFill = Paint().apply { color = 0x66FFB300 }
    private val highlightLine = Paint().apply { color = 0xFFFF8F00.toInt() }
    private val joinLine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 2 * dp
        color = 0xAA1E88E5.toInt()
        pathEffect = DashPathEffect(floatArrayOf(4 * dp, 4 * dp), 0f)
    }

    override fun onDraw(canvas: Canvas) {
        getLocationOnScreen(screenOffset)
        canvas.translate(swipeShift.x, swipeShift.y)
        frozen?.let { picture ->
            canvas.save()
            canvas.clipRect(liveBars.left, liveBars.top, width - liveBars.right, height - liveBars.bottom)
            canvas.translate(zoomX, shownY)
            canvas.scale(zoomScale, zoomScale)
            canvas.translate(-screenOffset[0].toFloat(), -screenOffset[1].toFloat())
            canvas.drawBitmap(picture, 0f, 0f, smooth)
            // Zoomed in, a picture opened in Hiroi from its bigger copy, over the one fitted to the screen
            detail?.takeIf { zoomScale > 1f }?.let { canvas.drawBitmap(it.bitmap, null, it.area, smooth) }
            canvas.restore()
        }
        if (dim != 0) canvas.drawColor(dim)
        // Zoomed in, the boxes go with the picture: not over the bars, which show the live screen
        if (zoomScale > 1f) canvas.clipRect(liveBars.left, liveBars.top, width - liveBars.right, height - liveBars.bottom)
        val radius = 4 * dp
        // OCR's text taken out of the picture first, so no box's covers another's text drawn over it; not under a translation, which has its own
        for (block in drawn) {
            if (translationOf(block) != null || !showsText(block)) continue
            for (part in block.parts.ifEmpty { listOf(block) }) if (part.ocr) drawRecognizedText(canvas, part, background = true)
        }
        for (block in drawn) {
            if (block.parts.isNotEmpty()) {
                drawJoined(canvas, block, radius)
                continue
            }
            val translation = translationOf(block)
            // Around its translation too, where that took more room
            rect.set(shownAt(block, block))
            rect.toView()
            if (translation != null) drawTranslated(canvas, translation)
            else if (isPending(block)) drawPending(canvas, rect)
            else if (block.ocr && showsText(block)) drawRecognizedText(canvas, block, background = false)
            // Text OCR read at a slant: its box turned as it is; else around its lines, where it says where they are
            val turned = if (translation == null) turnedBox(block) else null
            val lines = if (translation == null && turned == null) linesShape(block) else null
            drawBox(block, if (block.description) descriptionOutline else outlineOf(block.ocr, block.original != null, block.fromArea())) { paint ->
                when {
                    turned != null -> drawTurned(canvas, turned, radius, paint)
                    lines != null -> canvas.drawPath(lines, paint)
                    else -> canvas.drawRoundRect(rect, radius, radius, paint)
                }
            }
            if (block.description) drawDescriptionBadge(canvas, block, rect)
            drawJoinable(canvas, block, rect)
        }
        // Peeking, the screen as it is
        if (!peeking) {
            for ((block, color) in flagged) {
                rect.set(block.bounds)
                rect.toView()
                flaggedOutline.color = color
                canvas.drawRoundRect(rect, radius, radius, flaggedOutline)
            }
            for (box in gone) {
                rect.set(box)
                rect.toView()
                canvas.drawRoundRect(rect, radius, radius, goneOutline)
            }
            for (mark in marks) {
                for ((i, line) in mark.lines.withIndex()) {
                    if (underTranslation(line) || !showsMark(mark.block, line)) continue
                    rect.set(line)
                    rect.toView()
                    markStyle.draw(canvas, rect, mark.color, markPaint, dp, mark.vertical, MARK_UNDERLINE, first = i == 0, last = i == mark.lines.lastIndex)
                }
            }
            for (word in words) if (word.lines.none(::underTranslation)) drawWord(canvas, word)
            for (reading in readings) if (reading.lines.none(::underTranslation)) drawReading(canvas, reading)
            highlight?.let { highlight ->
                for (line in highlight.lines) {
                    if (underTranslation(line)) continue
                    rect.set(line)
                    rect.toView()
                    canvas.drawRect(rect, highlightFill)
                    // Under the line, left of a column, where a word's line is
                    if (highlight.vertical) canvas.drawRect(rect.left, rect.top, rect.left + 2 * dp, rect.bottom, highlightLine)
                    else canvas.drawRect(rect.left, rect.bottom - 2 * dp, rect.right, rect.bottom, highlightLine)
                }
            }
            for (start in listOf(true, false)) handle(start)?.let { drawHandle(canvas, it) }
        }
        drawSweep(canvas)
        if (marking) {
            canvas.drawRect(marked, markFill)
            canvas.drawRect(marked, markOutline)
        }
    }

    /**
     * Whether a mark's [line] in [block] is drawn, as [marksOnScreen] says: in a box joined by
     * hand, a line is OCR's where it's in one of its boxes OCR read.
     */
    private fun showsMark(block: TextBlock, line: RectF): Boolean = when {
        marksOnScreen == MarkSettings.ON_SCREEN_NONE -> false
        marksOnScreen == MarkSettings.ON_SCREEN_ALL || block === selected -> true
        marksOnScreen == MarkSettings.ON_SCREEN_TAPPED -> false
        block.parts.isEmpty() -> !block.ocr
        else -> block.parts.none { it.ocr && it.bounds.contains(line.centerX().toInt(), line.centerY().toInt()) }
    }

    /**
     * A box joined by hand ([TextBlock.parts]): its boxes as one shape where they touch or nearly
     * do (the lines of a paragraph, a line OCR cut in two), each a shape of its own where they're
     * further apart (speech bubbles), with a dashed line from the edge of one to the next's (in
     * the order they were joined) where that's in another shape.
     */
    private fun drawJoined(canvas: Canvas, block: TextBlock, radius: Float) {
        val parts = block.parts
        val translation = translationOf(block)
        val boxes = parts.map { shownAt(block, it).toView() }
        if (translation != null) drawTranslated(canvas, translation)
        else if (isPending(block)) for (box in boxes) drawPending(canvas, box)
        else if (showsText(block)) for (part in parts) if (part.ocr) drawRecognizedText(canvas, part, background = false)
        val shown = boxShown(block)
        if (shown <= 0f) return
        val gap = JOIN_GAP * dp
        val shape = Path()
        fun add(path: Path) = shape.op(path, Path.Op.UNION)
        for ((part, box) in parts.zip(boxes)) add((if (translation == null) linesShape(part) else null) ?: Path().apply { addRoundRect(box, radius, radius, Path.Direction.CW) })
        for (i in boxes.indices) for (j in i + 1 until boxes.size) {
            bridge(boxes[i], boxes[j], gap, radius)?.let { add(Path().apply { addRect(it, Path.Direction.CW) }) }
        }
        val shapeOf = shapes(boxes, gap)
        drawBox(block, outlineOf(parts.all { it.ocr }, block.original != null || parts.any { it.original != null }, parts.all { it.fromArea() })) { canvas.drawPath(shape, it) }
        val alpha = joinLine.alpha
        joinLine.alpha = (alpha * shown).toInt()
        for (i in 1 until boxes.size) {
            if (shapeOf[i - 1] == shapeOf[i]) continue
            val (a, b) = boxes[i - 1] to boxes[i]
            // The point of each nearest the other
            val ax = b.centerX().coerceIn(a.left, a.right)
            val ay = b.centerY().coerceIn(a.top, a.bottom)
            canvas.drawLine(ax, ay, ax.coerceIn(b.left, b.right), ay.coerceIn(b.top, b.bottom), joinLine)
        }
        joinLine.alpha = alpha
        drawJoinable(canvas, block, boxes.last())
    }

    /** ALT in the top left corner of [box] (in the view), [block]'s, as much as its box shows: the app's description of a picture */
    private fun drawDescriptionBadge(canvas: Canvas, block: TextBlock, box: RectF) {
        val shown = boxShown(block)
        if (shown <= 0f) return
        val left = box.left + 4 * dp
        val top = box.top + 4 * dp
        val right = left + descriptionBadgeText.measureText(DESCRIPTION_BADGE) + 8 * dp
        val bottom = top + 16 * dp
        descriptionBadge.alpha = (Color.alpha(DESCRIPTION) * shown).toInt()
        descriptionBadgeText.alpha = (255 * shown).toInt()
        canvas.drawRoundRect(left, top, right, bottom, 4 * dp, 4 * dp, descriptionBadge)
        val middle = (top + bottom - descriptionBadgeText.ascent() - descriptionBadgeText.descent()) / 2
        canvas.drawText(DESCRIPTION_BADGE, (left + right) / 2, middle, descriptionBadgeText)
    }

    /** While [joining]: a + at the top right of [box] (in the view), [block]'s, if a tap would join it */
    private fun drawJoinable(canvas: Canvas, block: TextBlock, box: RectF) {
        if (!joining || block === selected) return
        val r = 9 * dp
        val x = box.right
        val y = box.top
        canvas.drawCircle(x, y, r + dp, ocrBackground)
        canvas.drawCircle(x, y, r, joinableBadge)
        val arm = r * 0.5f
        canvas.drawLine(x - arm, y, x + arm, y, joinablePlus)
        canvas.drawLine(x, y - arm, x, y + arm, joinablePlus)
    }

    /** Whether [block] was held for its translation and it isn't back yet; a picture's description covers nothing of it */
    private fun isPending(block: TextBlock) = !peeking && !block.description && block.text in pending

    /** [box] (in the view) blanked as a translation's background is, with three dots while its translation comes */
    private fun drawPending(canvas: Canvas, box: RectF) {
        canvas.drawRect(box, ocrBackground)
        val r = minOf(3 * dp, box.width() / 12, box.height() / 12)
        val step = r * 3.5f
        for (i in -1..1) {
            pendingDot.alpha = 255 - (i + 1) * 70
            canvas.drawCircle(box.centerX() + i * step, box.centerY(), r, pendingDot)
        }
        pendingDot.alpha = 255
    }

    /**
     * How much [block]'s box shows, as [boxStyle] says: all of the one tapped, and with the box
     * style hidden, the others only while they flash ([flashBoxes]), a finger peeks, or boxes
     * are being joined. Otherwise none while a finger peeks.
     */
    private fun boxShown(block: TextBlock): Float = when {
        joining -> 1f
        peeking -> if (boxStyle == BoxStyle.HIDDEN) 1f else 0f
        block === selected || boxStyle != BoxStyle.HIDDEN -> 1f
        else -> flash
    }

    /** Whether OCR's text is drawn over [block]: not over hidden boxes, so the picture shows as it is */
    private fun showsText(block: TextBlock) = boxStyle != BoxStyle.HIDDEN || block === selected

    /**
     * [block]'s box drawn by [shape]: filled (the one tapped, else as [boxStyle] says) and outlined
     * with [outline], as much as it shows; a picture's description isn't filled. The one tapped under its translation is outlined
     * thicker instead of filled; while [joining], the others are outlined solid.
     */
    private fun drawBox(block: TextBlock, outline: Paint, shape: (Paint) -> Unit) {
        val shown = boxShown(block)
        if (shown <= 0f) return
        if (block === selected && translationOf(block) != null) return shape(translatedOutline)
        if (joining && block !== selected) return shape(joinableOutline)
        if (block === selected) return shape(selectedOutline)
        if (boxStyle == BoxStyle.FILLED && !block.description) shape(fill)
        val alpha = outline.alpha
        outline.alpha = (alpha * shown).toInt()
        shape(outline)
        outline.alpha = alpha
    }

    /** Which shape each of [boxes] is in, as the boxes near each other ([near]) join theirs: the first box's of the shape */
    private fun shapes(boxes: List<RectF>, gap: Float): IntArray {
        val shapeOf = IntArray(boxes.size) { it }
        for (i in boxes.indices) for (j in i + 1 until boxes.size) {
            if (!near(boxes[i], boxes[j], gap)) continue
            val (from, to) = shapeOf[j] to shapeOf[i]
            for (k in shapeOf.indices) if (shapeOf[k] == from) shapeOf[k] = to
        }
        return shapeOf
    }

    /**
     * [block]'s translation laid out over its text, if it has one and shows it: not while a
     * finger peeks at the picture, nor a picture's description, which would cover the picture and
     * the text in it (the panel has it). Boxes joined by hand that are one shape
     * get it all, over them; those apart (speech bubbles) a piece each, as much as their text is
     * of the whole ([ScreenTranslation.split]). Laid out away from the other boxes' text where
     * there's room for it, and from a speech bubble's other bubbles.
     */
    private fun translationOf(block: TextBlock): List<TranslatedText>? {
        if (peeking || block.description) return null
        val text = translations?.get(block.text)?.takeIf { it.isNotBlank() } ?: return null
        translated[block]?.let { return it }
        val room = RectF(context.getSystemService(WindowManager::class.java).currentWindowMetrics.bounds)
        val sp = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 1f, resources.displayMetrics)
        val parts = block.captured()
        val shapeOf = shapes(parts.map { RectF(it.bounds) }, JOIN_GAP * dp)
        val groups = parts.indices.groupBy { shapeOf[it] }.values.map { group -> group.map(parts::get) }
        val pieces = ScreenTranslation.split(text, groups.map { group -> group.sumOf { it.text.length } })
        val everything = blocks.flatMap { it.captured() }.filter { !it.description }
        return groups.zip(pieces).filter { (_, piece) -> piece.isNotEmpty() }
            .map { (group, piece) ->
                val others = everything.filter { other -> group.none { it === other } }.map(TranslatedText::textArea)
                TranslatedText.of(group, piece, translationScreen, room, others, dp, sp)
            }
            .also { translated[block] = it }
    }

    /** Translations over the text, laid out in screen coordinates: drawn where the view shows those, dimmed as the screen around them is */
    private fun drawTranslated(canvas: Canvas, translation: List<TranslatedText>) {
        canvas.save()
        canvas.translate(zoomX, shownY)
        canvas.scale(zoomScale, zoomScale)
        canvas.translate(-screenOffset[0].toFloat(), -screenOffset[1].toFloat())
        for (text in translation) text.draw(canvas, translatedBackground, dim)
        canvas.restore()
    }

    /** Whether [line] (in screen coordinates) is in a box whose translation shows over it, or under a translation that took more room, and so hides what's drawn there */
    private fun underTranslation(line: RectF): Boolean {
        val shown = translations ?: return false
        if (peeking) return false
        val x = line.centerX().toInt()
        val y = line.centerY().toInt()
        return blocks.any { block ->
            !block.description && shown.containsKey(block.text) &&
                (block.captured().any { it.bounds.contains(x, y) } || translationOf(block)?.any { it.area.contains(x.toFloat(), y.toFloat()) } == true)
        }
    }

    /**
     * A box turned [angle] degrees (clockwise) about its middle ([cx], [cy]), [width] by [height]
     * as it's turned, in screen coordinates
     */
    private class TurnedBox(val cx: Float, val cy: Float, val width: Float, val height: Float, val angle: Float) {
        fun contains(x: Float, y: Float): Boolean {
            val r = Math.toRadians(angle.toDouble())
            val dx = x - cx
            val dy = y - cy
            val u = dx * cos(r) + dy * sin(r)
            val v = -dx * sin(r) + dy * cos(r)
            return abs(u) <= width / 2 && abs(v) <= height / 2
        }
    }

    /**
     * Where [block]'s text, which OCR read at a slant ([TextLook.angle]), is: a box turned as it
     * is, around its glyphs and a little more ([TURNED_PAD] of their size); null if it isn't
     * turned (or joined by hand, or translated, which are shown upright)
     */
    private fun turnedBox(block: TextBlock): TurnedBox? {
        if (!block.ocr || block.parts.isNotEmpty() || translationOf(block) != null) return null
        val look = block.look ?: return null
        if (look.angle == 0f) return null
        val glyphs = (block.textOffset until block.textOffset + block.text.length).mapNotNull { look.glyphs.getOrNull(it) }
        if (glyphs.isEmpty()) return null
        val r = Math.toRadians(look.angle.toDouble())
        val c = cos(r).toFloat()
        val s = sin(r).toFloat()
        // Each glyph's box is upright, centred where it is: in the line's directions there
        var u0 = Float.MAX_VALUE; var u1 = -Float.MAX_VALUE; var v0 = Float.MAX_VALUE; var v1 = -Float.MAX_VALUE
        for (g in glyphs) {
            val u = g.centerX * c + g.centerY * s
            val v = -g.centerX * s + g.centerY * c
            u0 = minOf(u0, u - g.width / 2); u1 = maxOf(u1, u + g.width / 2)
            v0 = minOf(v0, v - g.height / 2); v1 = maxOf(v1, v + g.height / 2)
        }
        val pad = glyphs.map { minOf(it.width, it.height) }.sorted()[glyphs.size / 2] * TURNED_PAD
        val u = (u0 + u1) / 2
        val v = (v0 + v1) / 2
        return TurnedBox(u * c - v * s, u * s + v * c, u1 - u0 + 2 * pad, v1 - v0 + 2 * pad, look.angle)
    }

    /**
     * The shape around [part]'s lines, as Google Lens marks text, rather than its box: each line
     * (column of vertical text) [LINE_PAD] bigger, joined to the next where they're side by
     * side, so a paragraph is one shape whose last line shows as short as it is. In screen
     * coordinates, kept per box ([lineShapes]); empty where the box doesn't say where at least
     * half its characters are (it's then a box).
     */
    private val lineShapes = IdentityHashMap<TextBlock, Path>()

    private fun linesShapeOnScreen(part: TextBlock): Path = lineShapes.getOrPut(part) {
        val shape = Path()
        val characters = part.characters ?: return@getOrPut shape
        // Chrome's box for a character it can't place, the whole element's, left out as a tap leaves it ([CharacterHit.placed])
        val boxes = CharacterHit.placed(part.text.indices.map { characters.getOrNull(part.textOffset + it)?.boxF() })
        val shown = part.text.indices.count { !part.text[it].isWhitespace() }
        val placed = part.text.indices.count { !part.text[it].isWhitespace() && boxes[it]?.let { box -> box.width > 0 && box.height > 0 } == true }
        if (shown == 0 || placed * 2 < shown) return@getOrPut shape
        val pad = LINE_PAD * dp
        val radius = 4 * dp
        val lines = TextLines.of(boxes, part.isVertical()).map { it.rectF() }
        for ((i, line) in lines.withIndex()) {
            val box = RectF(line).apply { inset(-pad, -pad) }
            shape.op(Path().apply { addRoundRect(box, radius, radius, Path.Direction.CW) }, Path.Op.UNION)
            // Bridged to the line before where they're side by side, so the box is one shape however far apart its lines are
            val before = lines.getOrNull(i - 1) ?: continue
            val bridge = if (part.isVertical()) {
                RectF(minOf(before.right, line.right), maxOf(before.top, line.top) - pad, maxOf(before.left, line.left), minOf(before.bottom, line.bottom) + pad)
            } else {
                RectF(maxOf(before.left, line.left) - pad, minOf(before.bottom, line.bottom), minOf(before.right, line.right) + pad, maxOf(before.top, line.top))
            }
            if (bridge.width() > 0 && bridge.height() > 0) shape.op(Path().apply { addRect(bridge, Path.Direction.CW) }, Path.Op.UNION)
        }
        shape
    }

    private val toView = Matrix()

    /** [part]'s [linesShapeOnScreen] where the view shows it, zoomed in or not; null if it's a box */
    private fun linesShape(part: TextBlock): Path? {
        val onScreen = linesShapeOnScreen(part).takeUnless { it.isEmpty } ?: return null
        toView.setTranslate(-screenOffset[0].toFloat(), -screenOffset[1].toFloat())
        toView.postScale(zoomScale, zoomScale)
        toView.postTranslate(zoomX, shownY)
        return Path().also { onScreen.transform(toView, it) }
    }

    /** [box] (in screen coordinates) drawn with [paint], its corners rounded by [radius] */
    private fun drawTurned(canvas: Canvas, box: TurnedBox, radius: Float, paint: Paint) {
        val cx = (box.cx - screenOffset[0]) * zoomScale + zoomX
        val cy = (box.cy - screenOffset[1]) * zoomScale + shownY
        val w = box.width * zoomScale / 2
        val h = box.height * zoomScale / 2
        canvas.save()
        canvas.rotate(box.angle, cx, cy)
        canvas.drawRoundRect(cx - w, cy - h, cx + w, cy + h, radius, radius, paint)
        canvas.restore()
    }

    /** Where [part] of [block] shows, in screen coordinates: its box, and the translation drawn over it where that took more room */
    private fun shownAt(block: TextBlock, part: TextBlock): RectF {
        val box = RectF(part.bounds)
        translationOf(block)?.firstOrNull { translation -> translation.over.any { it === part } }?.let { box.union(it.area) }
        return box
    }

    /** A box's outline: dashed for OCR's, in other colours where its text was corrected by hand, or it was read from an area marked by hand */
    private fun outlineOf(ocr: Boolean, edited: Boolean, area: Boolean = false) = when {
        edited -> if (ocr) editedOcrOutline else editedOutline
        area -> areaOutline
        else -> if (ocr) ocrOutline else outline
    }

    /** How far apart [a] and [b] are across and down; 0 where they overlap that way */
    private fun apart(a: RectF, b: RectF) =
        maxOf(0f, maxOf(a.left, b.left) - minOf(a.right, b.right)) to maxOf(0f, maxOf(a.top, b.top) - minOf(a.bottom, b.bottom))

    /** Whether [a] and [b] overlap, or are one above the other or side by side at most [gap] apart */
    private fun near(a: RectF, b: RectF, gap: Float) = apart(a, b).let { (dx, dy) -> (dx == 0f || dy == 0f) && maxOf(dx, dy) <= gap }

    /**
     * What fills the space between [a] and [b] where they're side by side, one above the other or
     * next to each other, at most [gap] apart: across where both are, reaching [radius] into each
     * so their rounded corners there are filled in (also where they just touch). Null if they're
     * further apart.
     */
    private fun bridge(a: RectF, b: RectF, gap: Float, radius: Float): RectF? {
        val (dx, dy) = apart(a, b)
        return when {
            dx == 0f && dy <= gap -> RectF(maxOf(a.left, b.left), minOf(a.bottom, b.bottom) - radius, minOf(a.right, b.right), maxOf(a.top, b.top) + radius)
            dy == 0f && dx <= gap -> RectF(minOf(a.right, b.right) - radius, maxOf(a.top, b.top), maxOf(a.left, b.left) + radius, minOf(a.bottom, b.bottom))
            else -> null
        }?.apply { sort() }
    }

    /**
     * A word's bracket: a line under it (left of a column, clear of the box's outline) with a
     * tick up to the text (across to the column) at its start and at its end, so the next word's
     * bracket starts after a gap. A word broken over lines is open where it goes on. Thin and
     * close to the text, so it doesn't reach the line under it.
     */
    private fun drawWord(canvas: Canvas, word: Word) {
        val look = word.lines.firstOrNull()?.let(::recognizedUnder)
        wordInk.color = look?.ink ?: INK
        wordOutline.color = look?.halo?.let { (it and 0xFFFFFF) or HALO_ALPHA } ?: HALO
        val inset = 2 * dp
        val tick = 2 * dp
        val apart = 1.5f * dp
        for ((i, line) in word.lines.withIndex()) {
            rect.set(line)
            rect.toView()
            val first = i == 0
            val last = i == word.lines.lastIndex
            wordPath.rewind()
            if (word.vertical) {
                val x = rect.left - apart
                val top = rect.top + inset
                val bottom = rect.bottom - inset
                if (first) {
                    wordPath.moveTo(x + tick, top)
                    wordPath.lineTo(x, top)
                } else wordPath.moveTo(x, top)
                wordPath.lineTo(x, bottom)
                if (last) wordPath.lineTo(x + tick, bottom)
            } else {
                val y = rect.bottom + apart
                val left = rect.left + inset
                val right = rect.right - inset
                if (first) {
                    wordPath.moveTo(left, y - tick)
                    wordPath.lineTo(left, y)
                } else wordPath.moveTo(left, y)
                wordPath.lineTo(right, y)
                if (last) wordPath.lineTo(right, y - tick)
            }
            canvas.drawPath(wordPath, wordOutline)
            canvas.drawPath(wordPath, wordInk)
        }
    }

    /**
     * Furigana a [RUBY_SIZE] of the characters' size: centred over them, squeezed sideways if
     * wider (up to a point); right of vertical text, a kana under the other, centred beside them.
     * A word broken over lines gets a share of its reading on each, by how long its part there is.
     */
    private fun drawReading(canvas: Canvas, reading: Reading) {
        val look = reading.lines.firstOrNull()?.let(::recognizedUnder)
        rubyInk.color = look?.ink ?: INK
        rubyOutline.color = look?.halo?.let { (it and 0xFFFFFF) or HALO_ALPHA } ?: HALO
        val lengths = reading.lines.map { if (reading.vertical) it.height() else it.width() }
        val total = lengths.sum().takeIf { it > 0f } ?: return
        var shown = 0
        var along = 0f
        for ((i, line) in reading.lines.withIndex()) {
            along += lengths[i]
            val share = if (i == reading.lines.lastIndex) reading.reading.length else (reading.reading.length * along / total).toInt().coerceIn(shown, reading.reading.length)
            val part = reading.reading.substring(shown, share)
            shown = share
            if (part.isEmpty()) continue
            rect.set(line)
            rect.toView()
            if (reading.vertical) {
                val size = rect.width() * RUBY_SIZE
                setRubySize(size, 1f)
                val step = minOf(size, rect.height() / part.length)
                val x = rect.right + size * 0.6f
                val top = rect.centerY() - step * part.length / 2
                for ((k, c) in part.withIndex()) {
                    val y = top + step * (k + 0.5f) - (rubyInk.ascent() + rubyInk.descent()) / 2
                    canvas.drawText(c.toString(), x, y, rubyOutline)
                    canvas.drawText(c.toString(), x, y, rubyInk)
                }
            } else {
                setRubySize(rect.height() * RUBY_SIZE, 1f)
                val width = rubyInk.measureText(part)
                if (width > rect.width()) setRubySize(rubyInk.textSize, maxOf(MIN_RUBY_SCALE_X, rect.width() / width))
                val y = rect.top - rubyInk.descent()
                canvas.drawText(part, rect.centerX(), y, rubyOutline)
                canvas.drawText(part, rect.centerX(), y, rubyInk)
            }
        }
    }

    /** This, in screen coordinates, where the view draws it: in its own coordinates, zoomed in as the frozen screen is */
    private fun RectF.toView(): RectF {
        offset(-screenOffset[0].toFloat(), -screenOffset[1].toFloat())
        set(left * zoomScale + zoomX, top * zoomScale + shownY, right * zoomScale + zoomX, bottom * zoomScale + shownY)
        return this
    }

    /**
     * OCR's text drawn as it looks ([RecognizedText]) where [line] (in screen coordinates) is,
     * if it's shown: furigana and brackets over white text with a dark outline are white with a
     * dark outline too, not dark ink on it.
     */
    private fun recognizedUnder(line: RectF): RecognizedText? {
        if (peeking) return null
        val x = line.centerX().toInt()
        val y = line.centerY().toInt()
        for (block in blocks) {
            if (!showsText(block)) continue
            for (part in block.parts.ifEmpty { listOf(block) }) if (part.ocr && part.bounds.contains(x, y)) return recognized[part]
        }
        return null
    }

    private fun setRubySize(size: Float, scaleX: Float) {
        for (paint in listOf(rubyInk, rubyOutline)) {
            paint.textSize = size
            paint.textScaleX = scaleX
        }
    }

    /**
     * OCR text drawn over the picture where it was found, so it's visible what was read: as the
     * text below looks, on the picture with that text taken out ([RecognizedText]; that first, for
     * all the boxes, with [background]), dimmed as the screen around it is; else dark on white,
     * each character in its own box (works for vertical text too, whose boxes run downwards).
     * Not while a finger peeks at the picture.
     */
    private fun drawRecognizedText(canvas: Canvas, block: TextBlock, background: Boolean) {
        if (peeking) return
        val text = if (recognized.containsKey(block)) recognized[block] else RecognizedText.of(block, recognizedText, frozenPixels, dim).also { recognized[block] = it }
        if (text != null) {
            canvas.save()
            // Laid out in screen coordinates: drawn where the view shows those, zoomed in or not
            canvas.translate(zoomX, shownY)
            canvas.scale(zoomScale, zoomScale)
            canvas.translate(-screenOffset[0].toFloat(), -screenOffset[1].toFloat())
            // All of it within its box, dimmed as the screen around it is
            canvas.clipRect(block.bounds)
            if (background) text.drawBackground(canvas, recognizedBackground, block.bounds) else text.drawText(canvas, recognizedText)
            canvas.restore()
            return
        }
        if (background) return
        val characters = block.characters
        val area = RectF(block.bounds).toView()
        canvas.drawRect(area, ocrBackground)
        if (characters == null) {
            ocrText.textSize = minOf(area.height() * 0.8f, area.width() / maxOf(block.text.length, 1) * 1.1f)
            canvas.drawText(block.text, area.centerX(), area.centerY() - (ocrText.ascent() + ocrText.descent()) / 2, ocrText)
            return
        }
        for (i in block.text.indices) {
            characterRect.set(characters.getOrNull(block.textOffset + i) ?: continue)
            val box = characterRect.toView()
            ocrText.textSize = maxOf(box.height(), box.width()) * 0.9f
            val x = box.centerX()
            val y = box.centerY() - (ocrText.ascent() + ocrText.descent()) / 2
            canvas.drawText(block.text, i, i + 1, x, y, ocrText)
        }
    }

    /**
     * A [handles] handle in the view: [edge], the line across the selection's end it stands on
     * (the start's left of its first line, the end's right of its last; above and below a
     * column), [knob] the round end a finger takes, hanging below the line (left of a column),
     * outward; [point] where in the text it is.
     */
    private class Handle(val edge: RectF, val knob: PointF, val point: PointF)

    private fun handle(start: Boolean): Handle? {
        val highlight = highlight?.takeIf { handles } ?: return null
        val line = (if (start) highlight.lines.firstOrNull() else highlight.lines.lastOrNull()) ?: return null
        if (underTranslation(line)) return null
        val box = RectF(line).also { it.toView() }
        val stem = HANDLE_STEM * dp / 2
        val r = HANDLE_KNOB * dp
        val out = r * 0.7f * (if (start) -1 else 1)
        return if (highlight.vertical) {
            val y = if (start) box.top else box.bottom
            Handle(RectF(box.left, y - stem, box.right, y + stem), PointF(box.left - r, y + out), PointF(box.centerX(), y - out / 4))
        } else {
            val x = if (start) box.left else box.right
            Handle(RectF(x - stem, box.top, x + stem, box.bottom), PointF(x + out, box.bottom + r), PointF(x - out / 4, box.centerY()))
        }
    }

    private val handlePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = HANDLE }

    private fun drawHandle(canvas: Canvas, handle: Handle) {
        canvas.drawRect(handle.edge, handlePaint)
        // The stem from the line to the knob
        val edge = handle.edge
        if (edge.width() < edge.height()) canvas.drawRect(edge.left, edge.bottom - 1, edge.right, handle.knob.y, handlePaint)
        else canvas.drawRect(handle.knob.x, edge.top, edge.left + 1, edge.bottom, handlePaint)
        canvas.drawCircle(handle.knob.x, handle.knob.y, HANDLE_KNOB * dp, handlePaint)
    }

    /** The handle a finger at ([x], [y]) in the view takes: whether the start's; null if it's on neither */
    private fun handleAt(x: Float, y: Float): Boolean? = listOf(true, false)
        .mapNotNull { start -> handle(start)?.let { start to hypot(it.knob.x - x, it.knob.y - y) } }
        .filter { it.second <= HANDLE_HIT * dp }
        .minByOrNull { it.second }?.first

    /** The handle being dragged (whether the start's), and how far its point is from the finger */
    private var draggedHandle: Boolean? = null
    private val handleOffset = PointF()
    private val magnifier by lazy { android.widget.Magnifier.Builder(this).build() }

    private val dragSlop = ViewConfiguration.get(context).scaledTouchSlop * 2
    private var downX = 0
    private var downY = 0
    private var dragging = false
    private var slidFrom: TextBlock? = null // the box a finger came down on, which it slides from when it moves
    private var sliding = false
    private var movesScreen = false // the finger moves the zoomed-in screen when it drags ([movesScreenFrom])
    private val downView = PointF() // where the finger came down, in the view
    private var zoomBefore = floatArrayOf(1f, 0f, 0f) // the zoom then: scale, x, y
    private var liftBefore = 0f // and how far the screen was moved up ([lift])
    private val doubleTapSlop = ViewConfiguration.get(context).scaledDoubleTapSlop
    private var lastEmptyTap = 0L // when the last tap outside the boxes was lifted, for a double tap
    private val lastEmptyTapAt = PointF() // and where, in the view
    private var zoomAnimation: ValueAnimator? = null

    /** A zoomed-in screen let go of while it moved keeps going, slowing down, until its edges or a finger stop it */
    private val fling = OverScroller(context)
    private val flingStep = object : Runnable {
        override fun run() {
            if (!fling.computeScrollOffset()) return
            setZoom(zoomScale, fling.currX.toFloat(), fling.currY.toFloat())
            postOnAnimation(this)
        }
    }
    private var velocity: VelocityTracker? = null // of the finger moving it
    private val minFling = ViewConfiguration.get(context).scaledMinimumFlingVelocity
    private val maxFling = ViewConfiguration.get(context).scaledMaximumFlingVelocity
    private var stoppedFling = false // the finger came down on it moving: lifted, it's no tap

    /**
     * A finger held still: on a box, it shows that box's translation over it, or its text again
     * ([onBlockHold]), there and then, not once it's lifted; dragged on from there, it marks an
     * area for OCR to read ([onArea]), the box held let go again. Outside the boxes, it peeks at
     * the screen as it is until it's lifted ([peeking]); with the boxes hidden, it shows where they are.
     */
    private var longPressed = false
    private var pressedBlock: TextBlock? = null // the box held, until a drag makes it an area
    private val longPress = Runnable {
        val block = blockAt(downX, downY)
        longPressed = true
        pressedBlock = block
        performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        block?.let(onBlockHold)
        if (block == null) {
            peeking = true
            unveiled = true
            invalidate()
        }
    }

    /** The next drag marks an area for OCR to read (the hint's Read area), rather than moving the screen zoomed in */
    var markingArea = false

    /** What comes out of the edge a finger drags to, or two swipe to */
    private val edgeTab = EdgeTab(this)

    /** Whether there's an app below, to turn or scroll the page in: not under a saved screen or a picture */
    var overApp by edgeTab::shows

    /** An area being marked by a finger: [marked], in the view */
    private var marking = false
    private val marked = RectF()

    /** Where the point between two fingers was when the second came down; null without two */
    private var swipeFrom: PointF? = null
    private var swipeEnded = false // a finger was lifted: the rest of the gesture doesn't count
    private val swipeShift = PointF() // how far the screen is drawn moved with the fingers
    private var twoFingers = TwoFingers.UNDECIDED
    private var startSpan = 0f // how far apart the fingers were when the second came down
    private val startFocus = PointF() // the point between them then, in the view
    private var startZoom = floatArrayOf(1f, 0f, 0f) // the zoom then: scale, x, y

    /** What two fingers do: not known until they've moved; swipe to turn or scroll the page, zoom the frozen screen, or nothing */
    private enum class TwoFingers { UNDECIDED, SWIPE, ZOOM, NONE }

    /**
     * A tap picks a box; a long press translates one at once, or shows its text again
     * ([onBlockHold]), or outside the boxes shows the picture without OCR's text while held; held and then dragged, it marks an
     * area for OCR to read ([onArea]), as a drag does after Read area ([markingArea]); a drag from
     * a box slides over the text ([onSlide]), whose words are looked up as it goes; while the
     * frozen screen is zoomed in only from the box in the sheet ([selected]), and from anywhere
     * else it moves the screen about, gliding on if let go moving ([fling]). Not zoomed in, a drag
     * from outside the boxes to the edge of the screen turns or scrolls the page in the app below
     * ([onSwipe]) once it's lifted there ([edgeTab]). A drag with two fingers does too, wherever
     * they are: the screen follows them.
     * Two fingers pinching zoom the frozen screen instead, and move it about while it's zoomed
     * in; a tap there is where it shows. Two taps outside the boxes zoom it in there, or back out.
     */
    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        getLocationOnScreen(screenOffset)
        val lifted = event.actionMasked == MotionEvent.ACTION_UP || event.actionMasked == MotionEvent.ACTION_CANCEL
        if (peeking && lifted) {
            peeking = false
            invalidate()
        }
        val handled = touch(event)
        // Only now: an area marked from a peek is read where the screen showed, not moved up
        if (lifted) unveiled = false
        return handled
    }

    private fun touch(event: MotionEvent): Boolean {
        if (twoFingerTouch(event)) {
            endHandle()
            return true
        }
        if (handleTouch(event)) return true
        if (event.actionMasked == MotionEvent.ACTION_DOWN) {
            stoppedFling = !fling.isFinished
            stopFling()
            velocity = (velocity ?: VelocityTracker.obtain()).apply { clear() }
        }
        velocity?.addMovement(event)
        val x = ((event.x - zoomX) / zoomScale).toInt() + screenOffset[0]
        val y = ((event.y - shownY) / zoomScale).toInt() + screenOffset[1]
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                downX = x
                downY = y
                dragging = false
                sliding = false
                slidFrom = slidesAt(x, y)
                longPressed = false
                pressedBlock = null
                marking = false
                downView.set(event.x, event.y)
                zoomAnimation?.cancel()
                zoomBefore = floatArrayOf(zoomScale, zoomX, zoomY)
                liftBefore = lift
                movesScreen = movesScreenFrom(slidFrom)
                postDelayed(longPress, ViewConfiguration.getLongPressTimeout().toLong())
            }
            MotionEvent.ACTION_MOVE -> {
                val moved = abs(event.x - downView.x) > dragSlop || abs(event.y - downView.y) > dragSlop
                // Held, or after Read area: the finger marks an area
                if ((longPressed || markingArea) && (marking || moved)) {
                    if (!marking) {
                        marking = true
                        peeking = false
                        removeCallbacks(longPress)
                        // An area, not the box: as it was
                        pressedBlock?.let(onBlockHold)
                        pressedBlock = null
                    }
                    marked.set(min(downView.x, event.x), min(downView.y, event.y), max(downView.x, event.x), max(downView.y, event.y))
                    invalidate()
                    return true
                }
                if (longPressed) return true
                if (!dragging && moved) {
                    dragging = true
                    removeCallbacks(longPress)
                }
                if (!dragging) return true
                // Zoomed in, a finger moves the screen, but on the box in the sheet it slides over its text
                if (movesScreen) setZoom(zoomBefore[0], zoomBefore[1] + event.x - downView.x, zoomBefore[2] + event.y - downView.y)
                else if (slidFrom == null) {
                    if (maxLift > 0f) lift = (liftBefore - (event.y - downView.y)).coerceIn(0f, maxLift)
                    pullEdgeTab(event)
                } else slidFrom?.let { from ->
                    // From the word it came down on, which it has moved off by the time it counts as a slide
                    if (!sliding) onSlide(from, downX, downY)
                    sliding = true
                    // Between boxes (a line's gap, from one speech bubble to the next), the one it was over
                    val over = slidesAt(x, y) ?: from
                    slidFrom = over
                    onSlide(over, x, y)
                }
            }
            MotionEvent.ACTION_UP -> {
                removeCallbacks(longPress)
                markingArea = false
                if (sliding) {
                    sliding = false
                    onSlideEnd()
                } else if (marking) {
                    marking = false
                    longPressed = false
                    invalidate()
                    if (marked.width() >= MIN_AREA * dp && marked.height() >= MIN_AREA * dp) onArea(onScreen(marked))
                } else if (longPressed) {
                    longPressed = false
                } else if (!dragging && stoppedFling) {
                    // Only stopped it
                } else if (!dragging) {
                    val hit = blockAt(x, y)
                    when {
                        hit != null -> {
                            lastEmptyTap = 0L
                            onBlockTap(hit, x, y)
                        }
                        isDoubleTap(event) -> {
                            lastEmptyTap = 0L
                            onDoubleTap()
                            toggleZoom(event.x, event.y)
                        }
                        else -> {
                            lastEmptyTap = event.eventTime
                            lastEmptyTapAt.set(event.x, event.y)
                            onEmptyTap(x, y)
                        }
                    }
                } else if (movesScreen) {
                    flingZoomed()
                } else {
                    edgeTab.letGo()?.let(onSwipe)
                }
            }
            MotionEvent.ACTION_CANCEL -> {
                edgeTab.goIn()
                removeCallbacks(longPress)
                if (sliding) onSlideEnd()
                sliding = false
                if (marking) invalidate()
                marking = false
            }
        }
        return true
    }

    /**
     * One finger dragged from outside the boxes, not zoomed in: near the edge it's heading for,
     * it pulls [edgeTab] out. With the sheet open only to the sides: up and down it moves the
     * screen ([lift]).
     */
    private fun pullEdgeTab(event: MotionEvent) {
        if (!overApp) return
        val dx = event.x - downView.x
        val dy = event.y - downView.y
        val move = AppMove.ofSwipe(dx, dy)
        if (!move.isArrow && maxLift > 0f) return edgeTab.goIn()
        val toEdge = when (move) {
            AppMove.ARROW_RIGHT -> event.x - liveBars.left
            AppMove.ARROW_LEFT -> width - liveBars.right - event.x
            AppMove.PAGE_DOWN -> event.y - liveBars.top
            AppMove.PAGE_UP -> height - liveBars.bottom - event.y
        }
        edgeTab.pull(move, EdgeTab.pulled(dx, dy, toEdge, dp), event.x, event.y)
    }

    /**
     * A finger that came down on a handle's knob drags it: the point it stands on goes with the
     * finger ([onHandle]), magnified under it, until it's lifted ([onHandleEnd]). True while it does.
     */
    private fun handleTouch(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) {
            val start = handleAt(event.x, event.y) ?: return false
            val point = handle(start)!!.point
            draggedHandle = start
            handleOffset.set(point.x - event.x, point.y - event.y)
            return true
        }
        val start = draggedHandle ?: return false
        when (event.actionMasked) {
            MotionEvent.ACTION_MOVE -> {
                val x = event.x + handleOffset.x
                val y = event.y + handleOffset.y
                magnifier.show(x, y)
                onHandle(start, ((x - zoomX) / zoomScale).toInt() + screenOffset[0], ((y - shownY) / zoomScale).toInt() + screenOffset[1])
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> endHandle()
        }
        return true
    }

    private fun endHandle() {
        if (draggedHandle == null) return
        draggedHandle = null
        magnifier.dismiss()
        onHandleEnd()
    }

    /** [view] (a rectangle in the view, zoomed in as the frozen screen is) in screen coordinates */
    private fun onScreen(view: RectF) = Rect(
        ((view.left - zoomX) / zoomScale).toInt() + screenOffset[0],
        ((view.top - shownY) / zoomScale).toInt() + screenOffset[1],
        ((view.right - zoomX) / zoomScale).roundToInt() + screenOffset[0],
        ((view.bottom - shownY) / zoomScale).roundToInt() + screenOffset[1],
    )

    /**
     * Whether a finger put down on [block] (null outside the boxes) moves the screen when it drags:
     * zoomed in, from anywhere but the box in the sheet ([selected]), whose words it slides over;
     * on a dense page there may be no room outside the boxes to move it from.
     */
    private fun movesScreenFrom(block: TextBlock?) = zoomBefore[0] > 1f && (block == null || block !== selected)

    /**
     * Two fingers: once they've moved, either they pinch (or the frozen screen is zoomed in
     * already), and zoom and move it, or they swipe, and the screen follows them and the swipe is
     * handed on ([onSwipe]) if it went far enough for [edgeTab] to be all the way out. True while that's what the touch is.
     */
    private fun twoFingerTouch(event: MotionEvent): Boolean {
        val from = swipeFrom
        if (from == null) {
            if (event.actionMasked != MotionEvent.ACTION_POINTER_DOWN) return false
            // The second finger: it's no long press, and the first's drag (or slide, or area) is over
            dragging = false
            removeCallbacks(longPress)
            if (sliding) onSlideEnd()
            sliding = false
            slidFrom = null
            if (marking) invalidate()
            marking = false
            pressedBlock = null
            edgeTab.goIn()
            swipeFrom = between(event)
            swipeShift.set(0f, 0f)
            swipeEnded = false
            startSpan = span(event)
            startFocus.set(focus(event))
            startZoom = floatArrayOf(zoomScale, zoomX, zoomY)
            twoFingers = if (zoomScale > 1f) TwoFingers.ZOOM else TwoFingers.UNDECIDED
            return true
        }
        when (event.actionMasked) {
            MotionEvent.ACTION_MOVE, MotionEvent.ACTION_POINTER_UP -> if (!swipeEnded) {
                val point = between(event)
                val focus = focus(event)
                val pinched = abs(span(event) - startSpan)
                val moved = hypot(focus.x - startFocus.x, focus.y - startFocus.y)
                if (twoFingers == TwoFingers.UNDECIDED) twoFingers = when {
                    // Fingers swiping never stay quite as far apart: whichever they did more.
                    // Only Hiroi's own picture can be zoomed: the live screen is the app's
                    pinched > dragSlop && pinched > moved -> if (frozen != null) TwoFingers.ZOOM else TwoFingers.NONE
                    moved > dragSlop -> TwoFingers.SWIPE
                    else -> TwoFingers.UNDECIDED
                }
                when (twoFingers) {
                    TwoFingers.SWIPE -> {
                        swipeShift.set(point.x - from.x, point.y - from.y)
                        edgeTab.pull(AppMove.ofSwipe(swipeShift.x, swipeShift.y), EdgeTab.swiped(swipeShift.x, swipeShift.y, dp), focus.x, focus.y)
                        onMoved()
                    }
                    TwoFingers.ZOOM -> pinch(startSpan.takeIf { it > 0f }?.let { span(event) / it } ?: 1f, focus)
                    else -> {}
                }
                invalidate()
                swipeEnded = event.actionMasked == MotionEvent.ACTION_POINTER_UP
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                swipeFrom = null
                if (event.actionMasked == MotionEvent.ACTION_CANCEL) edgeTab.goIn()
                val move = edgeTab.letGo()
                swipeShift.set(0f, 0f)
                onMoved()
                // Pinched back almost all the way: as it was
                if (zoomScale < MIN_ZOOM) setZoom(1f, 0f, 0f)
                invalidate()
                move?.let(onSwipe)
            }
        }
        return true
    }

    /**
     * The zoom the fingers started with, [factor] times as big: what was under the point
     * between them stays under it as it moves to [focus], and the picture covers the view.
     */
    private fun pinch(factor: Float, focus: PointF) {
        val (scale, x, y) = startZoom
        val newScale = (scale * factor).coerceIn(1f, MAX_ZOOM)
        // Where the fingers started on the unzoomed picture
        val pictureX = (startFocus.x - x) / scale
        val pictureY = (startFocus.y - y) / scale
        setZoom(newScale, focus.x - pictureX * newScale, focus.y - pictureY * newScale)
    }

    /** This tap outside the boxes soon after another near it, on Hiroi's own picture (the live screen is the app's) */
    private fun isDoubleTap(event: MotionEvent): Boolean =
        frozen != null && event.eventTime - lastEmptyTap <= ViewConfiguration.getDoubleTapTimeout() &&
            hypot(event.x - lastEmptyTapAt.x, event.y - lastEmptyTapAt.y) <= doubleTapSlop

    /** Zoomed in [DOUBLE_TAP_ZOOM] times with what's at ([x], [y]) in the view staying there, or back out if it's zoomed in */
    private fun toggleZoom(x: Float, y: Float) {
        val from = floatArrayOf(zoomScale, zoomX, zoomY)
        val scale = if (zoomScale > 1f) 1f else DOUBLE_TAP_ZOOM
        val toX = (x - (x - zoomX) / zoomScale * scale).coerceIn(width * (1 - scale), 0f)
        val toY = (y - (y - zoomY) / zoomScale * scale).coerceIn(height * (1 - scale), 0f)
        zoomAnimation?.cancel()
        stopFling()
        zoomAnimation = ValueAnimator.ofFloat(0f, 1f).apply {
            duration = 200
            addUpdateListener {
                val f = it.animatedFraction
                setZoom(from[0] + (scale - from[0]) * f, from[1] + (toX - from[1]) * f, from[2] + (toY - from[2]) * f)
            }
            start()
        }
    }

    /**
     * Zoomed in, the screen moved just so far that [screen] (a word, in screen coordinates) shows,
     * with a little room around it, before it's moved up for the sheet ([lift]: by [then], once
     * it's there). Where it doesn't fit, its start shows: its top, and its left, or its right for
     * [vertical] text. Not zoomed in, or already there: only [then].
     */
    fun reveal(screen: Rect, vertical: Boolean, then: () -> Unit) {
        if (zoomScale <= 1f) return then()
        getLocationOnScreen(screenOffset)
        val margin = REVEAL_MARGIN * resources.displayMetrics.density
        // How far [start] to [end] (in the view, along a side [size] long) has to move to show
        fun shift(start: Float, end: Float, size: Float, fromEnd: Boolean) = when {
            end - start + 2 * margin > size -> if (fromEnd) size - margin - end else margin - start
            start < margin -> margin - start
            end > size - margin -> size - margin - end
            else -> 0f
        }
        val dx = shift((screen.left - screenOffset[0]) * zoomScale + zoomX, (screen.right - screenOffset[0]) * zoomScale + zoomX, width.toFloat(), vertical)
        val dy = shift((screen.top - screenOffset[1]) * zoomScale + zoomY, (screen.bottom - screenOffset[1]) * zoomScale + zoomY, height.toFloat(), false)
        val from = floatArrayOf(zoomX, zoomY)
        val toX = (zoomX + dx).coerceIn(width * (1 - zoomScale), 0f)
        val toY = (zoomY + dy).coerceIn(height * (1 - zoomScale), 0f)
        if (abs(toX - from[0]) < 1f && abs(toY - from[1]) < 1f) return then()
        zoomAnimation?.cancel()
        stopFling()
        zoomAnimation = ValueAnimator.ofFloat(0f, 1f).apply {
            duration = 200
            addUpdateListener {
                val f = it.animatedFraction
                setZoom(zoomScale, from[0] + (toX - from[0]) * f, from[1] + (toY - from[1]) * f)
            }
            addListener(object : AnimatorListenerAdapter() {
                override fun onAnimationEnd(animation: Animator) = then()
            })
            start()
        }
    }

    /** The zoomed-in screen let go of while the finger moved it fast enough: it keeps going ([fling]) */
    private fun flingZoomed() {
        val tracker = velocity ?: return
        tracker.computeCurrentVelocity(1000, maxFling.toFloat())
        if (hypot(tracker.xVelocity, tracker.yVelocity) < minFling) return
        fling.fling(
            zoomX.roundToInt(), zoomY.roundToInt(), tracker.xVelocity.roundToInt(), tracker.yVelocity.roundToInt(),
            (width * (1 - zoomScale)).roundToInt(), 0, (height * (1 - zoomScale)).roundToInt(), 0,
        )
        postOnAnimation(flingStep)
    }

    private fun stopFling() {
        fling.forceFinished(true)
        removeCallbacks(flingStep)
    }

    private fun setZoom(scale: Float, x: Float, y: Float) {
        zoomScale = scale
        zoomX = x.coerceIn(width * (1 - scale), 0f)
        zoomY = y.coerceIn(height * (1 - scale), 0f)
        invalidate()
        onMoved()
    }

    /** How far apart the first two fingers are */
    private fun span(event: MotionEvent) = hypot(event.getX(0) - event.getX(1), event.getY(0) - event.getY(1))

    /** The point between the fingers, in the view */
    private fun focus(event: MotionEvent) = between(event).apply { offset(-screenOffset[0].toFloat(), -screenOffset[1].toFloat()) }

    /** The point between the fingers on the screen, which the view moves with while they drag */
    private fun between(event: MotionEvent): PointF {
        var x = 0f
        var y = 0f
        for (i in 0 until event.pointerCount) {
            x += event.getX(i)
            y += event.getY(i)
        }
        return PointF(x / event.pointerCount + screenOffset[0], y / event.pointerCount + screenOffset[1])
    }

    /**
     * The box at screen point ([x], [y]); containers and their children overlap, so the smallest,
     * and of boxes as small (a link around its text), one that knows where its characters are.
     * The app's text comes before OCR's reading of it where the app says where its characters
     * are (OCR's box hugs the letters, so it's often the smaller); a picture's description doesn't,
     * and comes after any text in the picture.
     * A box joined by hand is where its parts are, each as its own box. A box is also where its
     * translation took more room than it.
     */
    fun blockAt(x: Int, y: Int): TextBlock? {
        // A box turned as its text is (turnedBox) where it's drawn so, as big as it is
        class Hit(val block: TextBlock, val part: TextBlock, val area: Float)
        val hits = blocks.flatMap { block ->
            block.captured().mapNotNull { part ->
                val turned = if (part === block) turnedBox(block) else null
                if (turned != null) Hit(block, part, turned.width * turned.height).takeIf { turned.contains(x.toFloat(), y.toFloat()) }
                else shownAt(block, part).takeIf { it.contains(x.toFloat(), y.toFloat()) }?.let { Hit(block, part, it.width() * it.height()) }
            }
        }
        val appCharacters = hits.any { !it.part.ocr && !it.part.description && it.part.characters != null }
        return hits.minWithOrNull(
            // Read from an area by hand: what was meant to be read there
            compareBy<Hit> { !it.part.fromArea() }
                .thenBy { it.part.description }
                .thenBy { it.part.ocr && appCharacters }
                .thenBy { it.area }
                .thenBy { it.part.characters == null },
        )?.block
    }

    /**
     * The box a finger dragged at screen point ([x], [y]) slides over. A box over most of the
     * screen only where one of its characters is: a web page's title has the whole page for its
     * box, and everywhere on the page would be in it.
     */
    private fun slidesAt(x: Int, y: Int): TextBlock? = blockAt(x, y)?.takeIf { block ->
        val big = block.captured().any { it.bounds.width().toFloat() * it.bounds.height() >= width.toFloat() * height * BIG_BOX }
        !big || CharacterLocator.characterAt(block, x, y) != null
    }

    companion object {
        /** A box as big as this much of the view is slid over only on its characters ([slidesAt]) */
        const val BIG_BOX = 0.5f


        /** Furigana's size, of their characters' (as the panel's); squeezed at most to this much of their width */
        const val RUBY_SIZE = 0.45f
        const val MIN_RUBY_SCALE_X = 0.6f

        /** A box drawn around its lines ([linesShape]) reaches this far (dp) past them */
        const val LINE_PAD = 3f

        /** A turned box reaches this much of its glyphs' size past them */
        const val TURNED_PAD = 0.25f

        /** Boxes joined by hand at most this far apart (dp) are drawn as one shape */
        const val JOIN_GAP = 16f

        /** A picture's description's outline and badge, and what the badge says */
        const val DESCRIPTION = 0xE6EF6C00.toInt()
        const val DESCRIPTION_BADGE = "ALT"

        /** Furigana's and words' brackets' ink, and the outline around them so they read over anything */
        const val INK = 0xFF1A1A1A.toInt()
        const val HALO = 0xF2FFFFFF.toInt()
        const val HALO_ALPHA = 0xF2 shl 24

        /** A mark's underline (dp): thinner than the panel's, as lines on screen are often close together */
        const val MARK_UNDERLINE = 1.5f

        /** How far the frozen screen can be zoomed in; less than [MIN_ZOOM] when the fingers are lifted is back to as it was */
        const val MAX_ZOOM = 5f
        const val MIN_ZOOM = 1.1f

        /** A [handles] handle: its round knob's radius, its line's thickness, how near (dp) a finger takes it, and its colour, the highlight's */
        const val HANDLE_KNOB = 9f
        const val HANDLE_STEM = 2.5f
        const val HANDLE_HIT = 28f
        const val HANDLE = 0xFFFF8F00.toInt()

        /** How far a double tap zooms the frozen screen in */
        const val DOUBLE_TAP_ZOOM = 2.5f

        /** The room left around what [reveal] brings into view, in dp */
        const val REVEAL_MARGIN = 16

        /** Hidden boxes flashed ([flashBoxes]) show this long, then fade out over [FLASH_FADE_MS] */
        const val FLASH_SHOWN_MS = 800L
        const val FLASH_FADE_MS = 600L

        /** What the overlay dims the screen with, if that's on ([LookupActivity.KEY_DIM]) */
        const val DIM = 0x33000000

        /** The outline of a box whose text was corrected by hand: neither the boxes' blue nor the comparison's colours */
        const val EDITED = 0xCC8E24AA.toInt()

        /** The outline of a box read from an area marked by hand, and of the area while it's marked: teal */
        const val AREA = 0xCC00897B.toInt()

        /** An area marked smaller than this (dp) either way isn't one */
        const val MIN_AREA = 16f

        /** A replayed screen's boxes compared with when it was saved: gone, new, read differently */
        const val GONE = 0xFFE53935.toInt()
        const val ADDED = 0xFF43A047.toInt()
        const val CHANGED = 0xFFFB8C00.toInt()
    }
}
