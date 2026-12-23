package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.Lookup
import io.github.kvth.hiroi.SearchSteps
import io.github.kvth.hiroi.dictionary.DictionaryDb
import io.github.kvth.hiroi.dictionary.DictionaryInfo
import io.github.kvth.hiroi.japanese.Japanese
import io.github.kvth.hiroi.japanese.Romaji
import io.github.kvth.hiroi.settings.ActiveProfile
import io.github.kvth.hiroi.settings.SettingsArchive
import javafx.animation.PauseTransition
import javafx.application.Platform
import javafx.collections.FXCollections
import javafx.geometry.Insets
import javafx.geometry.Pos
import javafx.scene.Node
import javafx.scene.Scene
import javafx.scene.control.Alert
import javafx.scene.control.Button
import javafx.scene.control.ButtonType
import javafx.scene.control.CheckBox
import javafx.scene.control.ChoiceBox
import javafx.scene.control.ComboBox
import javafx.scene.control.Label
import javafx.scene.control.ListCell
import javafx.scene.control.ListView
import javafx.scene.control.PasswordField
import javafx.scene.control.ProgressBar
import javafx.scene.control.ScrollPane
import javafx.scene.control.Tab
import javafx.scene.control.TabPane
import javafx.scene.control.TextField
import javafx.scene.input.Clipboard
import javafx.scene.input.ClipboardContent
import javafx.scene.input.KeyCode
import javafx.scene.input.TransferMode
import javafx.scene.layout.BorderPane
import javafx.scene.layout.GridPane
import javafx.scene.layout.HBox
import javafx.scene.layout.Priority
import javafx.scene.layout.Region
import javafx.scene.layout.StackPane
import javafx.scene.layout.VBox
import javafx.stage.FileChooser
import javafx.stage.Stage
import javafx.util.Duration
import javafx.util.StringConverter
import java.io.File
import java.util.concurrent.Executors

/**
 * Hiroi's window: Search, the Dictionaries, Anki, the Screen (how it's read, the shortcut, pictures)
 * and Settings (a backup from the phone). Closing it leaves Hiroi running for the shortcut.
 */
class MainWindow(private val app: HiroiApp) {
    /** The window's settings are the profile in use's (the default one), also while an overlay for another app's is open */
    private val profileUse = ActiveProfile.use(Desktop.profiles.default)
    private val stage = Stage()
    private val worker = Executors.newSingleThreadExecutor { Thread(it, "hiroi-window").apply { isDaemon = true } }
    private val toastLabel = Label().apply { styleClass += "overlay-toast"; isMouseTransparent = true; isVisible = false }
    private val toastTimer = PauseTransition(Duration.seconds(3.0)).apply { setOnFinished { toastLabel.isVisible = false } }

    private val searchField = TextField().apply { promptText = "Search: Japanese, romaji or a meaning"; styleClass += "search-field" }
    private val searchMessage = Label().apply { styleClass += "panel-message"; isWrapText = true; isVisible = false; isManaged = false }
    private val results = ResultsView({ stage }, toast = ::toast)
    private val steps = SearchSteps()

    /** Set while the search box's text is changed by Back or a tile, so the change isn't searched as typed */
    private var settingText = false

    private val dictionaryList = ListView<DictionaryInfo>()
    private val progress = ProgressBar().apply { maxWidth = Double.MAX_VALUE; isVisible = false; isManaged = false }
    private val progressText = Label().apply { isWrapText = true }
    private val dictionaryButtons = mutableListOf<Button>()

    private val tabs = TabPane()
    private val pages = SettingsPages({ stage }, ::toast)
    private val kanji by lazy { KanjiPane({ stage }, ::toast) }

