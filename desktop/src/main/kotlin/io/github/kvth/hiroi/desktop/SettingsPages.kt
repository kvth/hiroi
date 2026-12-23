package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.anki.CardFormat
import io.github.kvth.hiroi.audio.AudioSettings
import io.github.kvth.hiroi.audio.AudioSource
import io.github.kvth.hiroi.dictionary.DictionarySettings
import io.github.kvth.hiroi.marks.MarkRule
import io.github.kvth.hiroi.marks.MarkSettings
import io.github.kvth.hiroi.settings.Profiles
import io.github.kvth.hiroi.settings.SettingsBackup
import io.github.kvth.hiroi.share.ShareTarget
import io.github.kvth.hiroi.translation.TargetLanguage
import io.github.kvth.hiroi.translation.TranslationService
import io.github.kvth.hiroi.translation.TranslationSettings
import javafx.application.Platform
import javafx.collections.FXCollections
import javafx.geometry.Insets
import javafx.geometry.Pos
import javafx.scene.Node
import javafx.scene.control.Alert
import javafx.scene.control.Button
import javafx.scene.control.ButtonType
import javafx.scene.control.CheckBox
import javafx.scene.control.ChoiceBox
import javafx.scene.control.ColorPicker
import javafx.scene.control.Label
import javafx.scene.control.ListCell
import javafx.scene.control.ListView
import javafx.scene.control.TextField
import javafx.scene.control.TextInputDialog
import javafx.scene.layout.HBox
import javafx.scene.layout.Priority
import javafx.scene.layout.VBox
import javafx.scene.paint.Color
import javafx.stage.Window

/**
 * The settings pages the phone has that make sense here: the card format's options and
 * templates, marking words from Anki, the results, audio, translation and profiles. Each
 * setting is saved as it changes, for the profile in use.
 */
class SettingsPages(private val owner: () -> Window?, private val toast: (String) -> Unit) {

    private fun heading(text: String) = Label(text).apply { styleClass += "heading"; padding = Insets(10.0, 0.0, 0.0, 0.0) }

    private fun note(text: String) = Label(text).apply { isWrapText = true; styleClass += "note" }

    private fun confirm(text: String): Boolean =
        Alert(Alert.AlertType.CONFIRMATION, text, ButtonType.OK, ButtonType.CANCEL).apply { initOwner(owner()); headerText = null }.showAndWait().orElse(null) == ButtonType.OK

    // ---- The card format, beyond its deck, note type and fields ------------------------------------

