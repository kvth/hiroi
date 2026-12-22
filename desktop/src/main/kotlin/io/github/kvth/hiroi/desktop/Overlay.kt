package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.Box
import io.github.kvth.hiroi.CharacterHit
import io.github.kvth.hiroi.Lookup
import io.github.kvth.hiroi.ScreenBlock
import io.github.kvth.hiroi.anki.Furigana
import io.github.kvth.hiroi.anki.ScreenshotBox
import io.github.kvth.hiroi.marks.MarkSettings
import io.github.kvth.hiroi.anki.Screenshots
import javafx.animation.PauseTransition
import javafx.application.Platform
import javafx.geometry.Insets
import javafx.geometry.Pos
import javafx.geometry.Rectangle2D
import javafx.scene.Scene
import javafx.scene.canvas.Canvas
import javafx.scene.control.Button
import javafx.scene.control.Label
import javafx.scene.control.ToggleButton
import javafx.scene.control.Tooltip
import javafx.scene.effect.DropShadow
import javafx.scene.image.ImageView
import javafx.scene.input.ClipboardContent
import javafx.scene.input.KeyCode
import javafx.scene.input.KeyCombination
import javafx.scene.input.MouseButton
import javafx.scene.input.MouseEvent
import javafx.scene.layout.HBox
import javafx.scene.layout.Pane
import javafx.scene.layout.Priority
import javafx.scene.layout.VBox
import javafx.scene.paint.Color
import javafx.scene.text.Font
import javafx.scene.text.FontWeight
import javafx.scene.text.Text
import javafx.scene.text.TextAlignment
import javafx.geometry.VPos
import javafx.stage.Stage
import javafx.stage.StageStyle
import javafx.util.Duration
import java.awt.image.BufferedImage
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/**
 * A screenshot (or a picture opened) with the text OCR reads in it, as the app's overlay over a
 * screenshot: each block outlined, a click on a character looks up the word there and shows its
 * results beside it, a drag marks an area to read again from it alone. A screenshot is shown
 * full screen on [screen], frozen as it was; a picture in a window of its own. Esc closes the
 * results, then the overlay; ← and → step through the words of the block; 文A (T) translates it. As on the phone,
 * Furigana, Brackets and Marks (the toolbar, or F, B and M) draw the readings over the words'
 * kanji, a bracket under each word and the words you have in Anki in their rules' colours.
 *
 * [blocks]: what a saved screen says it has; null to read [image] with OCR.
 */