    init {
        tabs.tabClosingPolicy = TabPane.TabClosingPolicy.UNAVAILABLE
        tabs.tabs.addAll(
            Tab("Search", searchPage()),
            Tab("Kanji").apply {
                // Made when it's first shown: its grid takes a moment
                selectedProperty().addListener { _, _, on -> if (on && content == null) content = kanji.node }
            },
            Tab("Dictionaries", dictionariesPage()),
            Tab("Anki", ankiPage()),
            Tab("Marks", ScrollPane(pages.marks()).apply { isFitToWidth = true }),
            Tab("Screen", screenPage()),
            Tab("Settings", settingsPage()),
        )
        val root = StackPane(tabs, toastLabel)
        StackPane.setAlignment(toastLabel, Pos.BOTTOM_CENTER)
        StackPane.setMargin(toastLabel, Insets(0.0, 0.0, 32.0, 0.0))
        val scene = Scene(root, 920.0, 760.0)
        Theme.style(scene)
        // Pictures and dictionaries dropped on the window
        scene.setOnDragOver { e -> if (e.dragboard.hasFiles()) e.acceptTransferModes(TransferMode.COPY); e.consume() }
        scene.setOnDragDropped { e ->
            val files = e.dragboard.files.orEmpty()
            val (zips, pictures) = files.partition { it.name.endsWith(".zip", true) }
            if (zips.isNotEmpty()) { tabs.selectionModel.select(1); importDictionaries(zips) }
            pictures.forEach(app::open)
            e.isDropCompleted = files.isNotEmpty()
            e.consume()
        }
        stage.scene = scene
        stage.focusedProperty().addListener { _, _, focused -> if (focused) profileUse.resume() }
        stage.title = "Hiroi"
        stage.icons += HiroiApp.icons
        stage.setOnCloseRequest {
            if (!toldStillRunning) notify(
                if (app.hasTray) "Hiroi keeps running in the tray for the shortcut" else "Hiroi keeps running for the shortcut: Quit is on its Settings page, or hiroi --quit",
            )
        }
        if (!Desktop.dictionaries.hasDictionaries()) tabs.selectionModel.select(1)
    }

    fun show() {
        stage.show()
        stage.toFront()
        if (tabs.selectionModel.selectedIndex == 0) searchField.requestFocus()
    }

    /** Asks for pictures or saved screens to read */
    fun openPicture() {
        val chooser = FileChooser().apply {
            title = "A picture or a saved screen"
            extensionFilters += FileChooser.ExtensionFilter("Pictures", "*.png", "*.jpg", "*.jpeg", "*.webp", "*.bmp", "*.gif")
        }
        chooser.showOpenMultipleDialog(stage)?.forEach(app::open)
    }

    fun search(text: String) {
        tabs.selectionModel.select(0)
        searchField.text = text
        searchField.positionCaret(text.length)
    }

    /** Each tab's page as a picture, for checking how they look (PageSnapshotTest) */
    internal fun snapshots(): Map<String, javafx.scene.image.WritableImage> = tabs.tabs.associate { tab ->
        tabs.selectionModel.select(tab)
        stage.scene.root.applyCss()
        stage.scene.root.layout()
        tab.text to stage.scene.snapshot(null)
    }

    /** Shows tab [name] and its page as a picture once laid out (PageSnapshotTest, after its page had time to load) */
    internal fun selectTab(name: String) = tabs.selectionModel.select(tabs.tabs.first { it.text == name })

    internal fun kanjiPane() = kanji

    internal fun snapshot(): javafx.scene.image.WritableImage {
        stage.scene.root.applyCss()
        stage.scene.root.layout()
        return stage.scene.snapshot(null)
    }

    fun error(text: String) {
        show()
        Alert(Alert.AlertType.ERROR, text, ButtonType.OK).apply { initOwner(stage); headerText = null; title = "Hiroi" }.show()
    }

    private var toldStillRunning = false

    /** A desktop notification (notify-send), once: for after the window is closed */
    private fun notify(text: String) {
        toldStillRunning = true
        if (!ScreenGrabber.onPath("notify-send")) return
        runCatching { ProcessBuilder("notify-send", "-a", "Hiroi", "-i", "io.github.kvth.hiroi", "Hiroi", text).start() }
    }

    fun toast(text: String) {
        toastLabel.text = text
        toastLabel.isVisible = true
        toastTimer.playFromStart()
    }

    // ---- Search ----------------------------------------------------------------------------------