    /** Duplicates, screenshots, audio, glossaries and Yomitan's templates */
    fun cardFormat(): Node {
        val anki = Desktop.anki()
        fun format(change: (CardFormat) -> CardFormat) { anki.cardFormat = change(anki.cardFormat) }
        val form = Form()
        form.check("Check for duplicates", { anki.cardFormat.checkForDuplicates }) { on -> format { it.copy(checkForDuplicates = on) } }
        form.choice(
            "A duplicate",
            listOf("new" to "is added as another note", "prevent" to "isn't added", "overwrite" to "overwrites the note"),
            { anki.cardFormat.duplicateBehavior },
        ) { b -> format { it.copy(duplicateBehavior = b) } }
        form.choice(
            "Duplicates in",
            listOf("collection" to "the whole collection", "deck" to "the deck", "deck-root" to "the deck's top deck"),
            { anki.cardFormat.duplicateScope },
        ) { s -> format { it.copy(duplicateScope = s) } }
        form.check("Other note types too", { anki.cardFormat.checkAllModels }, "A note of another note type with the same first field is a duplicate too") { on -> format { it.copy(checkAllModels = on) } }
        form.check("Replace new notes", { anki.cardFormat.replaceNew }, "A card replaces the note it duplicates while that note's cards are all new") { on -> format { it.copy(replaceNew = on) } }
        form.choice(
            "Screenshot",
            AnkiSettings.SCREENSHOT_FORMATS.map { it to when (it) { "webp" -> "WebP (a JPEG here)"; "webp-lossless" -> "Lossless WebP (a PNG here)"; "png" -> "PNG"; else -> "JPEG" } },
            { anki.screenshotFormat },
        ) { anki.screenshotFormat = it }
        form.number("Screenshot quality", 10..100, { anki.screenshotQuality }) { anki.screenshotQuality = it }
        form.check("Word audio", { anki.wordAudio }, "{audio} gets the word's audio, from the audio sources") { anki.wordAudio = it }
        form.check("Compact glossaries", { anki.compactGlossaries }, "Yomitan's compact layout: no list around a single definition") { anki.compactGlossaries = it }
        form.check("Compact tags", { anki.compactTags }) { anki.compactTags = it }
        form.check("Dictionaries' styles once", { anki.dedupStyles }, "The dictionaries' stylesheets go into the note type's Styling instead of every card") { anki.dedupStyles = it }
        val templates = form.area("Field templates", { anki.fieldTemplates ?: "" }, 10, "Yomitan's Handlebars templates; empty for Yomitan's own") { text ->
            anki.fieldTemplates = text.takeIf { it.isNotBlank() }
        }
        form.wide(HBox(8.0, Button("Yomitan's templates").apply {
            setOnAction {
                templates.text = AnkiTemplates::class.java.classLoader.getResourceAsStream("yomitan/default-anki-field-templates.handlebars")!!.use { it.readBytes().decodeToString() }
                anki.fieldTemplates = null
                toast("Yomitan's templates: edit them to make them yours")
            }
        }))
        return VBox(6.0, heading("Card format"), form.grid)
    }

    // ---- Marks -------------------------------------------------------------------------------------

    fun marks(): Node {
        val settings = Marks.settings()
        val state = Label().apply { isWrapText = true }
        fun showState() {
            val info = Marks.syncInfo()
            state.text = if (info == null) "Not synced yet" else "${info.words} words from ${info.notes} notes, synced ${java.text.DateFormat.getDateTimeInstance().format(java.util.Date(info.time))}"
        }
        showState()
        val sync = Button("Sync now").apply {
            setOnAction {
                isDisable = true
                state.text = "Asking Anki…"
                Marks.sync { result ->
                    isDisable = false
                    result.onSuccess { showState() }.onFailure { state.text = "Can't sync: ${it.message}" }
                }
            }
        }
        val form = Form()
        form.check("Mark words from Anki", { settings.enabled }) { settings.enabled = it }
        form.text("Search", { settings.baseQuery }, "\"deck:Japanese\"", "Anki's search for the notes with your words, usually the deck") { settings.baseQuery = it.trim() }
        form.text("Fields", { settings.fields.joinToString(", ") }, "Each note's first field", "The fields with the word, separated by commas") { text ->
            settings.fields = text.split(',').map { it.trim() }.filter { it.isNotEmpty() }
        }
        form.choice("Sync", MarkSettings.SYNC_MINUTES.map { it to if (it == 0) "only when asked" else "every $it min" }, { settings.syncMinutes }) { settings.syncMinutes = it }
        form.choice("Look", MarkSettings.STYLES.map { it to it.replaceFirstChar(Char::uppercase) }, { settings.style }) { settings.style = it }
        form.number("Background strength (%)", 10..80, { settings.opacity }) { settings.opacity = it }
        form.choice(
            "Over the screen",
            listOf(MarkSettings.ON_SCREEN_ALL to "every box", MarkSettings.ON_SCREEN_TAPPED to "the box clicked", MarkSettings.ON_SCREEN_NONE to "none"),
            { settings.onScreen.takeIf { it != MarkSettings.ON_SCREEN_NOT_OCR } ?: MarkSettings.ON_SCREEN_ALL },
        ) { settings.onScreen = it }
        form.choice(
            "Furigana",
            listOf(MarkSettings.FURIGANA_UNKNOWN to "over the words not in Anki", MarkSettings.FURIGANA_ALL to "over all words"),
            { settings.furigana },
        ) { settings.furigana = it }
        form.check("Conjugated forms", { settings.conjugations }, "食べた is marked as 食べる") { settings.conjugations = it }
        form.check("Words looked up often", { settings.lookedUp }, "Marked too while they're not in Anki") { settings.lookedUp = it }
        form.number("Looked up at least", MarkSettings.LOOKED_UP_MIN, { settings.lookedUpMin }) { settings.lookedUpMin = it }
        form.area("Field script", { settings.fieldScript }, 5, "JavaScript taking `note`, returning more words for it (AnkiMark's)") { settings.fieldScript = it }
        return VBox(10.0, HBox(10.0, sync, state).apply { alignment = Pos.CENTER_LEFT }, form.grid, heading("Rules"), rules(settings), note(
            "A word gets the colour of the first rule (top to bottom) one of its notes matches. Marks show over the screen " +
                "(the overlay's ● or M) and in the results.",
        )).apply { padding = Insets(12.0) }
    }

