package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.Box
import io.github.kvth.hiroi.BoxF
import io.github.kvth.hiroi.CharacterHit
import io.github.kvth.hiroi.Lookup
import io.github.kvth.hiroi.ReadingOrder
import io.github.kvth.hiroi.ResultBrief
import io.github.kvth.hiroi.ScreenBlock
import io.github.kvth.hiroi.anki.Furigana
import io.github.kvth.hiroi.anki.ScreenshotBox
import io.github.kvth.hiroi.anki.Screenshots
import io.github.kvth.hiroi.anki.YomitanNoteData
import io.github.kvth.hiroi.japanese.Japanese
import io.github.kvth.hiroi.marks.MarkSettings
import io.github.kvth.hiroi.settings.ActiveProfile
import io.github.kvth.hiroi.settings.SettingsBackup
import io.github.kvth.hiroi.translation.ScreenTranslation
import io.github.kvth.hiroi.translation.TranslatedBoxes
import javafx.animation.PauseTransition
import javafx.application.Platform
import javafx.geometry.Insets
import javafx.geometry.Pos
import javafx.geometry.Rectangle2D
import javafx.geometry.Side
import javafx.geometry.VPos
import javafx.scene.Scene
import javafx.scene.canvas.Canvas
import javafx.scene.control.Button
import javafx.scene.control.ContextMenu
import javafx.scene.control.Label
import javafx.scene.control.Menu
import javafx.scene.control.MenuButton
import javafx.scene.control.MenuItem
import javafx.scene.control.RadioMenuItem
import javafx.scene.control.SeparatorMenuItem
import javafx.scene.control.TextInputDialog
import javafx.scene.control.ToggleButton
import javafx.scene.control.ToggleGroup
import javafx.scene.control.Tooltip
import javafx.scene.effect.DropShadow
import javafx.scene.image.ImageView
import javafx.scene.input.ClipboardContent
import javafx.scene.input.KeyCode
import javafx.scene.input.KeyCombination
import javafx.scene.input.MouseButton
import javafx.scene.input.MouseEvent
import javafx.scene.input.ScrollEvent
import javafx.scene.input.ZoomEvent
import javafx.scene.layout.HBox
import javafx.scene.layout.Pane
import javafx.scene.layout.Priority
import javafx.scene.layout.VBox
import javafx.scene.paint.Color
import javafx.scene.text.Font
import javafx.scene.text.FontWeight
import javafx.scene.text.Text
import javafx.scene.text.TextAlignment
import javafx.scene.text.TextFlow
import javafx.stage.Stage
import javafx.stage.StageStyle
import javafx.util.Duration
import java.awt.image.BufferedImage
import java.util.concurrent.Executors
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/**
 * A screenshot (or a picture opened) with the text OCR reads in it, as the app's overlay over a
 * screenshot: each block outlined, a click on a character looks up the word there and shows its
 * results beside it, a drag marks an area to read again from it alone. A screenshot is shown
 * full screen on [screen], frozen as it was; a picture in a window of its own. Esc closes the
 * results, then the overlay; ← and → step through the words, on into the next block in reading
 * order ([ReadingOrder]); 文A (T) translates the block, the toolbar's 文A (Shift+T) every block,
 * drawn over it, and a right click on a block just that one. Join (J) joins the blocks clicked
 * next onto the block in the results. The wheel zooms in on the picture, a drag outside the
 * blocks then moves it. Resting the mouse on a word shows it in short ([ResultBrief]). As on the
 * phone, Furigana, Brackets and Marks (the toolbar, or F, B and M) draw the readings over the
 * words' kanji, a bracket under each word and the words you have in Anki in their rules' colours.
 *
 * [blocks]: what a saved screen says it has; null to read [image] with OCR. [app]: the app whose
 * window was in front ([ActiveApp]), whose profile it uses, as the phone's overlay uses the
 * profile of the app it's over.
 */