    private fun searchPage(): Node {
        val delay = PauseTransition(Duration.millis(120.0)).apply { setOnFinished { runSearch() } }
        searchField.textProperty().addListener { _, _, _ -> if (!settingText) delay.playFromStart() }
        searchField.setOnKeyPressed { e -> if (e.code == KeyCode.ESCAPE) searchField.clear() }
        // A tile's tap searches its word, only it, as on the phone
        results.onTileSearch = { expression, reading -> Platform.runLater { searchWord(expression, reading) } }
        val back = Button("←").apply {
            tooltip = javafx.scene.control.Tooltip("Back (Alt+←)")
            setOnAction { back() }
        }
        HBox.setHgrow(searchField, Priority.ALWAYS)
        VBox.setVgrow(results.web, Priority.ALWAYS)
        val page = VBox(8.0, HBox(8.0, back, searchField).apply { alignment = Pos.CENTER_LEFT }, searchMessage, results.web).apply { padding = Insets(12.0) }
        page.addEventFilter(javafx.scene.input.KeyEvent.KEY_PRESSED) { e -> if (e.code == KeyCode.LEFT && e.isAltDown) { back(); e.consume() } }
        page.addEventFilter(javafx.scene.input.MouseEvent.MOUSE_PRESSED) { e -> if (e.button == javafx.scene.input.MouseButton.BACK) { back(); e.consume() } }
        return page
    }

    private fun showOutcome(outcome: Lookup) = when (outcome) {
        is Lookup.Found -> { showSearchMessage(null); results.show(outcome) }
        is Lookup.Message -> showSearchMessage(outcome.text)
    }

    private fun setSearchText(text: String) {
        settingText = true
        searchField.text = text
        searchField.end()
        settingText = false
    }

    private fun searchWord(expression: String, reading: String) {
        steps.show(SearchSteps.Step(expression, expression, reading), results.scrollY)
        setSearchText(expression)
        results.lookUpWord(expression, reading, ::showOutcome)
    }

    /** Back from a word looked up in a definition, else to the search before, scrolled as it was left */
    private fun back() {
        if (results.back()) return
        val step = steps.back() ?: return
        setSearchText(step.query)
        val scrolled = { outcome: Lookup -> showOutcome(outcome); results.scrollTo(step.scroll) }
        if (step.word.isNotEmpty()) results.lookUpWord(step.word, step.reading, scrolled) else search(step.query, scrolled)
    }

    private fun runSearch() {
        val text = searchField.text.trim()
        if (text.isEmpty()) {
            // The empty page is no step to go back to, but the search left for it is kept for Back
            steps.show(SearchSteps.Step(""), results.scrollY)
            results.cancel()
            showSearchMessage(null)
            return
        }
        steps.show(SearchSteps.Step(text), results.scrollY)
        search(text, ::showOutcome)
    }

    private fun search(text: String, onResult: (Lookup) -> Unit) {
        if (text.any(Japanese::isJapanese)) results.lookUpCompleting(text, 0, onResult)
        else results.lookUpLatin(text, Romaji.toKana(text.lowercase()).takeIf { Romaji.hasRomaji(text) && it.none { c -> c in 'a'..'z' } }, onResult)
    }

    private fun showSearchMessage(text: String?) {
        searchMessage.text = text.orEmpty()
        searchMessage.isVisible = text != null
        searchMessage.isManaged = text != null
        results.web.isVisible = text == null
        results.web.isManaged = text == null
    }

    // ---- Dictionaries ----------------------------------------------------------------------------

    private fun dictionariesPage(): Node {
        dictionaryList.setCellFactory { DictionaryCell() }
        dictionaryList.placeholder = Label("No dictionaries yet: import Yomitan dictionaries (zip files), or the collection exported from Hiroi on the phone.").apply { isWrapText = true; padding = Insets(24.0) }
        fun button(text: String, action: () -> Unit) = Button(text).apply { setOnAction { action() } }.also { dictionaryButtons += it }
        val import = button("Import…") {
            val chooser = FileChooser().apply {
                title = "Yomitan dictionaries or a Hiroi collection"
                extensionFilters += FileChooser.ExtensionFilter("Dictionaries (zip)", "*.zip")
            }
            chooser.showOpenMultipleDialog(stage)?.let(::importDictionaries)
        }
        val export = button("Export the collection…") {
            val file = FileChooser().apply {
                title = "All dictionaries, for Hiroi on the phone or another computer"
                initialFileName = "hiroi-dictionaries-${java.time.LocalDate.now()}.zip"
                extensionFilters += FileChooser.ExtensionFilter("Hiroi collection", "*.zip")
            }.showSaveDialog(stage) ?: return@button
            dictionaryWork("Exporting…") { onProgress -> "Exported ${DictionaryImport.export(file, onProgress)} dictionaries to ${file.path}" }
        }
        val up = button("Up") { selectedDictionary()?.let { moveDictionary(it, -1) } }
        val down = button("Down") { selectedDictionary()?.let { moveDictionary(it, 1) } }
        val delete = button("Delete") {
            val info = selectedDictionary() ?: return@button
            val sure = Alert(Alert.AlertType.CONFIRMATION, "Delete ${info.title}?", ButtonType.OK, ButtonType.CANCEL).apply { initOwner(stage); headerText = null }.showAndWait()
            if (sure.orElse(null) == ButtonType.OK) dictionaryWork("Deleting ${info.title}…") { Desktop.dictionaries.delete(info.id); "Deleted ${info.title}" }
        }
        val buttons = HBox(8.0, import, export, Region().also { HBox.setHgrow(it, Priority.ALWAYS) }, up, down, delete)
        VBox.setVgrow(dictionaryList, Priority.ALWAYS)
        showDictionaries()
        return VBox(8.0, buttons, progress, progressText, dictionaryList).apply { padding = Insets(12.0) }
    }