    /** The rules, each a search within [MarkSettings.baseQuery] and a colour */
    private fun rules(settings: MarkSettings): Node {
        val box = VBox(6.0)
        fun show() {
            box.children.clear()
            for ((i, rule) in settings.rules.withIndex()) {
                fun save(change: (MarkRule) -> MarkRule) { settings.rules = settings.rules.toMutableList().also { it[i] = change(it[i]) } }
                val on = CheckBox().apply { isSelected = rule.enabled; selectedProperty().addListener { _, _, v -> save { it.copy(enabled = v) } } }
                val name = TextField(rule.name).apply { prefColumnCount = 10; focusedProperty().addListener { _, _, f -> if (!f) save { it.copy(name = text) } } }
                val query = TextField(rule.query).apply { HBox.setHgrow(this, Priority.ALWAYS); focusedProperty().addListener { _, _, f -> if (!f) save { it.copy(query = text) } } }
                val color = ColorPicker(Color.web(rule.color)).apply {
                    setOnAction { val c = value; save { it.copy(color = String.format("#%02x%02x%02x", (c.red * 255).toInt(), (c.green * 255).toInt(), (c.blue * 255).toInt())) } }
                }
                val remove = Button("✕").apply { setOnAction { settings.rules = settings.rules.filterIndexed { j, _ -> j != i }; show() } }
                box.children += HBox(6.0, on, name, query, color, remove).apply { alignment = Pos.CENTER_LEFT }
            }
            box.children += Button("Add a rule").apply {
                setOnAction { settings.rules = settings.rules + MarkRule(MarkRule.newId(), "Rule", "", "#888888"); show() }
            }
        }
        show()
        return box
    }

    // ---- Results -----------------------------------------------------------------------------------

    fun results(): Node {
        val settings = Desktop.dictionarySettings()
        val db = Desktop.dictionaries
        val frequencies = db.dictionaries().filter { it.frequencies > 0 }.map { it.title }
        val terms = db.dictionaries().filter { it.terms > 0 }.map { it.title }
        val form = Form()
        // Until one is chosen (or if it was removed), the lists' average
        val sorting = listOf("" to "the dictionaries' order", DictionarySettings.AVERAGE to "the average of the lists") + frequencies.map { it to it }
        form.choice("Sort by", sorting, { settings.sortDictionary?.takeIf { it == "" || it in frequencies } ?: DictionarySettings.AVERAGE }) { settings.choose(db, it) }
        form.check("Low values first", { settings.sortAscending }, "On for ranks, off for counts of occurrences; the average is of ranks") { settings.sortAscending = it }
        form.check("Rank words in lists by kana too", { settings.kanaRanksInWordLists }, "A kanji card's words, Words with it, completions: count their ranks in kana (㋕), not only their spellings'") { settings.kanaRanksInWordLists = it }
        form.check("Average frequencies", { settings.averageFrequencies }) { settings.averageFrequencies = it }
        form.choice(
            "Grouping",
            listOf("split" to "No grouping", "group" to "Group term-reading pairs", "term" to "Group by term", "merge" to "Group related terms"),
            { settings.resultGrouping },
        ) { settings.resultGrouping = it }
        form.choice("Main dictionary", listOf("" to "none") + terms.map { it to it }, { settings.mainDictionary }, "For Group related terms") { settings.mainDictionary = it }
        form.choice("Theme", Theme.Mode.entries.map { it to it.label }, { Theme.mode }, "Hiroi's windows and results; new windows show it") { Theme.mode = it }
        form.number("Font size", DictionarySettings.FONT_SIZES, { settings.fontSize }) { settings.fontSize = it }
        form.number("Results at most", DictionarySettings.MAX_RESULTS, { settings.maxResults }) { settings.maxResults = it }
        form.number("Characters scanned", DictionarySettings.SCAN_LENGTHS, { settings.scanLength }) { settings.scanLength = it }
        form.check("Pitch accent as text", { settings.pitchAccentText }) { settings.pitchAccentText = it }
        form.check("Pitch accent position", { settings.pitchAccentPosition }) { settings.pitchAccentPosition = it }
        form.check("Pitch accent graph", { settings.pitchAccentGraph }) { settings.pitchAccentGraph = it }
        form.area("Custom CSS", { settings.customCss }, 5, "For the results, as Yomitan's") { settings.customCss = it }
        return VBox(6.0, heading("Results"), form.grid, note("New lookups show the changes."))
    }