class Overlay(
    private val image: BufferedImage,
    private val screen: Rectangle2D?,
    private val title: String,
    blocks: List<ScreenBlock>? = null,
    private val onClosed: (Overlay) -> Unit = {},
) {
    private val stage = Stage()
    private val root = Pane()
    private val imageView = ImageView(Images.fx(image))
    private val canvas = Canvas()
    private val status = Label().apply { styleClass += "overlay-status"; isMouseTransparent = true; isVisible = false }
    private val toastLabel = Label().apply { styleClass += "overlay-toast"; isMouseTransparent = true; isVisible = false }
    private val toastTimer = PauseTransition(Duration.seconds(3.0)).apply { setOnFinished { toastLabel.isVisible = false } }

    private val results = ResultsView({ stage }, ::screenshots, ::toast)
    private val panelText = Label().apply { styleClass += "panel-text"; maxWidth = Double.MAX_VALUE; isWrapText = false }
    private val panelMessage = Label().apply { styleClass += "panel-message"; isWrapText = true; isVisible = false; isManaged = false }
    private val panelTranslation = Label().apply { styleClass += "panel-translation"; isWrapText = true; isVisible = false; isManaged = false; maxWidth = Double.MAX_VALUE }

    /** The blocks' translations, by their text, as the services gave them (or why they didn't) */
    private val translations = HashMap<String, String>()
    private val panel = VBox().apply {
        styleClass += "results-panel"
        effect = DropShadow(18.0, Color.rgb(0, 0, 0, 0.35))
        isVisible = false
        val copy = Button("Copy").apply { tooltip = Tooltip("Copy the block's text (Ctrl+C)"); setOnAction { copyBlock() } }
        val translate = Button("文A").apply { tooltip = Tooltip("Translate the block (T)"); setOnAction { toggleTranslation() } }
        val close = Button("✕").apply { tooltip = Tooltip("Close the results (Esc)"); setOnAction { hidePanel() } }
        val head = HBox(6.0, panelText, translate, copy, close).apply { alignment = Pos.CENTER_LEFT; padding = Insets(6.0, 4.0, 6.0, 2.0) }
        HBox.setHgrow(panelText, Priority.ALWAYS)
        VBox.setVgrow(results.web, Priority.ALWAYS)
        children.addAll(head, panelTranslation, panelMessage, results.web)
        padding = Insets(0.0, 4.0, 8.0, 10.0)
    }

    /** Furigana, brackets and marks over each block ([ScreenDecor]), and the blocks' words as the dictionaries split them */
    private var decor: Map<ScreenBlock, ScreenDecor> = emptyMap()
    private val parsed = HashMap<String, List<List<Furigana.Segment>>>()
    private var decorGeneration = 0
    private var marksTappedOnly = false
    private var markStyle = "background"
    private var markOpacity = 35
    private val onMarksSynced: () -> Unit = { refreshDecor() }

    private val furiganaButton = toggle("あ", "Furigana over the words' kanji (F)") { Marks.settings().furiganaOnScreen = it }
    private val bracketsButton = toggle("[ ]", "A bracket under each word (B)") { Marks.settings().wordsOnScreen = it }
    private val marksButton = toggle("●", "The words you have in Anki, in their rules' colours (M)") { on ->
        val settings = Marks.settings()
        if (on) settings.onScreen = settings.onScreenWhenOn
        else {
            if (settings.onScreen != MarkSettings.ON_SCREEN_NONE) settings.onScreenWhenOn = settings.onScreen
            settings.onScreen = MarkSettings.ON_SCREEN_NONE
        }
    }
    private val toolbar = HBox(4.0, furiganaButton, bracketsButton, marksButton, Button("✕").apply { tooltip = Tooltip("Close (Esc)"); setOnAction { close() } }).apply {
        styleClass += "overlay-toolbar"
        alignment = Pos.CENTER_RIGHT
    }

    private fun toggle(text: String, tip: String, onChange: (Boolean) -> Unit) = ToggleButton(text).apply {
        tooltip = Tooltip(tip)
        isFocusTraversable = false
        selectedProperty().addListener { _, _, on -> onChange(on); refreshDecor() }
    }

    /** The text read, in the picture's pixels; null while it's read */
    private var blocks: List<ScreenBlock>? = blocks

    /** The block looked up in, and the word found there (start and end in its text) */
    private var current: ScreenBlock? = null
    private var word: Pair<Int, Int>? = null

    /** Where the picture is shown: [scale] times as big, its top left at ([dx], [dy]) */
    private var scale = 1.0
    private var dx = 0.0
    private var dy = 0.0

    /** A drag marking an area, in the view's coordinates */
    private var pressed: Pair<Double, Double>? = null
    private var dragged: Pair<Double, Double>? = null
    private var closed = false

    init {
        imageView.isPreserveRatio = true
        imageView.isSmooth = true
        root.children.addAll(imageView, canvas, status, panel, toolbar, toastLabel)
        Marks.settings().let { settings ->
            furiganaButton.isSelected = settings.furiganaOnScreen
            bracketsButton.isSelected = settings.wordsOnScreen
            marksButton.isSelected = settings.onScreen != MarkSettings.ON_SCREEN_NONE
            marksButton.isDisable = !settings.enabled
        }
        Marks.listeners += onMarksSynced
        root.style = "-fx-background-color: #000;"
        root.widthProperty().addListener { _, _, _ -> layout() }
        root.heightProperty().addListener { _, _, _ -> layout() }
        canvas.addEventHandler(MouseEvent.MOUSE_PRESSED) { e -> if (e.button == MouseButton.PRIMARY) { pressed = e.x to e.y; dragged = null } }
        canvas.addEventHandler(MouseEvent.MOUSE_DRAGGED) { e ->
            val start = pressed ?: return@addEventHandler
            if (dragged != null || abs(e.x - start.first) + abs(e.y - start.second) > DRAG) { dragged = e.x to e.y; draw() }
        }
        canvas.addEventHandler(MouseEvent.MOUSE_RELEASED) { e ->
            val start = pressed ?: return@addEventHandler
            val end = dragged
            pressed = null
            dragged = null
            if (e.button == MouseButton.SECONDARY) return@addEventHandler close()
            if (end != null) readArea(start, end) else clickAt(e.x, e.y)
        }

        val scene = Scene(root, screen?.width ?: 1280.0, screen?.height ?: 800.0)
        Theme.style(scene)
        scene.setOnKeyPressed { e ->
            when {
                e.code == KeyCode.ESCAPE -> if (panel.isVisible) hidePanel() else close()
                // In the results, the arrows scroll them
                e.code == KeyCode.RIGHT && !results.web.isFocused -> step(true)
                e.code == KeyCode.LEFT && !results.web.isFocused -> step(false)
                e.code == KeyCode.C && e.isShortcutDown && !results.web.isFocused -> copyBlock()
                e.code == KeyCode.R && !e.isShortcutDown -> readAll()
                e.code == KeyCode.T && !e.isShortcutDown && panel.isVisible -> toggleTranslation()
                e.code == KeyCode.F && !e.isShortcutDown -> furiganaButton.isSelected = !furiganaButton.isSelected
                e.code == KeyCode.B && !e.isShortcutDown -> bracketsButton.isSelected = !bracketsButton.isSelected
                e.code == KeyCode.M && !e.isShortcutDown && !marksButton.isDisable -> marksButton.isSelected = !marksButton.isSelected
                else -> return@setOnKeyPressed
            }
            e.consume()
        }
        stage.scene = scene
        stage.title = title
        stage.icons += HiroiApp.icons
        if (screen != null) {
            stage.initStyle(StageStyle.UNDECORATED)
            stage.x = screen.minX
            stage.y = screen.minY
            stage.width = screen.width
            stage.height = screen.height
            stage.isAlwaysOnTop = true
            stage.fullScreenExitHint = ""
            stage.fullScreenExitKeyCombination = KeyCombination.NO_MATCH
            stage.isFullScreen = true
        } else {
            stage.isMaximized = true
        }
        stage.setOnHidden { close() }
        stage.show()
        stage.toFront()
        stage.requestFocus()
        layout()
        if (blocks == null) readAll() else { draw(); refreshDecor() }
    }

    fun close() {
        if (closed) return
        closed = true
        Marks.listeners -= onMarksSynced
        results.close()
        stage.close()
        onClosed(this)
    }

    /** The picture fit into the window, as big as it goes */
    private fun layout() {
        val w = root.width.takeIf { it > 0 } ?: return
        val h = root.height.takeIf { it > 0 } ?: return
        scale = min(w / image.width, h / image.height)
        dx = (w - image.width * scale) / 2
        dy = (h - image.height * scale) / 2
        imageView.fitWidth = image.width * scale
        imageView.fitHeight = image.height * scale
        imageView.relocate(dx, dy)
        canvas.width = w
        canvas.height = h
        status.autosize()
        status.relocate((w - status.width) / 2, 24.0)
        toastLabel.autosize()
        toastLabel.relocate((w - toastLabel.width) / 2, h - toastLabel.height - 40)
        toolbar.autosize()
        toolbar.relocate(w - toolbar.width - 16, 16.0)
        if (panel.isVisible) placePanel()
        draw()
    }

    private fun showStatus(text: String?) {
        status.text = text.orEmpty()
        status.isVisible = text != null
        status.autosize()
        status.relocate((root.width - status.width) / 2, 24.0)
    }

    fun toast(text: String) {
        toastLabel.text = text
        toastLabel.isVisible = true
        toastLabel.autosize()
        toastLabel.relocate((root.width - toastLabel.width) / 2, root.height - toastLabel.height - 40)
        toastTimer.playFromStart()
    }

    // ---- Reading ---------------------------------------------------------------------------------

    private fun readAll() {
        blocks = null
        decor = emptyMap()
        current = null
        word = null
        hidePanel()
        showStatus("Reading…")
        draw()
        background {
            val read = runCatching { Ocr.read(Images.picture(image)) }
            Platform.runLater {
                if (closed) return@runLater
                read.onSuccess {
                    blocks = it
                    refreshDecor()
                    showStatus(if (it.isEmpty()) "No Japanese text found" else null)
                    if (it.isEmpty()) PauseTransition(Duration.seconds(2.5)).apply { setOnFinished { if (blocks?.isEmpty() == true) showStatus(null) } }.play()
                }.onFailure {
                    log("OCR failed", it)
                    blocks = emptyList()
                    showStatus("OCR failed: ${it.message}")
                }
                draw()
            }
        }
    }

    /** Reads the area dragged over from it alone; what it reads takes the place of the blocks in it */
    private fun readArea(start: Pair<Double, Double>, end: Pair<Double, Double>) {
        val (x0, y0) = toPicture(min(start.first, end.first), min(start.second, end.second))
        val (x1, y1) = toPicture(max(start.first, end.first), max(start.second, end.second))
        val area = Box(x0.toInt().coerceAtLeast(0), y0.toInt().coerceAtLeast(0), x1.toInt().coerceAtMost(image.width), y1.toInt().coerceAtMost(image.height))
        if (area.width < 4 || area.height < 4) return draw()
        showStatus("Reading the area…")
        draw()
        background {
            val read = runCatching { Ocr.readArea(Images.picture(image), area) }
            Platform.runLater {
                if (closed) return@runLater
                showStatus(null)
                read.onSuccess { found ->
                    val kept = blocks.orEmpty().filterNot { b -> area.contains((b.bounds.left + b.bounds.right) / 2, (b.bounds.top + b.bounds.bottom) / 2) }
                    blocks = kept + found
                    refreshDecor()
                    if (found.isEmpty()) toast("No Japanese text found there")
                    else if (found.size == 1) lookUp(found.single(), 0)
                }.onFailure { log("OCR failed", it); toast("OCR failed: ${it.message}") }
                draw()
            }
        }
    }

    // ---- Looking up ------------------------------------------------------------------------------

    private fun clickAt(x: Double, y: Double) {
        val (px, py) = toPicture(x, y)
        val list = blocks ?: return
        val block = list.filter { it.bounds.contains(px.toInt(), py.toInt()) }.minByOrNull { it.bounds.width.toLong() * it.bounds.height }
            ?: list.minByOrNull { distance(it.bounds, px, py) }?.takeIf { distance(it.bounds, px, py) < NEAR / scale }
        if (block == null) return hidePanel()
        val offset = block.characters?.let { CharacterHit.at(it, px.toFloat(), py.toFloat()) }?.minus(block.textOffset)?.coerceIn(0, block.text.length - 1) ?: 0
        lookUp(block, offset)
    }

    private fun lookUp(block: ScreenBlock, offset: Int) {
        current = block
        results.lookUp(block.text, offset, this) { outcome -> show(block, outcome) }
    }

    private fun show(block: ScreenBlock, outcome: Lookup) {
        if (closed) return
        panelText.text = block.text
        when (outcome) {
            is Lookup.Message -> {
                word = null
                panelMessage.text = outcome.text
                panelMessage.isVisible = true
                panelMessage.isManaged = true
                results.web.isVisible = false
                results.web.isManaged = false
            }
            is Lookup.Found -> {
                word = outcome.result.start to outcome.result.end
                panelMessage.isVisible = false
                panelMessage.isManaged = false
                results.web.isVisible = true
                results.web.isManaged = true
                results.show(outcome)
            }
        }
        val shownBefore = panel.isVisible && panelTranslation.isVisible
        panel.isVisible = true
        if (shownBefore || Desktop.translation().auto) showTranslation(block) else hideTranslation()
        placePanel()
        draw()
    }

    // ---- Translating a block -------------------------------------------------------------------

    private fun toggleTranslation() {
        val block = current ?: return
        if (panelTranslation.isVisible) hideTranslation() else showTranslation(block)
    }

    private fun hideTranslation() {
        panelTranslation.isVisible = false
        panelTranslation.isManaged = false
    }

    /** [block]'s translation above its results, by the online services ([ResultsView.translateOnline]) */
    private fun showTranslation(block: ScreenBlock) {
        panelTranslation.isVisible = true
        panelTranslation.isManaged = true
        translations[block.text]?.let { panelTranslation.text = it; return }
        panelTranslation.text = "Translating…"
        background {
            val text = runCatching { ResultsView.translateOnline(block.text) }.getOrElse { "Can't translate: ${it.message}" }
            Platform.runLater {
                translations[block.text] = text
                if (current == block && panelTranslation.isVisible) panelTranslation.text = text
            }
        }
    }

    /** The next word in the block, or the one before */
    private fun step(next: Boolean) {
        val block = current ?: return
        val (start, end) = word ?: (0 to 0)
        val offset = if (next) end else start - 1
        if (offset < 0 || offset >= block.text.length) return
        lookUp(block, offset)
    }

    private fun hidePanel() {
        if (!panel.isVisible && word == null) return
        results.cancel()
        panel.isVisible = false
        word = null
        draw()
    }

    /** Beside the block looked up in: on its right if there's room, else on its left, else over the far side */
    private fun placePanel() {
        val block = current ?: return
        val w = min(PANEL_WIDTH, root.width * 0.45)
        val h = min(PANEL_HEIGHT, root.height - 2 * MARGIN)
        panel.setPrefSize(w, h)
        panel.resize(w, h)
        val left = dx + block.bounds.left * scale
        val right = dx + block.bounds.right * scale
        val x = when {
            right + MARGIN + w <= root.width - MARGIN -> right + MARGIN
            left - MARGIN - w >= MARGIN -> left - MARGIN - w
            left + (right - left) / 2 < root.width / 2 -> root.width - MARGIN - w
            else -> MARGIN
        }
        val y = (dy + block.bounds.top * scale - 8).coerceIn(MARGIN, max(MARGIN, root.height - MARGIN - h))
        panel.relocate(x, y)
    }

    private fun copyBlock() {
        val text = current?.text ?: return
        javafx.scene.input.Clipboard.getSystemClipboard().setContent(ClipboardContent().apply { putString(text) })
        toast("Copied")
    }

    /** The screenshot for a card: all of it, and the block looked up in with a margin around it */
    private fun screenshots(): Screenshots {
        val full = Images.screenshot(image)
        val block = current ?: return Screenshots(full)
        val b = block.bounds
        val region = Box(b.left - CROP_MARGIN, b.top - CROP_MARGIN, b.right + CROP_MARGIN, b.bottom + CROP_MARGIN)
        val box = ScreenshotBox(max(b.left, 0), max(b.top, 0), min(b.right, image.width), min(b.bottom, image.height), image.width, image.height)
        return Screenshots(full, Images.screenshot(Images.crop(image, region)), null, box)
    }

    // ---- Furigana, brackets and marks -------------------------------------------------------------

    /**
     * The blocks' furigana, brackets and marks as the toolbar says, as the app's refreshReadings:
     * each block's text split into words one after the other (the lookups' thread), then what's
     * drawn over them made away from the JavaFX thread (the marks' words are read from a file).
     */
    private fun refreshDecor() {
        val generation = ++decorGeneration
        val settings = Marks.settings()
        val furigana = settings.furiganaOnScreen
        val brackets = settings.wordsOnScreen
        val marks = settings.enabled && settings.onScreen != MarkSettings.ON_SCREEN_NONE
        marksTappedOnly = settings.onScreen == MarkSettings.ON_SCREEN_TAPPED
        markStyle = settings.style
        markOpacity = settings.opacity
        val list = blocks.orEmpty().filter { it.characters != null && it.hasJapanese() }
        if (!furigana && !brackets && !marks || list.isEmpty()) {
            decor = emptyMap()
            return draw()
        }
        fun make() = background {
            val matcher = if (marks || furigana) runCatching { Marks.matcher(settings) }.getOrNull() else null
            val colors = settings.markColors
            val made = list.associateWith { block ->
                ScreenDecor.of(block, parsed[block.text].orEmpty(), settings, matcher, colors, furigana, brackets, marks)
            }
            Platform.runLater {
                if (generation != decorGeneration || closed) return@runLater
                decor = made
                draw()
            }
        }
        val texts = list.map { it.text }.distinct().filter { it !in parsed }
        fun parseFrom(i: Int) {
            if (generation != decorGeneration || closed) return
            if (i == texts.size) return make()
            results.parse(texts[i]) { words ->
                parsed[texts[i]] = words
                parseFrom(i + 1)
            }
        }
        parseFrom(0)
    }

    // ---- Drawing ---------------------------------------------------------------------------------

    private fun draw() {
        val g = canvas.graphicsContext2D
        g.clearRect(0.0, 0.0, canvas.width, canvas.height)
        for (block in blocks.orEmpty()) {
            val b = block.bounds
            g.fill = BOX_FILL
            g.fillRoundRect(dx + b.left * scale - 2, dy + b.top * scale - 2, b.width * scale + 4, b.height * scale + 4, 6.0, 6.0)
            g.stroke = if (block == current && panel.isVisible) ACCENT else BOX_LINE
            g.lineWidth = if (block == current && panel.isVisible) 2.0 else 1.25
            g.strokeRoundRect(dx + b.left * scale - 2, dy + b.top * scale - 2, b.width * scale + 4, b.height * scale + 4, 6.0, 6.0)
        }
        for ((b, d) in decor) drawDecor(b, d)
        val block = current
        val found = word
        if (block != null && found != null && panel.isVisible) {
            g.fill = HIGHLIGHT
            for (i in found.first until found.second) {
                val c = block.characters?.getOrNull(block.textOffset + i) ?: continue
                g.fillRect(dx + c.left * scale, dy + c.top * scale, (c.right - c.left) * scale, (c.bottom - c.top) * scale)
            }
        }
        val start = pressed
        val end = dragged
        if (start != null && end != null) {
            g.setLineDashes(6.0, 4.0)
            g.stroke = ACCENT
            g.lineWidth = 1.5
            g.fill = Color.rgb(58, 95, 158, 0.12)
            val x = min(start.first, end.first)
            val y = min(start.second, end.second)
            g.fillRect(x, y, abs(end.first - start.first), abs(end.second - start.second))
            g.strokeRect(x, y, abs(end.first - start.first), abs(end.second - start.second))
            g.setLineDashes()
        }
    }

    private fun drawDecor(block: ScreenBlock, d: ScreenDecor) {
        val g = canvas.graphicsContext2D
        fun x(v: Float) = dx + v * scale
        fun y(v: Float) = dy + v * scale
        if (!marksTappedOnly || block == current) {
            for (mark in d.marks) {
                val color = argb(mark.color, if (markStyle == "underline") 0.9 else markOpacity / 100.0)
                for (line in mark.lines) {
                    if (markStyle == "underline") {
                        g.stroke = color
                        g.lineWidth = max(2.0, line.height * scale * 0.08)
                        if (d.vertical) g.strokeLine(x(line.right) + 2, y(line.top), x(line.right) + 2, y(line.bottom))
                        else g.strokeLine(x(line.left), y(line.bottom) + 2, x(line.right), y(line.bottom) + 2)
                    } else {
                        g.fill = color
                        g.fillRoundRect(x(line.left) - 1, y(line.top) - 1, line.width * scale + 2, line.height * scale + 2, 4.0, 4.0)
                    }
                }
            }
        }
        g.stroke = BRACKET
        g.lineWidth = 1.5
        for (lines in d.words) for (line in lines) {
            val tick = (if (d.vertical) line.width else line.height) * scale * 0.18
            if (d.vertical) {
                val left = x(line.left) - 3
                g.strokePolyline(doubleArrayOf(left + tick, left, left, left + tick), doubleArrayOf(y(line.top) + 1, y(line.top) + 1, y(line.bottom) - 1, y(line.bottom) - 1), 4)
            } else {
                val bottom = y(line.bottom) + 3
                g.strokePolyline(doubleArrayOf(x(line.left) + 1, x(line.left) + 1, x(line.right) - 1, x(line.right) - 1), doubleArrayOf(bottom - tick, bottom, bottom, bottom - tick), 4)
            }
        }
        val ink = block.look?.let { argb(it.ink, 1.0) } ?: Color.rgb(28, 27, 31)
        val halo = block.look?.let { argb(it.background, 0.9) } ?: Color.rgb(255, 255, 255, 0.9)
        for (reading in d.readings) {
            val line = reading.lines.first()
            val thickness = (if (d.vertical) line.width else line.height) * scale
            val size = (thickness * 0.42).coerceIn(8.0, 40.0)
            g.font = Font.font(null, FontWeight.MEDIUM, size)
            g.lineWidth = max(2.0, size / 5)
            g.stroke = halo
            g.fill = ink
            if (d.vertical) {
                // Down the column's right, a kana under the other
                g.textAlign = TextAlignment.CENTER
                g.textBaseline = VPos.CENTER
                val cx = x(line.right) + size * 0.65
                val total = reading.text.length * size
                var cy = y((line.top + line.bottom) / 2) - total / 2 + size / 2
                for (c in reading.text) {
                    g.strokeText(c.toString(), cx, cy)
                    g.fillText(c.toString(), cx, cy)
                    cy += size
                }
            } else {
                g.textAlign = TextAlignment.CENTER
                g.textBaseline = VPos.BOTTOM
                val cx = x((line.left + line.right) / 2)
                val by = y(line.top) - 1
                // Squeezed to the kanji's width when longer, as the phone's
                val width = Text(reading.text).apply { font = g.font }.layoutBounds.width
                val maxWidth = max(line.width * scale + size, width.coerceAtMost(line.width * scale * 1.6))
                g.strokeText(reading.text, cx, by, maxWidth)
                g.fillText(reading.text, cx, by, maxWidth)
            }
        }
    }

    private fun argb(color: Int, alpha: Double): Color = Color.rgb((color shr 16) and 0xff, (color shr 8) and 0xff, color and 0xff, alpha)

    private fun toPicture(x: Double, y: Double) = (x - dx) / scale to (y - dy) / scale

    private fun distance(b: Box, x: Double, y: Double): Double {
        val ddx = max(max(b.left - x, 0.0), x - b.right)
        val ddy = max(max(b.top - y, 0.0), y - b.bottom)
        return kotlin.math.hypot(ddx, ddy)
    }

    private fun background(work: () -> Unit) = Thread(work, "hiroi-overlay").apply { isDaemon = true }.start()

    private companion object {
        const val DRAG = 8.0
        const val NEAR = 12.0
        const val MARGIN = 16.0
        const val PANEL_WIDTH = 520.0
        const val PANEL_HEIGHT = 900.0
        const val CROP_MARGIN = 12
        val ACCENT: Color = Color.rgb(58, 95, 158)
        val BOX_LINE: Color = Color.rgb(58, 95, 158, 0.75)
        val BOX_FILL: Color = Color.rgb(58, 95, 158, 0.06)
        val HIGHLIGHT: Color = Color.rgb(255, 214, 0, 0.42)
        val BRACKET: Color = Color.rgb(58, 95, 158, 0.85)
    }
}