    private fun selectedDictionary(): DictionaryInfo? = dictionaryList.selectionModel.selectedItem

    private fun showDictionaries() {
        val selected = selectedDictionary()?.id
        dictionaryList.items = FXCollections.observableArrayList(Desktop.dictionaries.dictionaries())
        dictionaryList.items.indexOfFirst { it.id == selected }.takeIf { it >= 0 }?.let { dictionaryList.selectionModel.select(it) }
    }

    private fun moveDictionary(info: DictionaryInfo, by: Int) {
        Desktop.dictionaries.move(info.id, by)
        showDictionaries()
    }

    private inner class DictionaryCell : ListCell<DictionaryInfo>() {
        override fun updateItem(item: DictionaryInfo?, empty: Boolean) {
            super.updateItem(item, empty)
            if (empty || item == null) {
                graphic = null
                text = null
                return
            }
            val check = CheckBox().apply {
                isSelected = item.enabled
                setOnAction { Desktop.dictionaries.setEnabled(item.id, isSelected); showDictionaries() }
            }
            val counts = listOfNotNull(
                "${item.terms} terms".takeIf { item.terms > 0 },
                "${item.kanji} kanji".takeIf { item.kanji > 0 },
                "${item.meta} frequencies or pitches".takeIf { item.meta > 0 },
            ).joinToString(", ")
            val title = Label(item.title).apply { styleClass += "dictionary-title" }
            val detail = Label(listOf(item.revision, counts).filter { it.isNotBlank() }.joinToString(" · ")).apply { styleClass += "dictionary-detail" }
            graphic = HBox(10.0, check, VBox(2.0, title, detail)).apply { alignment = Pos.CENTER_LEFT }
            text = null
        }
    }

    fun importDictionaries(files: List<File>) = dictionaryWork("Importing…") { onProgress ->
        files.joinToString("\n") { file -> DictionaryImport.import(file, onProgress) }
    }

    /** Runs [work] in the background with its progress under the buttons, which wait until it's done */
    private fun dictionaryWork(start: String, work: ((DictionaryDb.Progress) -> Unit) -> String) {
        dictionaryButtons.forEach { it.isDisable = true }
        progress.isVisible = true
        progress.isManaged = true
        progress.progress = ProgressBar.INDETERMINATE_PROGRESS
        progressText.text = start
        var shown = 0L
        worker.execute {
            val message = try {
                work { p ->
                    val now = System.currentTimeMillis()
                    if (now - shown < 100) return@work
                    shown = now
                    Platform.runLater {
                        progress.progress = if (p.total > 0) p.done.toDouble() / p.total else ProgressBar.INDETERMINATE_PROGRESS
                        progressText.text = if (p.total > 0) "${p.text} ${p.done * 100 / p.total}%" else p.text
                    }
                }
            } catch (e: Exception) {
                log("Dictionary work failed", e)
                "Failed: ${e.message ?: e.javaClass.simpleName}"
            }
            Platform.runLater {
                dictionaryButtons.forEach { it.isDisable = false }
                progress.isVisible = false
                progress.isManaged = false
                progressText.text = message
                showDictionaries()
            }
        }
    }

    // ---- Anki ------------------------------------------------------------------------------------