    /** Tatoeba's sentences kept here for the results' examples ([OfflineExamples]) */
    fun examples(): Node {
        val state = Label().apply { isWrapText = true }
        fun show(s: OfflineExamples.Status) {
            state.text = when {
                s.working -> "Downloading and making them… ${(s.progress * 100).toInt()}%"
                s.error != null -> "Couldn't download them: ${s.error}"
                s.sentences > 0 -> "${s.sentences} sentences, ${s.size / 1_000_000} MB, from ${java.text.DateFormat.getDateInstance().format(java.util.Date(s.updated))}"
                OfflineExamples.enabled -> "Not downloaded yet"
                else -> "Off: examples come from Tatoeba's website"
            }
        }
        val listener: (OfflineExamples.Status) -> Unit = ::show
        OfflineExamples.addListener(listener)
        show(OfflineExamples.status())
        val form = Form()
        form.check("Keep Tatoeba's sentences here", { OfflineExamples.enabled }, "About 30 MB, for the results' examples and cards without the network; renewed monthly") { OfflineExamples.enabled = it }
        return VBox(6.0, heading("Example sentences"), form.grid, HBox(10.0, Button("Download now").apply { setOnAction { OfflineExamples.download() } }, state).apply { alignment = Pos.CENTER_LEFT })
    }

    // ---- Audio -------------------------------------------------------------------------------------

    fun audio(): Node {
        val settings = Desktop.audio()
        val form = Form()
        form.check("🔊 with each result", { settings.enabled }) { settings.enabled = it }
        form.check("Play the first result's", { settings.autoPlay }) { settings.autoPlay = it }
        form.number("Volume (%)", 0..100, { settings.volume }) { settings.volume = it }
        form.choice("Without audio", AudioSettings.FALLBACK_SOUNDS.map { it to it.replaceFirstChar(Char::uppercase) }, { settings.fallbackSound }) { settings.fallbackSound = it }
        val list = ListView<AudioSource>(FXCollections.observableArrayList(settings.sources)).apply {
            prefHeight = 180.0
            setCellFactory { object : ListCell<AudioSource>() {
                override fun updateItem(item: AudioSource?, empty: Boolean) {
                    super.updateItem(item, empty)
                    text = if (empty || item == null) null else listOf(item.type, item.url).filter { it.isNotEmpty() }.joinToString(": ")
                }
            } }
        }
        fun save() { settings.sources = list.items.toList() }
        val type = ChoiceBox(FXCollections.observableArrayList(AudioSource.TYPES - "local")).apply { value = "jpod101" }
        val url = TextField().apply { promptText = "URL with {term} and {reading}, for custom ones"; HBox.setHgrow(this, Priority.ALWAYS) }
        val buttons = HBox(
            6.0, type, url,
            Button("Add").apply { setOnAction { list.items += AudioSource(type.value, url.text.trim()); url.clear(); save() } },
            Button("Up").apply { setOnAction { move(list, -1); save() } },
            Button("Down").apply { setOnAction { move(list, 1); save() } },
            Button("Remove").apply { setOnAction { list.selectionModel.selectedItem?.let { list.items.remove(it); save() } } },
        ).apply { alignment = Pos.CENTER_LEFT }
        return VBox(6.0, heading("Audio"), form.grid, Label("Sources, tried in this order"), list, buttons)
    }