class Overlay(
    private val image: BufferedImage,
    private val screen: Rectangle2D?,
    private val title: String,
    blocks: List<ScreenBlock>? = null,
    private val app: String? = null,
    private val onClosed: (Overlay) -> Unit = {},
) {
    /** The profile of [app], in use while this overlay is the one in front; before the results, which read its settings */
    private val profile = Desktop.profiles.forApp(app)
    private val profileUse = ActiveProfile.use(profile)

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
    private val joinHint = Label("Click the blocks to join onto this one, in the order they're read; ✓ or Esc when done.").apply {
        styleClass += "panel-message"
        isWrapText = true
        isVisible = false
        isManaged = false
    }
    private val joinButton = Button("Join").apply { tooltip = Tooltip("Join other blocks onto this one (J)"); setOnAction { setJoining(!joining) } }
    private val shareButton = Button("Share").apply { tooltip = Tooltip("The word, its sentence, the block or its translation: copy it or send it to DeepL, ChatGPT…") }

    /** The blocks' translations, by their text, as the services gave them, and why they didn't */
    private val translations = HashMap<String, String>()
    private val translationErrors = HashMap<String, String>()
    private val translating = HashSet<String>()
    private val translator = Executors.newFixedThreadPool(3) { Thread(it, "hiroi-translate").apply { isDaemon = true } }

    /** Which blocks show their translation over them: every one with Translate on, else those right clicked */
    private val translatedBoxes = TranslatedBoxes()
    private var translationErrorShown = false

    private val panel = VBox().apply {
        styleClass += "results-panel"
        effect = DropShadow(18.0, Color.rgb(0, 0, 0, 0.35))
        isVisible = false
        val copy = Button("Copy").apply { tooltip = Tooltip("Copy the block's text (Ctrl+C)"); setOnAction { copyBlock() } }
        val translate = Button("文A").apply { tooltip = Tooltip("Translate the block (T)"); setOnAction { toggleTranslation() } }
        val close = Button("✕").apply { tooltip = Tooltip("Close the results (Esc)"); setOnAction { hidePanel() } }
        shareButton.setOnAction { showShareMenu() }
        // The buttons as wide as their names, the text cut short instead
        listOf(translate, shareButton, joinButton, copy, close).forEach { it.minWidth = javafx.scene.layout.Region.USE_PREF_SIZE }
        panelText.minWidth = 0.0
        val head = HBox(6.0, panelText, translate, shareButton, joinButton, copy, close).apply { alignment = Pos.CENTER_LEFT; padding = Insets(6.0, 4.0, 6.0, 2.0) }
        HBox.setHgrow(panelText, Priority.ALWAYS)
        VBox.setVgrow(results.web, Priority.ALWAYS)
        children.addAll(head, joinHint, panelTranslation, panelMessage, results.web)
        padding = Insets(0.0, 4.0, 8.0, 10.0)
    }

    /** The word under the mouse in short, beside it */
    private val briefHead = TextFlow().apply { isMouseTransparent = true }
    private val briefText = Label().apply { styleClass += "brief-text"; isWrapText = true; isMouseTransparent = true }
    private val brief = VBox(2.0, briefHead, briefText).apply {
        styleClass += "brief"
        isVisible = false
        isMouseTransparent = true
        maxWidth = BRIEF_WIDTH
        effect = DropShadow(12.0, Color.rgb(0, 0, 0, 0.3))
    }
    private val briefTimer = PauseTransition(Duration.millis(BRIEF_DELAY_MS))

    /** The word the brief is for, or waits to look up: its block and where in its text it is */
    private var briefFor: ScreenBlock? = null
    private var briefOffset = -1
    private var briefWord: Pair<Int, Int>? = null
    private val occurrenceBased by lazy { Desktop.dictionaries.enabledDictionaries().filter { it.frequencyMode == "occurrence-based" }.mapTo(HashSet()) { it.title } }
    private val languages by lazy { ResultBrief.languages(Desktop.dictionaries, Desktop.dictionarySettings()) }

    /** Furigana, brackets and marks over each block ([ScreenDecor]), and the blocks' words as the dictionaries split them */
    private var decor: Map<ScreenBlock, ScreenDecor> = emptyMap()
    private val parsed = HashMap<String, List<List<Furigana.Segment>>>()
    private var decorGeneration = 0
    private var marksTappedOnly = false
    private var markStyle = "background"
    private var markOpacity = 35
    private val onMarksSynced: () -> Unit = { refreshDecor() }

    private val translateAllButton = ToggleButton("文A").apply {
        tooltip = Tooltip("Translate every block, drawn over it (Shift+T); a right click on a block translates just that one")
        isFocusTraversable = false
        setOnAction { toggleScreenTranslation() }
    }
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
    private val profileButton = MenuButton(Desktop.profiles.get(profile)?.name ?: "Profile").apply {
        tooltip = Tooltip("The profile for ${app ?: "this screen"}: its settings, dictionaries and words from Anki")
        isFocusTraversable = false
        setOnShowing { fillProfileMenu(this) }
        items += MenuItem()
    }
    private val toolbar = HBox(
        4.0, translateAllButton, furiganaButton, bracketsButton, marksButton, profileButton,
        Button("✕").apply { tooltip = Tooltip("Close (Esc)"); setOnAction { close() } },
    ).apply {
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

    /** The blocks joined by hand, each with the blocks it was joined from, in their order */
    private val parts = HashMap<ScreenBlock, List<ScreenBlock>>()
    private var joining = false

    /** The block looked up in, the word found there (start and end in its text) and what the lookup gave */
    private var current: ScreenBlock? = null
    private var word: Pair<Int, Int>? = null
    private var lastOutcome: Lookup? = null

    /** Where the arrows step on from: the word found, or where the lookup was if it found none */
    private var at: Pair<Int, Int>? = null

    /** Where the picture is shown: [scale] times as big, its top left at ([dx], [dy]); [zoom] times as big as it fits */
    private var scale = 1.0
    private var dx = 0.0
    private var dy = 0.0
    private var fitScale = 1.0
    private var zoom = 1.0

    /** A drag marking an area, in the view's coordinates, or moving the picture zoomed in ([panning]) */
    private var pressed: Pair<Double, Double>? = null
    private var dragged: Pair<Double, Double>? = null
    private var panning = false
    private var closed = false

    init {
        imageView.isPreserveRatio = false
        imageView.isSmooth = true
        root.children.addAll(imageView, canvas, status, panel, brief, toolbar, toastLabel)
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
        canvas.addEventHandler(MouseEvent.MOUSE_PRESSED) { e ->
            hideBrief()
            if (e.button == MouseButton.SECONDARY) return@addEventHandler
            pressed = e.x to e.y
            dragged = null
            // Zoomed in, a drag outside the blocks moves the picture, as does one with the middle button; Shift marks an area anyway
            panning = e.button == MouseButton.MIDDLE || (zoom > 1.0 && !e.isShiftDown && blockAt(e.x, e.y) == null)
        }
        canvas.addEventHandler(MouseEvent.MOUSE_DRAGGED) { e ->
            val start = pressed ?: return@addEventHandler
            if (panning) {
                val last = dragged ?: start
                pan(e.x - last.first, e.y - last.second)
                dragged = e.x to e.y
                return@addEventHandler
            }
            if (dragged != null || abs(e.x - start.first) + abs(e.y - start.second) > DRAG) { dragged = e.x to e.y; draw() }
        }
        canvas.addEventHandler(MouseEvent.MOUSE_RELEASED) { e ->
            if (e.button == MouseButton.SECONDARY) return@addEventHandler rightClick(e.x, e.y)
            val start = pressed ?: return@addEventHandler
            val end = dragged
            val wasPanning = panning
            pressed = null
            dragged = null
            panning = false
            when {
                end != null && wasPanning -> {}
                end != null -> readArea(start, end)
                e.button != MouseButton.PRIMARY -> {}
                e.clickCount == 2 && blockAt(e.x, e.y) == null -> zoomAt(if (zoom > 1.0) 1.0 / zoom else DOUBLE_CLICK_ZOOM, e.x, e.y)
                else -> clickAt(e.x, e.y)
            }
        }
        canvas.addEventHandler(MouseEvent.MOUSE_MOVED) { e -> hover(e.x, e.y) }
        canvas.addEventHandler(MouseEvent.MOUSE_EXITED) { hideBrief() }
        canvas.addEventHandler(ScrollEvent.SCROLL) { e ->
            if (e.deltaY == 0.0) return@addEventHandler
            hideBrief()
            zoomAt(if (e.deltaY > 0) WHEEL_ZOOM else 1 / WHEEL_ZOOM, e.x, e.y)
            e.consume()
        }
        canvas.addEventHandler(ZoomEvent.ZOOM) { e -> zoomAt(e.zoomFactor, e.x, e.y); e.consume() }

        val scene = Scene(root, screen?.width ?: 1280.0, screen?.height ?: 800.0)
        Theme.style(scene)
        scene.setOnKeyPressed { e ->
            hideBrief()
            when {
                e.code == KeyCode.ESCAPE -> when {
                    joining -> setJoining(false)
                    panel.isVisible -> hidePanel()
                    else -> close()
                }
                // In the results, the arrows scroll them
                e.code == KeyCode.RIGHT && !results.web.isFocused -> step(true)
                e.code == KeyCode.LEFT && !results.web.isFocused -> step(false)
                e.code == KeyCode.C && e.isShortcutDown && !results.web.isFocused -> copyBlock()
                e.code == KeyCode.R && !e.isShortcutDown -> readAll()
                e.code == KeyCode.T && e.isShiftDown && !e.isShortcutDown -> toggleScreenTranslation()
                e.code == KeyCode.T && !e.isShortcutDown && panel.isVisible -> toggleTranslation()
                e.code == KeyCode.J && !e.isShortcutDown && panel.isVisible -> setJoining(!joining)
                e.code == KeyCode.F && !e.isShortcutDown -> furiganaButton.isSelected = !furiganaButton.isSelected
                e.code == KeyCode.B && !e.isShortcutDown -> bracketsButton.isSelected = !bracketsButton.isSelected
                e.code == KeyCode.M && !e.isShortcutDown && !marksButton.isDisable -> marksButton.isSelected = !marksButton.isSelected
                (e.code == KeyCode.PLUS || e.code == KeyCode.EQUALS || e.code == KeyCode.ADD) && !results.web.isFocused -> zoomAt(WHEEL_ZOOM, root.width / 2, root.height / 2)
                (e.code == KeyCode.MINUS || e.code == KeyCode.SUBTRACT) && !results.web.isFocused -> zoomAt(1 / WHEEL_ZOOM, root.width / 2, root.height / 2)
                (e.code == KeyCode.DIGIT0 || e.code == KeyCode.NUMPAD0) && !results.web.isFocused -> zoomAt(1.0 / zoom, root.width / 2, root.height / 2)
                else -> return@setOnKeyPressed
            }
            e.consume()
        }
        stage.scene = scene
        stage.title = title
        stage.icons += HiroiApp.icons
        stage.focusedProperty().addListener { _, _, focused -> if (focused && !closed) profileUse.resume() }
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
        briefTimer.stop()
        translator.shutdownNow()
        results.close()
        stage.close()
        profileUse.release()
        onClosed(this)
    }

    /** The picture fit into the window, as big as it goes, or as far zoomed in as it was */
    private fun layout() {
        val w = root.width.takeIf { it > 0 } ?: return
        val h = root.height.takeIf { it > 0 } ?: return
        fitScale = min(w / image.width, h / image.height)
        if (zoom <= 1.0) {
            zoom = 1.0
            scale = fitScale
            dx = (w - image.width * scale) / 2
            dy = (h - image.height * scale) / 2
        } else {
            scale = fitScale * zoom
            clampPan()
        }
        canvas.width = w
        canvas.height = h
        status.autosize()
        status.relocate((w - status.width) / 2, 24.0)
        toastLabel.autosize()
        toastLabel.relocate((w - toastLabel.width) / 2, h - toastLabel.height - 40)
        toolbar.autosize()
        toolbar.relocate(w - toolbar.width - 16, 16.0)
        showView()
    }

    /** The part of the picture that shows, where it shows, with the blocks over it */
    private fun showView() {
        val w = root.width
        val h = root.height
        val left = max(0.0, -dx / scale)
        val top = max(0.0, -dy / scale)
        val right = min(image.width.toDouble(), (w - dx) / scale)
        val bottom = min(image.height.toDouble(), (h - dy) / scale)
        if (right > left && bottom > top) {
            imageView.viewport = Rectangle2D(left, top, right - left, bottom - top)
            imageView.fitWidth = (right - left) * scale
            imageView.fitHeight = (bottom - top) * scale
            imageView.relocate(dx + left * scale, dy + top * scale)
        }
        if (panel.isVisible) placePanel()
        draw()
    }

    // ---- Zooming -------------------------------------------------------------------------------

    /** Zoomed in [factor] times more around view point ([x], [y]), which stays where it is; never smaller than it fits */
    private fun zoomAt(factor: Double, x: Double, y: Double) {
        val next = (zoom * factor).coerceIn(1.0, MAX_ZOOM)
        if (next == zoom) return
        val (px, py) = toPicture(x, y)
        zoom = next
        scale = fitScale * zoom
        dx = x - px * scale
        dy = y - py * scale
        if (zoom <= 1.0) layout() else { clampPan(); showView() }
    }

    private fun pan(byX: Double, byY: Double) {
        if (zoom <= 1.0) return
        dx += byX
        dy += byY
        clampPan()
        showView()
    }

    /** The picture kept over the window where it's bigger, in its middle where it's smaller */
    private fun clampPan() {
        val w = root.width
        val h = root.height
        val iw = image.width * scale
        val ih = image.height * scale
        dx = if (iw <= w) (w - iw) / 2 else dx.coerceIn(w - iw, 0.0)
        dy = if (ih <= h) (h - ih) / 2 else dy.coerceIn(h - ih, 0.0)
    }

    /** Zoomed in, the picture moved just so far that [block]'s characters [start] to [end] show, with a little room */
    private fun reveal(block: ScreenBlock, start: Int, end: Int) {
        if (zoom <= 1.0) return
        val area = areaOf(block, start, end)
        val room = REVEAL_ROOM
        val left = dx + area.left * scale
        val right = dx + area.right * scale
        val top = dy + area.top * scale
        val bottom = dy + area.bottom * scale
        var byX = 0.0
        var byY = 0.0
        if (left < room) byX = room - left else if (right > root.width - room) byX = root.width - room - right
        if (top < room) byY = room - top else if (bottom > root.height - room) byY = root.height - room - bottom
        if (byX != 0.0 || byY != 0.0) pan(byX, byY)
    }

    /** Around [block]'s characters [start] to [end], in the picture's pixels; its box if it doesn't know where they are */
    private fun areaOf(block: ScreenBlock, start: Int, end: Int): BoxF {
        val boxes = (start until end).mapNotNull { block.characters?.getOrNull(block.textOffset + it) }
        return if (boxes.isEmpty()) block.bounds.toBoxF() else BoxF(boxes.minOf { it.left }, boxes.minOf { it.top }, boxes.maxOf { it.right }, boxes.maxOf { it.bottom })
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
        parts.clear()
        current = null
        word = null
        setJoining(false)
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
                    requestTranslations()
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
                    requestTranslations()
                    if (found.isEmpty()) toast("No Japanese text found there")
                    else if (found.size == 1) lookUp(found.single(), 0)
                }.onFailure { log("OCR failed", it); toast("OCR failed: ${it.message}") }
                draw()
            }
        }
    }

    // ---- Looking up ------------------------------------------------------------------------------

    /** The blocks a block was joined from, or itself */
    private fun partsOf(block: ScreenBlock): List<ScreenBlock> = parts[block] ?: listOf(block)

    /** The smallest block with a part at picture point ([px], [py]) */
    private fun blockIn(px: Double, py: Double): ScreenBlock? =
        blocks.orEmpty().filter { b -> partsOf(b).any { it.bounds.contains(px.toInt(), py.toInt()) } }.minByOrNull { it.bounds.width.toLong() * it.bounds.height }

    /** The block at view point ([x], [y]): the translation drawn over one there, else the smallest one with a part there */
    private fun blockAt(x: Double, y: Double): ScreenBlock? {
        val (px, py) = toPicture(x, y)
        return translatedAt(px, py) ?: blockIn(px, py)
    }

    private fun clickAt(x: Double, y: Double) {
        val (px, py) = toPicture(x, y)
        val list = blocks ?: return
        val translated = translatedAt(px, py)
        val block = translated ?: blockIn(px, py)
            ?: list.minByOrNull { distance(it.bounds, px, py) }?.takeIf { distance(it.bounds, px, py) < NEAR / scale }
        if (block == null) return if (joining) setJoining(false) else hidePanel()
        if (joining) return joinBlock(block)
        val offset = if (translated != null) 0 else characterAt(block, px, py) ?: 0
        lookUp(block, offset)
    }

    /** Where in [block]'s text the character at picture point ([px], [py]) is, if it knows where its characters are */
    private fun characterAt(block: ScreenBlock, px: Double, py: Double): Int? =
        block.characters?.let { CharacterHit.at(it, px.toFloat(), py.toFloat()) }?.minus(block.textOffset)?.takeIf { it in block.text.indices }

    /** A right click: on a block, its translation drawn over it, or its text again; elsewhere it closes the overlay */
    private fun rightClick(x: Double, y: Double) {
        pressed = null
        dragged = null
        val block = blockAt(x, y) ?: return close()
        translatedBoxes.hold(block.text)
        translationErrorShown = false
        translationErrors.remove(block.text)
        requestTranslations()
        if (block == current && panel.isVisible && translatedBoxes.shows(block.text)) showTranslation(block)
        draw()
    }

    private fun lookUp(block: ScreenBlock, offset: Int) {
        current = block
        at = offset to offset + 1
        results.lookUp(block.text, offset, this) { outcome -> show(block, outcome) }
    }

    private fun show(block: ScreenBlock, outcome: Lookup) {
        if (closed) return
        shown++
        lastOutcome = outcome
        panelText.text = block.text
        when (outcome) {
            is Lookup.Message -> {
                word = null
                panelMessage.text = outcome.text
                showResultsArea(message = true)
            }
            is Lookup.Found -> {
                word = outcome.result.start to outcome.result.end
                at = word
                showResultsArea(message = false)
                results.show(outcome)
                reveal(block, outcome.result.start, outcome.result.end)
            }
        }
        val shownBefore = panel.isVisible && panelTranslation.isVisible
        panel.isVisible = true
        if (shownBefore || Desktop.translation().auto || translatedBoxes.shows(block.text)) showTranslation(block) else hideTranslation()
        placePanel()
        draw()
    }

    /** The results or the message under the panel's text; neither while joining, so the panel covers fewer blocks */
    private fun showResultsArea(message: Boolean) {
        panelMessage.isVisible = message && !joining
        panelMessage.isManaged = panelMessage.isVisible
        results.web.isVisible = !message && !joining
        results.web.isManaged = results.web.isVisible
    }

    // ---- Moving through the words -----------------------------------------------------------------

    /**
     * The next word, or the one before: the words as the dictionaries split the text, as for its
     * furigana, punctuation skipped. Past a block's last word on to the next block's first, in
     * reading order ([ReadingOrder]), and before its first back to the last of the one before, so
     * a page or a manga's speech bubbles read through with the arrows. At the screen's first or
     * last word the word stays.
     */
    private fun step(next: Boolean) {
        val block = current ?: return
        val from = at ?: (0 to 0)
        stepFrom(block, from, next, 0, block to from.first)
    }

    /**
     * The word after [from] in [block], or before it, looked up; one the dictionaries don't have
     * (a particle a small dictionary lacks) is passed over, so the arrows go from word to word.
     */
    private fun stepFrom(block: ScreenBlock, from: Pair<Int, Int>, next: Boolean, hops: Int, origin: Pair<ScreenBlock, Int>) {
        val (start, end) = from
        wordsOf(block) { words ->
            if (closed || current != block) return@wordsOf
            if (words == null) {
                // Without the words (no dictionaries): by the lookup's own ends
                val offset = if (next) end else start - 1
                if (offset in block.text.indices) lookUp(block, offset)
                return@wordsOf
            }
            val inBlock = if (next) words.firstOrNull { it.first >= end && it.first > start } else words.lastOrNull { it.first < start }
            if (inBlock != null) stepTo(block, inBlock, next, hops, origin) else stepBlock(block, next, hops, origin)
        }
    }

    /** On to the first word of the block after [from] in reading order, or the last of the one before; [origin]: the word the arrow was pressed on */
    private fun stepBlock(from: ScreenBlock, next: Boolean, hops: Int, origin: Pair<ScreenBlock, Int>) {
        val list = blocks.orEmpty().filter { it.hasJapanese() }
        val index = list.indexOf(from).takeIf { it >= 0 } ?: return
        val items = list.map { ReadingOrder.Item(it.bounds, ScreenDecor.isVertical(it)) }
        val other = ReadingOrder.step(items, index, next)?.let(list::get)
        if (other == null) {
            toast(if (next) "The screen's last word" else "The screen's first word")
            // Passed over words to the end: back to the word it was on
            if (hops > 0) lookUp(origin.first, origin.second)
            return
        }
        wordsOf(other) { words ->
            if (closed || current != from) return@wordsOf
            val target = if (next) words?.firstOrNull() else words?.lastOrNull()
            if (target == null) lookUp(other, if (next) 0 else (other.text.length - 1).coerceAtLeast(0))
            else stepTo(other, target, next, hops, origin)
        }
    }

    /** [word] of [block] looked up, stepped to; if the dictionaries don't have it, on past it */
    private fun stepTo(block: ScreenBlock, word: Pair<Int, Int>, next: Boolean, hops: Int, origin: Pair<ScreenBlock, Int>) {
        current = block
        results.lookUp(block.text, word.first, this) { outcome ->
            if (outcome is Lookup.Message && hops < MAX_HOPS) return@lookUp stepFrom(block, word, next, hops + 1, origin)
            at = word.first to word.first + 1
            show(block, outcome)
        }
    }

    /** [block]'s words with Japanese in them (start and end in its text), as the dictionaries split it; null if it can't be split */
    private fun wordsOf(block: ScreenBlock, onWords: (List<Pair<Int, Int>>?) -> Unit) {
        parsed[block.text]?.let { return onWords(BlockWords.of(block.text, it)) }
        results.parse(block.text) { segments ->
            parsed[block.text] = segments
            onWords(BlockWords.of(block.text, segments))
        }
    }

    // ---- Joining blocks ----------------------------------------------------------------------------

    /**
     * Join, in the panel: a click on another block joins it onto the end of the panel's
     * ([joinBlock]), and the next onto that, until Join (a ✓ meanwhile) is clicked again, Esc, or
     * a click outside the blocks. The other blocks have a + at their corner, and the panel has
     * only the text and the translation meanwhile, not the results, to cover fewer of them.
     */
    private fun setJoining(on: Boolean) {
        if (joining == on || (on && (current == null || !panel.isVisible))) return
        joining = on
        joinButton.text = if (on) "✓" else "Join"
        joinButton.tooltip = Tooltip(if (on) "Done joining (Esc)" else "Join other blocks onto this one (J)")
        joinHint.isVisible = on
        joinHint.isManaged = on
        showResultsArea(message = lastOutcome is Lookup.Message)
        draw()
    }

    /**
     * A block clicked while joining: joined onto the end of the panel's, as one block
     * ([BlockJoin.join]), which the panel then shows, with the word looked up in it again, so its
     * sentence goes on into the block joined; translated if either was. Blocks stay joined until
     * the screen is read again.
     */
    private fun joinBlock(block: ScreenBlock) {
        val shown = current ?: return
        if (block == shown) return
        val joined = BlockJoin.join(shown, block)
        parts[joined] = partsOf(shown) + partsOf(block)
        parts.remove(shown)
        parts.remove(block)
        blocks = blocks.orEmpty().flatMap { b -> if (b == shown) listOf(joined) else if (b == block) emptyList() else listOf(b) }
        translatedBoxes.madeFrom(joined.text, listOf(shown.text, block.text))
        refreshDecor()
        requestTranslations()
        lookUp(joined, word?.first ?: 0)
    }

    // ---- Translating -----------------------------------------------------------------------------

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
        // Tried again: a service may answer now
        translationErrors.remove(block.text)
        panelTranslation.text = "Translating…"
        translate(block.text)
    }

    /** [text] translated as one piece ([ScreenTranslation.source]), three at a time, then shown where it's wanted */
    private fun translate(text: String) {
        if (text in translations || text in translationErrors || !translating.add(text)) return
        translator.execute {
            val done = runCatching { ResultsView.translateOnline(ScreenTranslation.source(text)) }
            Platform.runLater {
                translating -= text
                if (closed) return@runLater
                done.onSuccess { translations[text] = it }.onFailure { translationErrors[text] = "Can't translate: ${it.message}" }
                if (current?.text == text && panelTranslation.isVisible) panelTranslation.text = translations[text] ?: translationErrors[text]
                if (done.isFailure && translatedBoxes.shows(text) && !translationErrorShown) {
                    translationErrorShown = true
                    toast(translationErrors[text].orEmpty().lineSequence().first())
                }
                updateTranslatingStatus()
                draw()
            }
        }
        updateTranslatingStatus()
    }

    /** Translate on the toolbar: every block's translation drawn over it, or none */
    private fun toggleScreenTranslation() {
        translatedBoxes.toggleAll()
        translateAllButton.isSelected = translatedBoxes.all
        translationErrorShown = false
        translationErrors.clear()
        requestTranslations()
        current?.let { if (panel.isVisible && translatedBoxes.shows(it.text)) showTranslation(it) }
        draw()
    }

    /** The blocks to show translated whose translation isn't there yet, sent off */
    private fun requestTranslations() {
        for (block in blocks.orEmpty()) if (block.hasJapanese() && translatedBoxes.shows(block.text)) translate(block.text)
        updateTranslatingStatus()
    }

    private fun updateTranslatingStatus() {
        val waiting = blocks.orEmpty().count { it.text in translating && translatedBoxes.shows(it.text) }
        if (waiting > 0) showStatus("Translating… $waiting") else if (status.text.startsWith("Translating")) showStatus(null)
    }

    /** The blocks' translations laid out over them, by block and translation */
    private val layouts = HashMap<Pair<ScreenBlock, String>, List<TranslatedText>>()

    /** [block]'s translation laid out over it: over all of it, or where its parts are apart (speech bubbles joined), each its share */
    private fun translatedLayout(block: ScreenBlock): List<TranslatedText>? {
        val translation = translations[block.text] ?: return null
        return layouts.getOrPut(block to translation) {
            val room = BoxF(0f, 0f, image.width.toFloat(), image.height.toFloat())
            val all = partsOf(block)
            val groups = BlockJoin.groups(all.map { TranslatedText.textArea(it) }).map { g -> g.map(all::get) }
            if (groups.size == 1) listOf(TranslatedText.of(all, translation, room))
            else ScreenTranslation.split(translation, groups.map { g -> g.sumOf { it.text.length } }).zip(groups)
                .filter { it.first.isNotBlank() }
                .map { (piece, group) -> TranslatedText.of(group, piece, room) }
        }
    }

    /** The block whose translation drawn over it has picture point ([px], [py]) */
    private fun translatedAt(px: Double, py: Double): ScreenBlock? = blocks.orEmpty().firstOrNull { b ->
        translatedBoxes.shows(b.text) && translatedLayout(b)?.any { val a = it.area; px >= a.left && px < a.right && py >= a.top && py < a.bottom } == true
    }

    // ---- Sharing ---------------------------------------------------------------------------------

    /**
     * Share, as the phone's: which text (the word, its sentence, the block, all blocks or the
     * block's translation), each to copy or to send to a share target ([ShareTargets]: DeepL,
     * ChatGPT…, links opened in the browser).
     */
    private fun showShareMenu() {
        val block = current ?: return
        val targets = ShareTargets.usable()
        fun short(text: String) = text.replace('\n', ' ').let { if (it.length > 18) it.take(17) + "…" else it }
        fun section(name: String, use: ((String) -> Unit) -> Unit) = Menu(name).apply {
            items += MenuItem("Copy").apply { setOnAction { use(::copy) } }
            if (targets.isNotEmpty()) items += SeparatorMenuItem()
            for (target in targets) items += MenuItem(target.name).apply { setOnAction { use { ShareTargets.send(target, it) } } }
        }
        val menu = ContextMenu()
        word?.let { (start, end) ->
            val wordText = block.text.substring(start, end)
            val (from, to) = YomitanNoteData.sentence(block.text, start, end)
            val sentence = block.text.substring(from, to)
            menu.items += section("Word: ${short(wordText)}") { it(wordText) }
            if (sentence != wordText) menu.items += section("Sentence: ${short(sentence)}") { it(sentence) }
        }
        menu.items += section("Block: ${short(block.text)}") { it(block.text) }
        val all = allText()
        if (all != block.text) menu.items += section("All blocks") { it(all) }
        menu.items += section(translations[block.text]?.let { "Translation: ${short(it)}" } ?: "Translation") { withTranslation(block, it) }
        shareMenu = menu
        menu.show(shareButton, Side.BOTTOM, 0.0, 0.0)
    }

    /** Every block's text, in reading order, each once */
    private fun allText(): String {
        val list = blocks.orEmpty().filter { it.hasJapanese() }
        val order = ReadingOrder.of(list.map { ReadingOrder.Item(it.bounds, ScreenDecor.isVertical(it)) })
        return order.map { list[it].text }.distinct().joinToString("\n")
    }

    /** [block]'s translation for [use], translated first if it isn't yet */
    private fun withTranslation(block: ScreenBlock, use: (String) -> Unit) {
        translations[block.text]?.let { return use(it) }
        toast("Translating…")
        background {
            val done = runCatching { ResultsView.translateOnline(ScreenTranslation.source(block.text)) }
            Platform.runLater {
                if (closed) return@runLater
                done.onSuccess { translations[block.text] = it; use(it) }.onFailure { toast("Can't translate: ${it.message}") }
            }
        }
    }

    private fun copy(text: String) {
        javafx.scene.input.Clipboard.getSystemClipboard().setContent(ClipboardContent().apply { putString(text) })
        toast("Copied")
    }

    private fun copyBlock() {
        copy(current?.text ?: return)
    }

    // ---- Profiles --------------------------------------------------------------------------------

    /**
     * The toolbar's profile menu, as the phone's Profile: which profile the app in front uses,
     * or a new one for it (a copy of this one, named after the app); the overlay then opens
     * again with that profile's settings.
     */
    private fun fillProfileMenu(button: MenuButton) {
        val profiles = Desktop.profiles
        button.items.clear()
        if (app == null || app == ActiveApp.HIROI) {
            button.items += MenuItem(if (app == null) "Hiroi can't tell which app is in front here, so every screen uses the profile in use" else "Hiroi's own window uses the profile in use").apply { isDisable = true }
            return
        }
        button.items += MenuItem("For $app:").apply { isDisable = true }
        val group = ToggleGroup()
        for (p in profiles.list()) {
            button.items += RadioMenuItem(p.name + if (p.id == profiles.default) "  (in use)" else "").apply {
                toggleGroup = group
                isSelected = p.id == profile
                setOnAction {
                    if (p.id == profile) return@setOnAction
                    // The default profile: no other one lists the app
                    if (p.id == profiles.default) profiles.list().filter { app in it.apps }.forEach { profiles.setApps(it.id, it.apps - app) }
                    else profiles.setApps(p.id, p.apps + app)
                    reopen()
                }
            }
        }
        button.items += SeparatorMenuItem()
        button.items += MenuItem("New profile for $app…").apply {
            setOnAction {
                val name = TextInputDialog(app.substringAfterLast('.').replaceFirstChar(Char::uppercase)).apply {
                    initOwner(stage)
                    headerText = null
                    this.title = "New profile, a copy of ${profiles.get(profile)?.name}"
                }.showAndWait().orElse(null)?.trim()?.takeIf { it.isNotEmpty() } ?: return@setOnAction
                val p = profiles.add(name)
                for (file in SettingsBackup.FILES) Desktop.profileStore(file, p.id).edit().clear().putAll(Desktop.profileStore(file, profile).all).apply()
                Desktop.dictionaries.copyProfile(profile, p.id)
                profiles.setApps(p.id, setOf(app))
                reopen()
            }
        }
    }

    /** This screen again in an overlay of its own, with the profile its app has now */
    private fun reopen() {
        val list = blocks
        close()
        HiroiApp.app.overlay(image, screen, title, list, app)
    }

    // ---- The word under the mouse in short ---------------------------------------------------------

    /**
     * The mouse resting on a word: it's looked up after a moment, not counted as looked up, and
     * shown in short beside it ([ResultBrief]), as the phone's panel shows the word under a finger
     * sliding over the text. Not over the word the results show, nor while joining or dragging.
     */
    private fun hover(x: Double, y: Double) {
        if (pressed != null || joining || !Desktop.desktop.getBoolean(KEY_BRIEF, true)) return hideBrief()
        val (px, py) = toPicture(x, y)
        val block = blockIn(px, py)
        val offset = block?.let { characterAt(it, px, py) }
        if (block == null || offset == null || translatedBoxes.shows(block.text) || !Japanese.isJapanese(block.text[offset])) return hideBrief()
        val shown = word
        if (panel.isVisible && block == current && shown != null && offset in shown.first until shown.second) return hideBrief()
        val known = briefWord
        if (block == briefFor && known != null && offset in known.first until known.second) return
        if (block == briefFor && offset == briefOffset) return
        briefFor = block
        briefOffset = offset
        briefTimer.setOnFinished {
            results.lookUpBrief(block.text, offset) { outcome ->
                if (closed || briefFor != block || briefOffset != offset) return@lookUpBrief
                if (outcome is Lookup.Found) showBrief(block, outcome) else hideBrief(keepTarget = true)
            }
        }
        briefTimer.playFromStart()
    }

    private fun hideBrief(keepTarget: Boolean = false) {
        briefTimer.stop()
        if (!keepTarget) {
            results.cancelBrief()
            briefFor = null
            briefOffset = -1
        }
        if (brief.isVisible || briefWord != null) {
            brief.isVisible = false
            briefWord = null
            draw()
        }
    }

    /**
     * The word in short: its headword, its reading, a dot in its mark's colour and its rule's name
     * if it has one ([markOf]), its frequency rank in short (▮480, ▮12k), how it's conjugated, and its first
     * meanings, a line for each language; under the word's line, or over it where there's no room.
     */
    private fun showBrief(block: ScreenBlock, found: Lookup.Found) {
        val result = ResultBrief.of(found.result, occurrenceBased, languages) ?: return hideBrief(keepTarget = true)
        val start = found.result.start
        val end = found.result.end
        briefWord = start to end
        val mark = markOf(block, found)
        val secondary = Color.web(Theme.resultColors().secondary)
        val ink = Color.web(Theme.resultColors().text)
        briefHead.children.setAll(
            listOfNotNull(
                Text(result.headword).apply { font = Font.font(null, FontWeight.BOLD, 22.0); fill = ink },
                result.reading.takeIf { it.isNotEmpty() }?.let { Text("  $it").apply { font = Font.font(15.0); fill = secondary } },
                mark?.let { (color, _) -> Text("  ●").apply { font = Font.font(15.0); fill = argb(color, 1.0) } },
                mark?.second?.let { Text(" $it").apply { font = Font.font(13.0); fill = secondary } },
                result.rank?.let { Text("  ${shortRank(it)}").apply { font = Font.font(13.0); fill = secondary } },
            ),
        )
        val term = found.result.terms.firstOrNull()
        briefText.text = listOfNotNull(
            term?.inflections?.takeIf { it.isNotEmpty() }?.let { term.source + " « " + it.joinToString(" « ") },
        ).plus(
            // A line for each language, the others than English with their code (DE): JavaFX doesn't draw flags
            result.meanings.map { meaning -> listOfNotNull(meaning.label(flag = false), meaning.text).joinToString(" ") },
        ).joinToString("\n")
        briefText.isVisible = briefText.text.isNotEmpty()
        briefText.isManaged = briefText.isVisible
        brief.isVisible = true
        brief.applyCss()
        brief.autosize()
        val area = areaOf(block, start, end)
        val x = (dx + area.left * scale).coerceIn(MARGIN, max(MARGIN, root.width - MARGIN - brief.width))
        val below = dy + area.bottom * scale + 8
        val y = if (below + brief.height <= root.height - MARGIN) below else (dy + area.top * scale - 8 - brief.height).coerceAtLeast(MARGIN)
        brief.relocate(x, y)
        draw()
    }

    /**
     * The colour and name of the word's mark: its own rule's, as its Anki tag in the results has
     * it ([Lookup.Found.rule]), else the looked-up mark on just its characters in [block]. Not
     * any mark there: that may be on a part of the word (大 in 大麦) or a longer one.
     */
    private fun markOf(block: ScreenBlock, found: Lookup.Found): Pair<Int, String?>? =
        found.rule?.let { it.color to it.shortName }
            ?: decor[block]?.marks?.firstOrNull { it.rule == MarkSettings.LOOKED_UP && it.start == found.result.start && it.end == found.result.end }
                ?.let { it.color to "Looked up" }

    private fun hidePanel() {
        setJoining(false)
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
        val all = blocks.orEmpty()
        for (block in all) {
            val selected = block == current && panel.isVisible
            // A translation drawn over it has its own outline
            if (translatedBoxes.shows(block.text) && block.text in translations) continue
            val shapes = partsOf(block)
            for (part in shapes) {
                val b = part.bounds
                g.fill = BOX_FILL
                g.fillRoundRect(dx + b.left * scale - 2, dy + b.top * scale - 2, b.width * scale + 4, b.height * scale + 4, 6.0, 6.0)
                g.stroke = if (selected) ACCENT else BOX_LINE
                g.lineWidth = if (selected) 2.0 else 1.25
                g.strokeRoundRect(dx + b.left * scale - 2, dy + b.top * scale - 2, b.width * scale + 4, b.height * scale + 4, 6.0, 6.0)
            }
            if (shapes.size > 1) drawJoins(shapes, selected)
        }
        for ((b, d) in decor) if (!translatedBoxes.shows(b.text)) drawDecor(b, d)
        for (block in all) if (translatedBoxes.shows(block.text)) drawTranslation(block)
        if (joining) for (block in all) if (block != current) drawPlus(block)
        val block = current
        val found = word
        if (block != null && found != null && panel.isVisible && !translatedBoxes.shows(block.text)) highlight(block, found, HIGHLIGHT)
        val hovered = briefFor
        val briefRange = briefWord
        if (hovered != null && briefRange != null && brief.isVisible) highlight(hovered, briefRange, HOVER)
        val start = pressed
        val end = dragged
        if (start != null && end != null && !panning) {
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

    /** [block]'s characters [range] in [color] */
    private fun highlight(block: ScreenBlock, range: Pair<Int, Int>, color: Color) {
        val g = canvas.graphicsContext2D
        g.fill = color
        for (i in range.first until range.second) {
            val c = block.characters?.getOrNull(block.textOffset + i) ?: continue
            g.fillRect(dx + c.left * scale, dy + c.top * scale, (c.right - c.left) * scale, (c.bottom - c.top) * scale)
        }
    }

    /** A short dashed line from each part of a joined block to the next, where they're apart (speech bubbles) */
    private fun drawJoins(shapes: List<ScreenBlock>, selected: Boolean) {
        val g = canvas.graphicsContext2D
        val groups = BlockJoin.groups(shapes.map { it.bounds.toBoxF() })
        if (groups.size < 2) return
        val groupOf = IntArray(shapes.size).also { a -> groups.forEachIndexed { gi, members -> members.forEach { a[it] = gi } } }
        g.setLineDashes(5.0, 4.0)
        g.stroke = if (selected) ACCENT else BOX_LINE
        g.lineWidth = 1.5
        for (i in 0 until shapes.lastIndex) {
            if (groupOf[i] == groupOf[i + 1]) continue
            val a = shapes[i].bounds
            val b = shapes[i + 1].bounds
            val (ax, ay) = edgeToward(a, (b.left + b.right) / 2.0, (b.top + b.bottom) / 2.0)
            val (bx, by) = edgeToward(b, (a.left + a.right) / 2.0, (a.top + a.bottom) / 2.0)
            g.strokeLine(dx + ax * scale, dy + ay * scale, dx + bx * scale, dy + by * scale)
        }
        g.setLineDashes()
    }

    /** Where the line from [box]'s middle toward ([x], [y]) leaves it */
    private fun edgeToward(box: Box, x: Double, y: Double): Pair<Double, Double> {
        val cx = (box.left + box.right) / 2.0
        val cy = (box.top + box.bottom) / 2.0
        val ddx = x - cx
        val ddy = y - cy
        if (ddx == 0.0 && ddy == 0.0) return cx to cy
        val t = min(if (ddx != 0.0) box.width / 2.0 / abs(ddx) else Double.MAX_VALUE, if (ddy != 0.0) box.height / 2.0 / abs(ddy) else Double.MAX_VALUE).coerceAtMost(1.0)
        return cx + ddx * t to cy + ddy * t
    }

    /** While joining: a + at a block's top right corner, to say a click joins it */
    private fun drawPlus(block: ScreenBlock) {
        val g = canvas.graphicsContext2D
        val r = 9.0
        val x = dx + block.bounds.right * scale + 2
        val y = dy + block.bounds.top * scale - 2
        g.fill = ACCENT
        g.fillOval(x - r, y - r, 2 * r, 2 * r)
        g.stroke = Color.WHITE
        g.lineWidth = 2.0
        g.strokeLine(x - r / 2, y, x + r / 2, y)
        g.strokeLine(x, y - r / 2, x, y + r / 2)
    }

    /** [block]'s translation over it, on its text's background, in its colour; three dots on it until it's back */
    private fun drawTranslation(block: ScreenBlock) {
        val g = canvas.graphicsContext2D
        val laidOut = translatedLayout(block)
        if (laidOut == null) {
            if (block.text !in translating) return
            val look = block.look
            g.fill = look?.let { argb(it.background, 1.0) } ?: Color.WHITE
            g.textAlign = TextAlignment.CENTER
            g.textBaseline = VPos.CENTER
            for (part in partsOf(block)) {
                val b = part.bounds
                g.fill = look?.let { argb(it.background, 1.0) } ?: Color.WHITE
                g.fillRoundRect(dx + b.left * scale, dy + b.top * scale, b.width * scale, b.height * scale, 6.0, 6.0)
                g.fill = look?.let { argb(TranslatedText.readable(it.ink, it.background), 1.0) } ?: Color.rgb(26, 26, 26)
                g.font = Font.font(min(24.0, max(10.0, min(b.width, b.height) * scale * 0.5)))
                g.fillText("…", dx + (b.left + b.right) / 2.0 * scale, dy + (b.top + b.bottom) / 2.0 * scale)
            }
            return
        }
        val selected = block == current && panel.isVisible
        for (text in laidOut) {
            val a = text.area
            val x = dx + a.left * scale
            val y = dy + a.top * scale
            val w = a.width * scale
            val h = a.height * scale
            g.fill = argb(text.background, 1.0)
            g.fillRoundRect(x, y, w, h, 6.0, 6.0)
            g.stroke = if (selected) ACCENT else BOX_LINE
            g.lineWidth = if (selected) 2.0 else 1.0
            g.strokeRoundRect(x, y, w, h, 6.0, 6.0)
            val size = text.size * scale
            val lineHeight = text.lineHeight * scale
            g.font = TranslatedText.font(size)
            g.fill = argb(text.ink, 1.0)
            g.textBaseline = VPos.TOP
            val top = y + (h - text.lines.size * lineHeight) / 2
            for ((i, line) in text.lines.withIndex()) {
                val ly = top + i * lineHeight + (lineHeight - size) / 2
                if (text.centred) {
                    g.textAlign = TextAlignment.CENTER
                    g.fillText(line, x + w / 2, ly)
                } else {
                    g.textAlign = TextAlignment.LEFT
                    g.fillText(line, x + max(2.0, text.size * 0.15 * scale), ly)
                }
            }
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
            val size = (thickness * 0.42).coerceIn(8.0, 40.0 * zoom)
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

    // ---- For OverlaySnapshotTest ---------------------------------------------------------------------

    /** How many lookups were shown */
    internal var shown = 0
        private set
    internal val readBlocks: List<ScreenBlock>? get() = blocks
    internal val shownText: String? get() = current?.text?.takeIf { panel.isVisible }
    internal val shownWord: String? get() = word?.let { (start, end) -> current?.text?.substring(start, end) }
    internal val shownTranslation: String? get() = current?.text?.let { translations[it] }
    internal val briefShown: String? get() = if (brief.isVisible) (briefHead.children.joinToString("") { (it as Text).text } + "\n" + briefText.text) else null
    internal val zoomedIn: Double get() = zoom
    internal val profileInUse: Int get() = profile
    internal var shareMenu: ContextMenu? = null

    /** Where picture point ([px], [py]) shows */
    internal fun viewOf(px: Float, py: Float) = dx + px * scale to dy + py * scale

    internal fun mouse(type: javafx.event.EventType<MouseEvent>, x: Double, y: Double, button: MouseButton = MouseButton.NONE, clicks: Int = 1) =
        javafx.event.Event.fireEvent(canvas, MouseEvent(type, x, y, x, y, button, clicks, false, false, false, false, button == MouseButton.PRIMARY, false, button == MouseButton.SECONDARY, false, false, true, null))

    internal fun click(x: Double, y: Double, button: MouseButton = MouseButton.PRIMARY) {
        mouse(MouseEvent.MOUSE_PRESSED, x, y, button)
        mouse(MouseEvent.MOUSE_RELEASED, x, y, button)
    }

    internal fun scroll(x: Double, y: Double, up: Boolean) = javafx.event.Event.fireEvent(
        canvas,
        ScrollEvent(ScrollEvent.SCROLL, x, y, x, y, false, false, false, false, false, false, 0.0, if (up) 40.0 else -40.0, 0.0, 0.0, ScrollEvent.HorizontalTextScrollUnits.NONE, 0.0, ScrollEvent.VerticalTextScrollUnits.NONE, 0.0, 0, null),
    )

    internal fun key(code: KeyCode, shift: Boolean = false) =
        javafx.event.Event.fireEvent(stage.scene.root, javafx.scene.input.KeyEvent(javafx.scene.input.KeyEvent.KEY_PRESSED, "", "", code, shift, false, false, false))

    internal fun openShareMenu() = showShareMenu()

    internal fun snapshot(): javafx.scene.image.WritableImage = stage.scene.snapshot(null)

    companion object {
        /** The desktop setting for the word under the mouse in short, on unless turned off */
        const val KEY_BRIEF = "brief_under_mouse"

        /** A frequency rank in short, as the phone's: ▮480, ▮4.8k, ▮12k */
        fun shortRank(rank: Int): String = "▮" + when {
            rank < 1000 -> rank.toString()
            rank < 10_000 -> String.format(java.util.Locale.ROOT, "%.1fk", rank / 1000.0).replace(".0k", "k")
            else -> "${rank / 1000}k"
        }

        private const val DRAG = 8.0
        private const val NEAR = 12.0
        private const val MARGIN = 16.0
        private const val PANEL_WIDTH = 520.0
        private const val PANEL_HEIGHT = 900.0
        private const val CROP_MARGIN = 12
        private const val BRIEF_WIDTH = 380.0
        private const val BRIEF_DELAY_MS = 140.0
        private const val WHEEL_ZOOM = 1.25
        private const val DOUBLE_CLICK_ZOOM = 2.5
        private const val MAX_ZOOM = 8.0
        private const val REVEAL_ROOM = 60.0

        /** How many words the arrows pass over that the dictionaries don't have */
        private const val MAX_HOPS = 12
        private val ACCENT: Color = Color.rgb(58, 95, 158)
        private val BOX_LINE: Color = Color.rgb(58, 95, 158, 0.75)
        private val BOX_FILL: Color = Color.rgb(58, 95, 158, 0.06)
        private val HIGHLIGHT: Color = Color.rgb(255, 214, 0, 0.42)
        private val HOVER: Color = Color.rgb(255, 214, 0, 0.22)
        private val BRACKET: Color = Color.rgb(58, 95, 158, 0.85)
    }
}