    private fun ankiPage(): Node {
        val anki = Desktop.anki()
        val url = TextField(anki.url)
        val key = PasswordField().apply { text = anki.apiKey; promptText = "If AnkiConnect asks for one" }
        val state = Label().apply { isWrapText = true }
        val deck = ComboBox<String>().apply { isEditable = true; maxWidth = Double.MAX_VALUE }
        val model = ComboBox<String>().apply { maxWidth = Double.MAX_VALUE }
        val tags = TextField()
        val fields = GridPane().apply {
            hgap = 8.0
            vgap = 6.0
            columnConstraints.addAll(javafx.scene.layout.ColumnConstraints(), javafx.scene.layout.ColumnConstraints().apply { hgrow = Priority.ALWAYS })
        }
        val fieldInputs = LinkedHashMap<String, TextField>()

        fun showFields(names: List<String>, values: Map<String, String>) {
            fields.children.clear()
            fieldInputs.clear()
            for ((i, name) in names.withIndex()) {
                val input = TextField(values[name].orEmpty()).apply { promptText = "Markers such as {expression}, {reading}, {glossary}, {sentence}"; maxWidth = Double.MAX_VALUE }
                fieldInputs[name] = input
                fields.addRow(i, Label(name), input)
            }
        }
        fun load() {
            val format = Desktop.anki().cardFormat
            deck.value = format.deck
            model.value = format.model.ifEmpty { null }
            tags.text = format.tags.joinToString(" ")
            showFields(format.fields.keys.toList(), format.fields)
        }
        load()

        /** Asks AnkiConnect for the decks and note types, and [then] the fields of [model]'s */
        fun connect(then: () -> Unit = {}) {
            anki.url = url.text.trim()
            anki.apiKey = key.text.trim()
            state.text = "Asking Anki…"
            worker.execute {
                val answer = runCatching { anki.client().let { it.deckNames() to it.modelNames() } }
                Platform.runLater {
                    answer.onSuccess { (decks, models) ->
                        state.text = "Connected: ${decks.size} decks, ${models.size} note types"
                        val keepDeck = deck.value
                        val keepModel = model.value
                        deck.items.setAll(decks)
                        model.items.setAll(models)
                        deck.value = keepDeck
                        model.value = keepModel
                        then()
                    }.onFailure { state.text = "Can't reach Anki: ${it.message}. Is Anki open, with AnkiConnect (add-on 2055492159)?" }
                }
            }
        }
        model.setOnAction {
            val name = model.value ?: return@setOnAction
            if (name == Desktop.anki().cardFormat.model && fieldInputs.isNotEmpty()) return@setOnAction
            worker.execute {
                val names = runCatching { anki.client().modelFieldNames(name) }.getOrElse { emptyList() }
                Platform.runLater {
                    val current = fieldInputs.mapValues { it.value.text }
                    showFields(names, names.associateWith { current[it] ?: DEFAULT_FIELDS.entries.firstOrNull { (k, _) -> it.equals(k, true) }?.value.orEmpty() })
                }
            }
        }
        val save = Button("Save").apply {
            isDefaultButton = true
            setOnAction {
                val settings = Desktop.anki()
                settings.url = url.text.trim()
                settings.apiKey = key.text.trim()
                settings.backend = "ankiconnect"
                settings.cardFormat = settings.cardFormat.copy(
                    deck = deck.editor.text.ifBlank { deck.value.orEmpty() }.trim(),
                    model = model.value.orEmpty(),
                    fields = fieldInputs.mapValues { it.value.text },
                    tags = tags.text.split(' ', ',').map { it.trim() }.filter { it.isNotEmpty() },
                )
                toast("Saved")
            }
        }
        val grid = GridPane().apply {
            hgap = 8.0
            vgap = 8.0
            addRow(0, Label("AnkiConnect"), HBox(8.0, url, Button("Connect").apply { setOnAction { connect() } }).also { HBox.setHgrow(url, Priority.ALWAYS) })
            addRow(1, Label("API key"), key)
            addRow(2, Label(""), state)
            addRow(3, Label("Deck"), deck)
            addRow(4, Label("Note type"), model)
            addRow(5, Label("Tags"), tags)
            columnConstraints.addAll(javafx.scene.layout.ColumnConstraints(), javafx.scene.layout.ColumnConstraints().apply { hgrow = Priority.ALWAYS })
        }
        val note = Label(
            "Cards go to Anki on this computer through AnkiConnect. The card format made in Hiroi on the phone " +
                "(its templates, screenshots, duplicates…) comes with a settings backup: Settings → Import a backup from the phone.",
        ).apply { isWrapText = true; styleClass += "note" }
        val page = VBox(12.0, grid, Label("Fields").apply { styleClass += "heading" }, fields, HBox(save), note, pages.cardFormat()).apply { padding = Insets(12.0) }
        Platform.runLater { connect() }
        return ScrollPane(page).apply { isFitToWidth = true }
    }