    private fun <T> move(list: ListView<T>, by: Int) {
        val i = list.selectionModel.selectedIndex
        val j = i + by
        if (i < 0 || j !in list.items.indices) return
        val item = list.items.removeAt(i)
        list.items.add(j, item)
        list.selectionModel.select(j)
    }

    // ---- Translation -------------------------------------------------------------------------------

    fun translation(): Node {
        val settings = Desktop.translation()
        val form = Form()
        form.choice("Into", TargetLanguage.ALL.map { it.code to it.name }, { settings.target }) { settings.target = it }
        form.check("Right away", { settings.auto }, "The block looked up in is translated as its results show, without 文A") { settings.auto = it }
        form.choice("Formality", TranslationSettings.FORMALITIES.map { it to it.replaceFirstChar(Char::uppercase) }, { settings.formality }, "DeepL's, for languages that have it") { settings.formality = it }
        val online = setOf("deepl", "libretranslate", "custom")
        val list = ListView<TranslationService>(FXCollections.observableArrayList(settings.services.filter { it.type in online })).apply {
            prefHeight = 120.0
            setCellFactory { object : ListCell<TranslationService>() {
                override fun updateItem(item: TranslationService?, empty: Boolean) {
                    super.updateItem(item, empty)
                    text = if (empty || item == null) null else listOf(item.type, item.url, if (item.key.isNotEmpty()) "key …${item.key.takeLast(4)}" else "").filter { it.isNotEmpty() }.joinToString(" · ")
                }
            } }
        }
        // The phone's on-device services stay in the settings, for a backup going back to the phone
        fun save() { settings.services = list.items.toList() + settings.services.filter { it.type !in online } }
        val type = ChoiceBox(FXCollections.observableArrayList(online.toList())).apply { value = "deepl" }
        val url = TextField().apply { promptText = "LibreTranslate's server, or a URL with {text}, {source} and {target}"; HBox.setHgrow(this, Priority.ALWAYS) }
        val key = javafx.scene.control.PasswordField().apply { promptText = "API key" }
        val buttons = HBox(
            6.0, type, url, key,
            Button("Add").apply { setOnAction { list.items += TranslationService(type.value, url.text.trim(), key.text.trim()); url.clear(); key.clear(); save() } },
            Button("Up").apply { setOnAction { move(list, -1); save() } },
            Button("Remove").apply { setOnAction { list.selectionModel.selectedItem?.let { list.items.remove(it); save() } } },
        ).apply { alignment = Pos.CENTER_LEFT }
        return VBox(6.0, heading("Translation"), form.grid, Label("Services, tried in this order (Firefox's models and LFM2 are only on the phone)"), list, buttons)
    }

    // ---- Sharing -----------------------------------------------------------------------------------