    // ---- Screen ----------------------------------------------------------------------------------

    private fun screenPage(): Node {
        val method = ChoiceBox<ScreenGrabber.Method>().apply {
            items.setAll(ScreenGrabber.Method.entries)
            converter = object : StringConverter<ScreenGrabber.Method>() {
                override fun toString(m: ScreenGrabber.Method?) = if (m == ScreenGrabber.Method.AUTO) "Automatic: ${ScreenGrabber.automatic().label}" else m?.label.orEmpty()
                override fun fromString(s: String?) = null
            }
            value = ScreenGrabber.method
            setOnAction { ScreenGrabber.method = value }
        }
        val command = TextField(launcher() + " --capture").apply { isEditable = false; prefColumnCount = 40 }
        val copy = Button("Copy").apply {
            setOnAction {
                Clipboard.getSystemClipboard().setContent(ClipboardContent().apply { putString(command.text) })
                toast("Copied")
            }
        }
        val now = Button("Read the screen in 3 seconds").apply {
            setOnAction {
                stage.isIconified = true
                PauseTransition(Duration.seconds(3.0)).apply { setOnFinished { app.capture() } }.play()
            }
        }
        val picture = Button("Open a picture…").apply { setOnAction { openPicture() } }
        val brief = CheckBox("Show the word under the mouse in short").apply {
            isSelected = Desktop.desktop.getBoolean(Overlay.KEY_BRIEF, true)
            selectedProperty().addListener { _, _, on -> Desktop.desktop.edit().putBoolean(Overlay.KEY_BRIEF, on).apply() }
        }
        val help = Label(
            "Hiroi reads the screen with OCR (no accessibility on Linux). Give it a shortcut: in KDE, System Settings → " +
                "Keyboard → Shortcuts → Add New → Command or Script, with the command above; in GNOME, Settings → Keyboard → " +
                "Custom Shortcuts. Hiroi keeps running in the background after its window is closed, so the screen is read at once.\n\n" +
                "Over the screen: click a word to look it up, rest the mouse on one to see it in short, drag over text to read that area " +
                "again, ← and → for the next word (on into the next block), J to join the blocks clicked next onto the one in the results, " +
                "T to translate the block, Shift+T every block over it (a right click just one), the wheel to zoom in (a drag outside " +
                "the blocks then moves the picture), R to read again, Esc or a right click outside the blocks to close.",
        ).apply { isWrapText = true; styleClass += "note" }
        val grid = GridPane().apply {
            hgap = 8.0
            vgap = 10.0
            addRow(0, Label("Screenshot with"), method)
            addRow(1, Label("Shortcut command"), HBox(8.0, command, copy))
            add(brief, 1, 2)
        }
        return VBox(14.0, grid, HBox(8.0, now, picture), help).apply { padding = Insets(12.0) }
    }

    /** How Hiroi is started: the AppImage, its launcher if it's an installed one, else plain "hiroi" */
    private fun launcher(): String {
        System.getenv("APPIMAGE")?.takeIf { it.isNotBlank() }?.let { return it }
        val home = System.getProperty("hiroi.home")?.takeIf { it.isNotBlank() } ?: return "hiroi"
        return File(home, "bin/hiroi").takeIf { it.canExecute() }?.path ?: "hiroi"
    }

    // ---- Settings --------------------------------------------------------------------------------

    private fun settingsPage(): Node {
        val result = Label().apply { isWrapText = true }
        val import = Button("Import a backup from the phone…").apply {
            setOnAction {
                val file = FileChooser().apply {
                    title = "Hiroi's settings (hiroi-settings-….zip)"
                    extensionFilters += FileChooser.ExtensionFilter("Hiroi settings", "*.zip")
                }.showOpenDialog(stage) ?: return@setOnAction
                result.text = "Importing…"
                worker.execute {
                    val done = runCatching { SettingsImport.import(file) }
                    Platform.runLater {
                        result.text = done.fold({ r ->
                            listOfNotNull(
                                "Imported${if (r.profiles.size > 1) " the profiles ${r.profiles.joinToString(", ")}" else ""}.",
                                "Not here yet: ${r.missing.joinToString(", ")} (import them on Dictionaries).".takeIf { r.missing.isNotEmpty() },
                                "Without API keys (AnkiConnect's, DeepL's…): enter them again.".takeIf { !r.includesKeys },
                                "${r.comments} comments and ${r.lookups} lookups added.".takeIf { r.comments + r.lookups > 0 },
                                "Restart Hiroi for every page to show them.",
                            ).joinToString(" ")
                        }, { "Can't import ${file.name}: ${it.message}" })
                        showDictionaries()
                    }
                }
            }
        }
        val export = Button("Export a backup…").apply {
            setOnAction {
                val file = FileChooser().apply {
                    title = "Hiroi's settings"
                    initialFileName = SettingsArchive.fileName(java.time.LocalDate.now().toString())
                    extensionFilters += FileChooser.ExtensionFilter("Hiroi settings", "*.zip")
                }.showSaveDialog(stage) ?: return@setOnAction
                val keys = Alert(Alert.AlertType.CONFIRMATION, "With the API keys (AnkiConnect's, DeepL's…)? Leave them out of a file you share.", ButtonType.YES, ButtonType.NO).apply {
                    initOwner(stage)
                    headerText = null
                }.showAndWait().orElse(ButtonType.NO) == ButtonType.YES
                result.text = "Exporting…"
                worker.execute {
                    val done = runCatching { SettingsImport.export(file, keys) }
                    Platform.runLater { result.text = done.fold({ "Exported to ${file.path}" }, { "Can't export: ${it.message}" }) }
                }
            }
        }
        val quit = Button("Quit Hiroi").apply { setOnAction { app.quit() } }
        val about = Label(
            "Hiroi ${Desktop.version} for Linux\n" +
                "Settings in ${Paths.config}, dictionaries, lookups and comments in ${Paths.data}.\n" +
                "OCR: PaddleOCR's PP-OCRv5 models (Apache-2.0) with ONNX Runtime. Card templates: Yomitan's (GPL-3.0).",
        ).apply { isWrapText = true; styleClass += "note" }
        val explain = Label(
            "From the phone: Settings backup → Export, then copy the zip here; Export a backup writes one for the phone. A backup has every profile's settings: " +
                "Anki's card format, the dictionaries' order and switches, audio, translation (online services only here), " +
                "and the comments and lookups. Dictionaries themselves come with the collection (Dictionaries → Export the collection on the phone).",
        ).apply { isWrapText = true; styleClass += "note" }
        val backup = VBox(8.0, Label("Settings backup").apply { styleClass += "heading" }, HBox(8.0, import, export), explain, result)
        val page = VBox(
            14.0,
            pages.results(), pages.examples(), pages.audio(), pages.translation(), pages.sharing(), pages.profiles(::profileChanged), backup,
            Region().apply { minHeight = 12.0 }, about, HBox(quit),
        ).apply { padding = Insets(12.0) }
        return ScrollPane(page).apply { isFitToWidth = true }
    }

    /** Another profile is in use: the window opens again with its settings */
    private fun profileChanged() {
        profileUse.release()
        stage.close()
        results.close()
        if (tabs.tabs.any { it.text == "Kanji" && it.content != null }) kanji.close()
        app.reopenWindow()
    }

    private companion object {
        /** A new note type's fields, by name, as Yomitan fills them by default */
        val DEFAULT_FIELDS = mapOf(
            "Expression" to "{expression}", "Word" to "{expression}", "Front" to "{expression}",
            "Reading" to "{furigana-plain}", "Meaning" to "{glossary}", "Glossary" to "{glossary}", "Back" to "{glossary}",
            "Sentence" to "{cloze-prefix}<b>{cloze-body}</b>{cloze-suffix}", "Audio" to "{audio}", "Picture" to "{screenshot}",
        )
    }
}