    /**
     * The share targets, as the phone's Sharing → Share targets: links with {text} (and {target},
     * the translation language), from the presets or your own, each with what it sends.
     */
    fun sharing(): Node {
        val list = ListView<ShareTarget>(FXCollections.observableArrayList(ShareTargets.load())).apply {
            prefHeight = 130.0
            setCellFactory { object : ListCell<ShareTarget>() {
                override fun updateItem(item: ShareTarget?, empty: Boolean) {
                    super.updateItem(item, empty)
                    text = when {
                        empty || item == null -> null
                        item.type != "url" -> "${item.name}  (an app on the phone; not here)"
                        else -> "${item.name} · ${item.url}"
                    }
                }
            } }
        }
        fun save() = ShareTargets.save(list.items.toList())
        val preset = ChoiceBox(FXCollections.observableArrayList(ShareTarget.PRESETS.map { it.name })).apply { value = ShareTarget.PRESETS.first().name }
        val name = TextField().apply { promptText = "Name" ; prefColumnCount = 10 }
        val url = TextField().apply { promptText = "A link with {text}, e.g. https://example.com/?q={text}"; HBox.setHgrow(this, Priority.ALWAYS) }
        val template = TextField(ShareTarget.TEXT).apply { promptText = "What's sent: {text}, and {language}"; HBox.setHgrow(this, Priority.ALWAYS) }
        list.selectionModel.selectedItemProperty().addListener { _, _, item ->
            if (item == null) return@addListener
            name.text = item.name
            url.text = item.url
            template.text = item.template
        }
        val buttons = HBox(
            6.0,
            preset,
            Button("Add").apply { setOnAction { ShareTarget.PRESETS.firstOrNull { it.name == preset.value }?.let { list.items += it; save() } } },
            Button("Up").apply { setOnAction { move(list, -1); save() } },
            Button("Remove").apply { setOnAction { list.selectionModel.selectedItem?.let { list.items.remove(it); save() } } },
        ).apply { alignment = Pos.CENTER_LEFT }
        val own = HBox(
            6.0, name, url,
            Button("Add as new").apply {
                setOnAction {
                    if (name.text.isBlank() || "{text}" !in url.text) return@setOnAction toast("A name, and a link with {text} in it")
                    list.items += ShareTarget("url", name.text.trim(), url.text.trim(), template.text.ifBlank { ShareTarget.TEXT })
                    save()
                }
            },
            Button("Change").apply {
                setOnAction {
                    val i = list.selectionModel.selectedIndex.takeIf { it >= 0 } ?: return@setOnAction
                    if (name.text.isBlank() || "{text}" !in url.text) return@setOnAction toast("A name, and a link with {text} in it")
                    list.items[i] = list.items[i].copy(type = "url", name = name.text.trim(), url = url.text.trim(), template = template.text.ifBlank { ShareTarget.TEXT })
                    save()
                }
            },
        ).apply { alignment = Pos.CENTER_LEFT }
        return VBox(
            6.0, heading("Sharing"), note("Where Share in the overlay's results sends the word, its sentence, the block or its translation, besides Copy: links opened in the browser."),
            list, buttons, own, HBox(6.0, Label("Sends"), template).apply { alignment = Pos.CENTER_LEFT },
        )
    }

    // ---- Profiles ----------------------------------------------------------------------------------

    /** The profiles: the one in use (every page's settings are its), and adding, renaming and removing them */
    fun profiles(onChanged: () -> Unit): Node {
        val profiles = Desktop.profiles
        val list = ListView<io.github.kvth.hiroi.settings.Profile>().apply { prefHeight = 120.0 }
        fun show() {
            list.items.setAll(profiles.list())
            list.setCellFactory { object : ListCell<io.github.kvth.hiroi.settings.Profile>() {
                override fun updateItem(item: io.github.kvth.hiroi.settings.Profile?, empty: Boolean) {
                    super.updateItem(item, empty)
                    text = if (empty || item == null) null
                    else item.name + (if (item.id == profiles.default) "  (in use)" else "") + (if (item.apps.isNotEmpty()) "  · " + item.apps.sorted().joinToString(", ") else "")
                }
            } }
        }
        show()
        fun ask(title: String, value: String): String? = TextInputDialog(value).apply { initOwner(owner()); headerText = null; this.title = title }.showAndWait().orElse(null)?.trim()?.takeIf { it.isNotEmpty() }
        val use = Button("Use").apply {
            setOnAction {
                val p = list.selectionModel.selectedItem ?: return@setOnAction
                profiles.default = p.id
                show()
                onChanged()
            }
        }
        val add = Button("Add a copy").apply {
            setOnAction {
                val name = ask("New profile", "") ?: return@setOnAction
                val from = profiles.default
                val p = profiles.add(name)
                for (file in SettingsBackup.FILES) Desktop.profileStore(file, p.id).edit().clear().putAll(Desktop.profileStore(file, from).all).apply()
                Desktop.dictionaries.copyProfile(from, p.id)
                show()
            }
        }
        val rename = Button("Rename").apply {
            setOnAction {
                val p = list.selectionModel.selectedItem ?: return@setOnAction
                val name = ask("Rename", p.name) ?: return@setOnAction
                profiles.rename(p.id, name)
                show()
            }
        }
        val apps = Button("Apps…").apply {
            setOnAction {
                val p = list.selectionModel.selectedItem ?: return@setOnAction
                chooseApps(p) { chosen ->
                    profiles.setApps(p.id, chosen)
                    show()
                }
            }
        }
        val remove = Button("Remove").apply {
            setOnAction {
                val p = list.selectionModel.selectedItem ?: return@setOnAction
                if (!confirm("Remove the profile ${p.name} and its settings?")) return@setOnAction
                if (!profiles.remove(p.id)) return@setOnAction toast("The only profile stays")
                for (file in SettingsBackup.FILES) Desktop.profileStore(file, p.id).edit().clear().apply()
                Desktop.dictionaries.removeProfile(p.id)
                show()
                onChanged()
            }
        }
        return VBox(6.0, heading("Profiles"), list, HBox(6.0, use, add, rename, apps, remove), note(
            "Each profile has its own settings, dictionaries' order and switches, and words from Anki. The overlay uses the profile of the app " +
                "whose window was in front (Apps…, or the overlay's profile menu), every other app the one in use, as do these pages. " +
                "Hiroi tells the app on KDE, Sway, Hyprland and X11, not on GNOME's Wayland.",
        ))
    }

    /**
     * The apps profile [p] is for, ticked: those it has, then those Hiroi was opened over lately
     * ([ActiveApp.recent]), and one typed in. An app already in another profile says which;
     * ticking it moves it.
     */
    private fun chooseApps(p: io.github.kvth.hiroi.settings.Profile, onChosen: (Set<String>) -> Unit) {
        val others = Desktop.profiles.list().filter { it.id != p.id }
        val boxes = VBox(4.0)
        fun add(app: String, ticked: Boolean) {
            if (boxes.children.any { (it as CheckBox).userData == app }) return
            val elsewhere = others.firstOrNull { app in it.apps }?.name
            boxes.children += CheckBox(app + (elsewhere?.let { "  (in $it)" } ?: "")).apply { userData = app; isSelected = ticked }
        }
        ActiveApp.choices(p.apps).forEach { add(it, it in p.apps) }
        val typed = TextField().apply { promptText = "An app's desktop file or window class, e.g. org.kde.okular"; HBox.setHgrow(this, Priority.ALWAYS) }
        val addTyped = Button("Add").apply { setOnAction { typed.text.trim().takeIf { it.isNotEmpty() }?.let { add(ActiveApp.clean(it), true); typed.clear() } } }
        val content = VBox(
            8.0,
            note(if (boxes.children.isEmpty()) "Open Hiroi over an app first (the shortcut), and it's listed here." else "The apps that use ${p.name}; the ones Hiroi was opened over lately are listed too."),
            javafx.scene.control.ScrollPane(boxes).apply { prefHeight = 240.0; isFitToWidth = true },
            HBox(6.0, typed, addTyped),
        ).apply { prefWidth = 460.0 }
        val dialog = javafx.scene.control.Dialog<ButtonType>().apply {
            initOwner(owner())
            title = "Apps for ${p.name}"
            dialogPane.content = content
            dialogPane.buttonTypes.addAll(ButtonType.OK, ButtonType.CANCEL)
        }
        if (dialog.showAndWait().orElse(null) != ButtonType.OK) return
        onChosen(boxes.children.map { it as CheckBox }.filter { it.isSelected }.mapTo(HashSet()) { it.userData as String })
    }
}
