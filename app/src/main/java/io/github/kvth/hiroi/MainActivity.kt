package io.github.kvth.hiroi

import android.animation.ValueAnimator
import android.app.Activity
import android.app.ActivityManager
import android.app.AlertDialog
import android.app.role.RoleManager
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ComponentName
import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.content.res.ColorStateList
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ImageDecoder
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RadialGradient
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import android.graphics.drawable.AnimatedImageDrawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.os.SystemClock
import android.provider.OpenableColumns
import android.provider.Settings
import android.text.Editable
import android.text.Html
import android.text.InputType
import android.text.SpannableString
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.TextWatcher
import android.text.method.LinkMovementMethod
import android.text.style.ForegroundColorSpan
import android.text.style.RelativeSizeSpan
import android.text.style.StyleSpan
import android.util.Log
import android.util.TypedValue
import android.view.Gravity
import android.view.MenuItem
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowManager
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.PopupMenu
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.SeekBar
import android.widget.Spinner
import android.widget.TextView
import android.widget.Toast
import io.github.kvth.hiroi.anki.AnkiBackend
import io.github.kvth.hiroi.anki.AnkiDroidApi
import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.anki.FieldPreview
import io.github.kvth.hiroi.anki.MarkerPicker
import io.github.kvth.hiroi.anki.MarkerSamples
import io.github.kvth.hiroi.anki.CardFormat
import io.github.kvth.hiroi.anki.OfflineExamples
import io.github.kvth.hiroi.anki.AnkiMarkers
import io.github.kvth.hiroi.anki.AnkiTemplates
import io.github.kvth.hiroi.audio.AndroidLocalAudio
import io.github.kvth.hiroi.audio.AudioSettings
import io.github.kvth.hiroi.audio.AudioSource
import io.github.kvth.hiroi.audio.AudioSources
import io.github.kvth.hiroi.audio.LocalAudio
import io.github.kvth.hiroi.audio.LocalRecording
import io.github.kvth.hiroi.dictionary.RustDictionaries
import io.github.kvth.hiroi.dictionary.DictionaryFacts
import io.github.kvth.hiroi.dictionary.DictionaryProblem
import io.github.kvth.hiroi.dictionary.DictionaryImports
import io.github.kvth.hiroi.dictionary.DictionaryInfo
import io.github.kvth.hiroi.dictionary.ImportList
import io.github.kvth.hiroi.dictionary.DictionaryKind
import io.github.kvth.hiroi.dictionary.DictionarySettings
import io.github.kvth.hiroi.dictionary.DictionaryDownload
import io.github.kvth.hiroi.dictionary.DictionaryUpdates
import io.github.kvth.hiroi.dictionary.FoundUpdates
import io.github.kvth.hiroi.dictionary.Grouping
import io.github.kvth.hiroi.dictionary.HeadwordMark
import io.github.kvth.hiroi.marks.MarksActivity
import io.github.kvth.hiroi.saved.SavedScreens
import io.github.kvth.hiroi.saved.SavedScreensActivity
import io.github.kvth.hiroi.stats.RustHistory
import io.github.kvth.hiroi.stats.StatsActivity
import io.github.kvth.hiroi.settings.ActiveProfile
import io.github.kvth.hiroi.settings.AppPicker
import io.github.kvth.hiroi.settings.Profile
import io.github.kvth.hiroi.settings.Profiles
import io.github.kvth.hiroi.settings.SettingsArchive
import io.github.kvth.hiroi.settings.SettingsFile
import io.github.kvth.hiroi.settings.copy
import io.github.kvth.hiroi.settings.profilePreferences
import io.github.kvth.hiroi.settings.remove
import io.github.kvth.hiroi.share.FileTransfer
import io.github.kvth.hiroi.share.ShareTargets
import io.github.kvth.hiroi.translation.Lfm2Translation
import io.github.kvth.hiroi.translation.OnDeviceTranslation
import io.github.kvth.hiroi.translation.RustTranslation
import io.github.kvth.hiroi.translation.TargetLanguage
import io.github.kvth.hiroi.translation.TranslationServices
import io.github.kvth.hiroi.translation.TranslationSettings
import java.io.File
import java.io.OutputStream
import java.util.concurrent.Executors

/**
 * Setup screen: shows what is enabled, links to the system settings pages and manages dictionaries.
 * A home screen leads to what Hiroi is used for (search, the lookups, the saved screens) and to
 * Settings, which lists the settings' pages ([Page]); one shows at a time, back returns to the list.
 */
class MainActivity : Activity() {

    private val dictionaries by lazy { RustDictionaries.get(this) }
    private val anki by lazy { AnkiSettings(this) }

    /** The profile the settings pages show, while they're there */
    private lateinit var profile: ActiveProfile.Use

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        profile = ActiveProfile.use(Profiles(this).edited)
        setContentView(R.layout.activity_main)
        translationWorker.execute { OnDeviceTranslation.deleteMlKitModels(this) }

        findViewById<Button>(R.id.open_accessibility).setOnClickListener {
            open(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS))
        }
        findViewById<Button>(R.id.open_app_info).setOnClickListener {
            open(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
        }
        findViewById<Button>(R.id.allow_background).setOnClickListener {
            val appInfo = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null))
            // Android's question, if battery optimisation is what's on; else App info, where the phone's own switches are
            if (getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(packageName)) open(appInfo)
            else open(Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.fromParts("package", packageName, null)), appInfo)
        }
        findViewById<Button>(R.id.open_assistant).setOnClickListener {
            open(Intent(Settings.ACTION_VOICE_INPUT_SETTINGS), Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS))
        }
        findViewById<Button>(R.id.open_power_button).setOnClickListener {
            // AOSP's and Pixel's "Press & hold power button" (no public constant); elsewhere the phone's Settings
            open(Intent("android.settings.ACTION_POWER_MENU_SETTINGS"), Intent(Settings.ACTION_SETTINGS))
        }
        findViewById<Button>(R.id.import_dictionary).setOnClickListener {
            // Of any type: apps disagree on the zip one, so the import checks it.
            @Suppress("DEPRECATION")
            startActivityForResult(FileTransfer.openIntent(multiple = true), REQUEST_IMPORT)
        }
        findViewById<Button>(R.id.cards_import).setOnClickListener {
            @Suppress("DEPRECATION")
            startActivityForResult(FileTransfer.openIntent(), REQUEST_YOMITAN_SETTINGS)
        }
        findViewById<Button>(R.id.sort_dictionary).setOnClickListener { chooseSortDictionary() }
        findViewById<Button>(R.id.sort_order).setOnClickListener {
            val settings = DictionarySettings(this)
            settings.sortAscending = !settings.sortAscending
            showSorting()
        }
        findViewById<CheckBox>(R.id.lock_screen).apply {
            isChecked = WakeGuard.opensOnLockScreen(this@MainActivity)
            setOnCheckedChangeListener { _, checked -> WakeGuard.setOpensOnLockScreen(this@MainActivity, checked) }
        }
        findViewById<CheckBox>(R.id.freeze_screen).apply {
            val prefs = profilePreferences(LookupActivity.PREFS)
            isChecked = prefs.getBoolean(LookupActivity.KEY_FREEZE, true)
            setOnCheckedChangeListener { _, checked -> prefs.edit().putBoolean(LookupActivity.KEY_FREEZE, checked).apply() }
        }
        findViewById<CheckBox>(R.id.dim_screen).apply {
            val prefs = profilePreferences(LookupActivity.PREFS)
            isChecked = prefs.getBoolean(LookupActivity.KEY_DIM, false)
            setOnCheckedChangeListener { _, checked -> prefs.edit().putBoolean(LookupActivity.KEY_DIM, checked).apply() }
        }
        findViewById<Button>(R.id.box_style).apply {
            val prefs = profilePreferences(LookupActivity.PREFS)
            fun current() = OverlayView.BoxStyle.of(prefs.getString(LookupActivity.KEY_BOXES, null))
            fun show() {
                text = getString(R.string.box_style, boxStyleLabel(current()))
            }
            show()
            setOnClickListener {
                val styles = OverlayView.BoxStyle.entries
                pickOne(R.string.box_style_title, styles.map { it.key }, { boxStyleLabel(OverlayView.BoxStyle.of(it)) }, current().key) {
                    prefs.edit().putString(LookupActivity.KEY_BOXES, it).apply()
                    show()
                }
            }
        }
        findViewById<CheckBox>(R.id.pause_media).apply {
            val prefs = profilePreferences(LookupActivity.PREFS)
            isChecked = prefs.getBoolean(LookupActivity.KEY_PAUSE_MEDIA, true)
            setOnCheckedChangeListener { _, checked -> prefs.edit().putBoolean(LookupActivity.KEY_PAUSE_MEDIA, checked).apply() }
        }
        findViewById<CheckBox>(R.id.kana_ranks_in_word_lists).apply {
            isChecked = DictionarySettings(this@MainActivity).kanaRanksInWordLists
            setOnCheckedChangeListener { _, checked -> DictionarySettings(this@MainActivity).kanaRanksInWordLists = checked }
        }
        findViewById<CheckBox>(R.id.average_frequencies).apply {
            isChecked = DictionarySettings(this@MainActivity).averageFrequencies
            setOnCheckedChangeListener { _, checked -> DictionarySettings(this@MainActivity).averageFrequencies = checked }
        }
        // The results' switches: pitch accent forms, kanji by dictionary
        val results = DictionarySettings(this)
        for ((id, setting) in listOf(
            R.id.pitch_accent_text to results::pitchAccentText,
            R.id.pitch_accent_position to results::pitchAccentPosition,
            R.id.pitch_accent_graph to results::pitchAccentGraph,
            R.id.kanji_by_dictionary to results::kanjiByDictionary,
        )) {
            findViewById<CheckBox>(id).apply {
                isChecked = setting.get()
                setOnCheckedChangeListener { _, checked -> setting.set(checked) }
            }
        }
        setUpLook()
        showLookupOptions()
        showSentenceParsing()
        findViewById<Button>(R.id.check_updates).setOnClickListener { checkForUpdates() }
        findViewById<Button>(R.id.update_banner_button).setOnClickListener { confirmUpdate(dictionaries.dictionaries()) }
        findViewById<CheckBox>(R.id.weekly_update_check).apply {
            isChecked = DictionarySettings(this@MainActivity).weeklyUpdateCheck
            setOnCheckedChangeListener { _, checked -> DictionarySettings(this@MainActivity).weeklyUpdateCheck = checked }
        }
        findViewById<Button>(R.id.export_collection).setOnClickListener {
            val name = "hiroi-dictionaries-${java.time.LocalDate.now()}.zip"
            FileTransfer.askSaveOrSend(
                this, getString(R.string.export_collection),
                save = {
                    @Suppress("DEPRECATION")
                    startActivityForResult(FileTransfer.saveIntent(name), REQUEST_EXPORT_COLLECTION)
                },
                send = {
                    val file = FileTransfer.sendFile(this, name)
                    exportCollection({ file.outputStream() }) { runOnUiThread { FileTransfer.send(this, file) } }
                },
            )
        }
        findViewById<Button>(R.id.import_collection).setOnClickListener {
            @Suppress("DEPRECATION")
            startActivityForResult(FileTransfer.openIntent(), REQUEST_IMPORT_COLLECTION)
        }
        setUpAudio()
        setUpTranslation()
        val shareTargets = findViewById<Button>(R.id.share_targets)
        fun showShareTargets() {
            shareTargets.text = getString(R.string.share_targets, ShareTargets.load(this).joinToString(", ") { it.name }.ifEmpty { getString(R.string.sort_none) })
        }
        showShareTargets()
        shareTargets.setOnClickListener { ShareTargets.edit(this) { showShareTargets() } }
        findViewById<Button>(R.id.add_profile).setOnClickListener { askAddProfile() }
        findViewById<Button>(R.id.export_settings).setOnClickListener { askExportSettings() }
        findViewById<Button>(R.id.import_settings).setOnClickListener {
            @Suppress("DEPRECATION")
            startActivityForResult(FileTransfer.openIntent(), REQUEST_IMPORT_SETTINGS)
        }
        val examples = findViewById<LinearLayout>(R.id.example_sentences)
        // One view per sentence, so each gets its own box in the overlay.
        for (sentence in resources.getStringArray(R.array.example_sentences)) {
            examples.addView(TextView(this).apply {
                text = sentence
                textSize = 20f
                setPadding(0, (6 * resources.displayMetrics.density).toInt(), 0, 0)
            })
        }
        findViewById<ImageView>(R.id.example_image).setImageBitmap(exampleImage())
        setUpAnki()
        DictionaryImports.onChange = onImports
        DictionaryImports.onProgress = findViewById<ImportList>(R.id.import_list)::showProgress
        val restored = savedInstanceState?.getString(KEY_PAGE)?.let(Page::valueOf)
        if (restored != null) showPage(restored, back = savedInstanceState.getString(KEY_BACK)?.let(Page::valueOf)) else showPage(pageFrom(intent))
        showImports()
        if (savedInstanceState == null) importFrom(intent)
    }

    /** Yomitan's "Maximum number of results" and "Text scan length" */
    private fun showLookupOptions() {
        val settings = DictionarySettings(this)
        findViewById<Button>(R.id.max_results).apply {
            text = getString(R.string.max_results, settings.maxResults)
            setOnClickListener {
                val range = DictionarySettings.MAX_RESULTS
                askNumber(R.string.max_results_title, getString(R.string.max_results_message, range.first, range.last, DictionarySettings.DEFAULT_MAX_RESULTS),
                    settings.maxResults, DictionarySettings.DEFAULT_MAX_RESULTS, range) { settings.maxResults = it; showLookupOptions() }
            }
        }
        findViewById<Button>(R.id.scan_length).apply {
            text = getString(R.string.scan_length, settings.scanLength)
            setOnClickListener {
                val range = DictionarySettings.SCAN_LENGTHS
                askNumber(R.string.scan_length_title, getString(R.string.scan_length_message, range.first, range.last, DictionarySettings.DEFAULT_SCAN_LENGTH),
                    settings.scanLength, DictionarySettings.DEFAULT_SCAN_LENGTH, range) { settings.scanLength = it; showLookupOptions() }
            }
        }
    }

    /** Asks for a number in [range], [value] to start with; [default] for the neutral button. */
    private fun askNumber(title: Int, message: String, value: Int, default: Int, range: IntRange, set: (Int) -> Unit) {
        val pad = (20 * resources.displayMetrics.density).toInt()
        val input = EditText(this).apply {
            inputType = InputType.TYPE_CLASS_NUMBER
            setText(value.toString())
            selectAll()
        }
        AlertDialog.Builder(this)
            .setTitle(title)
            .setMessage(message)
            .setView(LinearLayout(this).apply {
                setPadding(pad, 0, pad, 0)
                addView(input, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, WRAP_CONTENT))
            })
            .setPositiveButton(R.string.done) { _, _ -> input.text.toString().toIntOrNull()?.let { set(it.coerceIn(range)) } }
            .setNeutralButton(R.string.number_default) { _, _ -> set(default) }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    private val sentenceModeLabels = mapOf(
        "custom" to R.string.sentence_mode_custom, "custom-no-newlines" to R.string.sentence_mode_custom_no_newlines,
        "newlines" to R.string.sentence_mode_newlines, "none" to R.string.sentence_mode_none,
    )

    /** Yomitan's "Sentence parsing": how far around a word its sentence is looked for, and what ends it */
    private fun showSentenceParsing() {
        val settings = DictionarySettings(this)
        val parsing = settings.sentenceParsing
        findViewById<Button>(R.id.sentence_extent).apply {
            text = getString(R.string.sentence_extent, parsing.scanExtent)
            setOnClickListener {
                val range = SENTENCE_EXTENTS
                askNumber(R.string.sentence_extent_title, getString(R.string.sentence_extent_message, range.first, range.last, SentenceParsing.DEFAULT_EXTENT),
                    parsing.scanExtent, SentenceParsing.DEFAULT_EXTENT, range) { settings.sentenceParsing = settings.sentenceParsing.copy(scanExtent = it); showSentenceParsing() }
            }
        }
        findViewById<Button>(R.id.sentence_mode).apply {
            text = getString(R.string.sentence_mode, getString(sentenceModeLabels.getValue(parsing.mode)))
            setOnClickListener {
                val modes = SentenceParsing.MODES
                AlertDialog.Builder(this@MainActivity)
                    .setTitle(R.string.sentence_title)
                    .setSingleChoiceItems(modes.map { getString(sentenceModeLabels.getValue(it)) }.toTypedArray(), modes.indexOf(parsing.mode)) { dialog, which ->
                        settings.sentenceParsing = settings.sentenceParsing.copy(mode = modes[which])
                        showSentenceParsing()
                        dialog.dismiss()
                    }
                    .show()
            }
        }
        findViewById<Button>(R.id.sentence_characters).apply {
            val on = parsing.characters.filter { it.enabled }
            text = getString(R.string.sentence_characters, on.joinToString(" ") { c -> c.character1 + (c.character2?.toString() ?: "") }.ifEmpty { getString(R.string.sort_none) })
            // Only the modes with termination characters use them
            isEnabled = parsing.mode.startsWith("custom")
            setOnClickListener { editTerminationCharacters() }
        }
    }

    /**
     * Yomitan's "Sentence termination characters": a row per character or pair of quote marks,
     * with whether it's on and part of the sentence after or before it; saved with Done.
     */
    private fun editTerminationCharacters(characters: List<SentenceParsing.Terminator> = DictionarySettings(this).sentenceParsing.characters) {
        val density = resources.displayMetrics.density
        val pad = (20 * density).toInt()
        val cell = (44 * density).toInt()
        val rows = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        /** Each row's terminator as it's edited now; null where it's not one (a character missing) */
        val readers = ArrayList<() -> SentenceParsing.Terminator?>()
        fun header() = LinearLayout(this).apply {
            for (label in listOf(R.string.sentence_characters_on, R.string.sentence_characters_opening, R.string.sentence_characters_closing,
                R.string.sentence_characters_start, R.string.sentence_characters_end)) {
                addView(TextView(this@MainActivity).apply {
                    setText(label)
                    textSize = 12f
                    alpha = 0.7f
                    gravity = Gravity.CENTER
                }, LinearLayout.LayoutParams(cell, WRAP_CONTENT))
            }
        }
        /** A row for [terminator]; a new, empty one ([quote]: for quote marks) if null */
        fun addRow(terminator: SentenceParsing.Terminator?, quote: Boolean = terminator?.isQuote == true) {
            fun box(checked: Boolean) = CheckBox(this).apply { isChecked = checked }
            fun char(c: Char?, enabled: Boolean) = EditText(this).apply {
                filters = arrayOf(android.text.InputFilter.LengthFilter(1))
                setSingleLine()
                gravity = Gravity.CENTER
                setText(c?.toString().orEmpty())
                isEnabled = enabled
            }
            val row = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL }
            val on = box(terminator?.enabled ?: true)
            val first = char(terminator?.character1, true)
            val second = char(terminator?.character2, quote)
            val start = box(terminator?.includeAtStart ?: false)
            // As Yomitan's: a character is part of the sentence before it, quote marks aren't
            val end = box(terminator?.includeAtEnd ?: !quote)
            for (view in listOf(on, first, second, start, end)) row.addView(view, LinearLayout.LayoutParams(cell, WRAP_CONTENT))
            val reader = {
                first.text.singleOrNull()?.let { c1 ->
                    val c2 = if (quote) second.text.singleOrNull() ?: return@let null else null
                    SentenceParsing.Terminator(c1, c2, start.isChecked, end.isChecked, on.isChecked)
                }
            }
            readers += reader
            row.addView(TextView(this).apply {
                text = "✕"
                contentDescription = getString(R.string.sentence_characters_remove)
                gravity = Gravity.CENTER
                setOnClickListener {
                    rows.removeView(row)
                    readers.remove(reader)
                }
            }, LinearLayout.LayoutParams(cell, cell))
            rows.addView(row)
        }
        characters.forEach { addRow(it) }
        val form = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, pad / 2, pad, 0)
            addView(TextView(this@MainActivity).apply {
                setText(R.string.sentence_characters_hint)
                setPadding(0, 0, 0, pad / 2)
            })
            addView(header())
            addView(rows)
            addView(LinearLayout(this@MainActivity).apply {
                addView(Button(this@MainActivity).apply {
                    setText(R.string.sentence_characters_add)
                    setOnClickListener { addRow(null, quote = false) }
                }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
                addView(Button(this@MainActivity).apply {
                    setText(R.string.sentence_characters_add_quote)
                    setOnClickListener { addRow(null, quote = true) }
                }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            })
        }
        lateinit var dialog: AlertDialog
        dialog = AlertDialog.Builder(this)
            .setTitle(R.string.sentence_characters_title)
            .setView(ScrollView(this).apply { addView(form) })
            .setPositiveButton(R.string.done) { _, _ ->
                val settings = DictionarySettings(this)
                settings.sentenceParsing = settings.sentenceParsing.copy(characters = readers.mapNotNull { it() })
                showSentenceParsing()
            }
            .setNeutralButton(R.string.sentence_characters_reset, null)
            .setNegativeButton(android.R.string.cancel, null)
            .create()
        dialog.setOnShowListener {
            // Starting again from Yomitan's, still to be saved with Done
            dialog.getButton(AlertDialog.BUTTON_NEUTRAL).setOnClickListener {
                rows.removeAllViews()
                readers.clear()
                SentenceParsing.DEFAULT_CHARACTERS.forEach { addRow(it) }
            }
        }
        dialog.show()
    }

    /** The results' text size, long results and custom CSS ([DictionarySettings.look]), which an open overlay takes with its next lookup */
    private fun setUpLook() {
        val settings = DictionarySettings(this)
        val sizes = DictionarySettings.FONT_SIZES
        val value = findViewById<TextView>(R.id.font_size_value)
        value.text = getString(R.string.font_size_value, settings.fontSize)
        findViewById<SeekBar>(R.id.font_size).apply {
            max = sizes.last - sizes.first
            progress = settings.fontSize - sizes.first
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(bar: SeekBar, progress: Int, fromUser: Boolean) {
                    value.text = getString(R.string.font_size_value, sizes.first + progress)
                    if (fromUser) settings.fontSize = sizes.first + progress
                }

                override fun onStartTrackingTouch(bar: SeekBar) {}

                override fun onStopTrackingTouch(bar: SeekBar) {}
            })
        }
        // Long results in steps of 10 lines, the first step off
        val linesValue = findViewById<TextView>(R.id.long_lines_value)
        val lineSteps = DictionarySettings.LONG_LINES.step(10).toList()
        fun linesText(lines: Int) = if (lines == 0) getString(R.string.long_lines_off) else getString(R.string.long_lines_value, lines)
        linesValue.text = linesText(settings.longLines)
        findViewById<SeekBar>(R.id.long_lines).apply {
            max = lineSteps.size
            progress = if (settings.longLines == 0) 0 else lineSteps.indexOfFirst { it >= settings.longLines }.let { if (it < 0) lineSteps.size else it + 1 }
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(bar: SeekBar, progress: Int, fromUser: Boolean) {
                    val lines = if (progress == 0) 0 else lineSteps[progress - 1]
                    linesValue.text = linesText(lines)
                    if (fromUser) settings.longLines = lines
                }

                override fun onStartTrackingTouch(bar: SeekBar) {}

                override fun onStopTrackingTouch(bar: SeekBar) {}
            })
        }
        val css = findViewById<Button>(R.id.custom_css)
        fun showCss() {
            val lines = settings.customCss.lines().count { it.isNotBlank() }
            css.text = if (lines == 0) getString(R.string.custom_css_none) else resources.getQuantityString(R.plurals.custom_css_lines, lines, lines)
        }
        showCss()
        css.setOnClickListener {
            val editor = EditText(this).apply {
                setText(settings.customCss)
                typeface = Typeface.MONOSPACE
                textSize = 12f
                gravity = Gravity.TOP or Gravity.START
                inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
                setHorizontallyScrolling(true)
                minLines = 8
            }
            AlertDialog.Builder(this)
                .setTitle(R.string.custom_css_title)
                .setView(FrameLayout(this).apply {
                    val pad = (20 * resources.displayMetrics.density).toInt()
                    setPadding(pad, 0, pad, 0)
                    addView(editor)
                })
                .setPositiveButton(android.R.string.ok) { _, _ ->
                    settings.customCss = editor.text.toString()
                    showCss()
                }
                .setNeutralButton(R.string.custom_css_clear) { _, _ ->
                    settings.customCss = ""
                    showCss()
                }
                .setNegativeButton(android.R.string.cancel, null)
                .show()
        }
    }

    /** The settings' pages, with their titles */
    private enum class Page(val view: Int, val title: Int) {
        SETTINGS(R.id.page_settings, R.string.settings_title),
        SETUP(R.id.page_setup, R.string.page_setup),
        DICTIONARIES(R.id.page_dictionaries, R.string.page_dictionaries),
        RESULTS(R.id.page_results, R.string.page_results),
        AUDIO(R.id.page_audio, R.string.audio_title),
        TRANSLATION(R.id.page_translation, R.string.translation_title),
        ANKI(R.id.page_anki, R.string.page_anki),
        MARKS(R.id.page_marks, R.string.marks_section),
        SHARING(R.id.page_sharing, R.string.share_title),
        PROFILES(R.id.page_profiles, R.string.profiles_title),
        BACKUP(R.id.page_backup, R.string.settings_backup_title),
        USAGE(R.id.page_usage, R.string.page_usage),
        CHANGELOG(R.id.page_changelog, R.string.changelog_title),
        ABOUT(R.id.page_about, R.string.about_title),
    }

    /** The page showing; null while the home screen is */
    private var page: Page? = null

    /** Where back goes from [page]: Settings, or the home screen for a page opened there */
    private var back: Page? = null

    /** The page an intent's [EXTRA_PAGE] names, e.g. `usage`, or `try` for Help at Try it (scripts/emulator.sh app) */
    private fun pageFrom(intent: Intent): Page? {
        val name = intent.getStringExtra(EXTRA_PAGE) ?: return null
        if (name == PAGE_TRY) {
            openHelpTry = true
            return Page.USAGE
        }
        return Page.entries.firstOrNull { it.name.equals(name, ignoreCase = true) }
    }

    /**
     * Shows [shown], from its top, or the home screen if null. Back goes to [back]: from a
     * settings page to Settings, unless it was opened on the home screen.
     */
    private fun showPage(shown: Page?, back: Page? = Page.SETTINGS.takeIf { shown != null && shown != Page.SETTINGS }) {
        if (shown != page) this.back = back
        // How imports went is said until the page is left
        if (page == Page.DICTIONARIES && shown != page) {
            if (!DictionaryImports.running && DictionaryImports.asking.isEmpty()) DictionaryImports.clearFinished()
            if (findViewById<View>(R.id.check_updates).isEnabled) findViewById<View>(R.id.update_check).visibility = View.GONE
        }
        page = shown
        findViewById<View>(R.id.home).visibility = if (shown == null) View.VISIBLE else View.GONE
        for (p in Page.entries) findViewById<View>(p.view).visibility = if (p == shown) View.VISIBLE else View.GONE
        setTitle(shown?.title ?: R.string.app_name)
        actionBar?.setDisplayHomeAsUpEnabled(shown != null)
        // With more than one profile, which one's settings these are
        val profiles = Profiles(this)
        actionBar?.subtitle = profiles.list().takeIf { it.size > 1 }?.let { getString(R.string.profile_subtitle, profiles.get(profile.profile)?.name) }
        when (shown) {
            null -> showHome()
            else -> {
                if (shown == Page.SETTINGS) showSettings()
                if (shown == Page.SETUP) placeSetupSteps(onHome = false)
                // A database copied there by hand meanwhile
                if (shown == Page.AUDIO) showLocalAudio()
                if (shown == Page.ABOUT) showAbout()
                if (shown == Page.USAGE) showHelp()
                if (shown == Page.CHANGELOG) showChangelog()
                if (shown == Page.DICTIONARIES) checkForUpdatesWeekly()
                if (shown == Page.PROFILES) showProfiles()
                // Asked of DeepL only when the page is opened
                if (shown == Page.TRANSLATION) showDeepLUsage()
                findViewById<ScrollView>(shown.view).scrollTo(0, 0)
            }
        }
    }

    /**
     * The home screen: what needs a look ([showNotices]), what Hiroi is used for, in cards (search,
     * translate, the camera, the lookups, the saved screens), and Settings. Until the
     * accessibility service is on, the setup steps come before Settings, with the pages that are
     * steps too (dictionaries, Anki, trying it) and their numbers. Without [check], after one, it
     * doesn't look for dictionary updates and duplicates again.
     */
    private fun showHome(check: Boolean = true) {
        val ready = accessibilityServiceEnabled()
        placeSetupSteps(onHome = !ready)
        val main = findViewById<LinearLayout>(R.id.home_main)
        main.removeAllViews()
        main.addView(homeCard(R.drawable.ic_search, getString(R.string.search_title), getString(R.string.home_search_summary)) {
            startActivity(SearchActivity.intent(this))
        })
        val translation = TranslationSettings(this)
        val translator = translation.services.firstOrNull { it.inPlace }?.let { TranslationServices.label(this, it, withDetail = false) }
        main.addView(homeCard(
            R.drawable.ic_translate, getString(R.string.translate_title),
            getString(R.string.home_translate_summary, TargetLanguage.of(translation.pageLanguage).name, translator ?: getString(R.string.sort_none)),
        ) {
            startActivity(TranslateActivity.intent(this))
        })
        main.addView(homeCard(R.drawable.ic_camera, getString(R.string.camera_title), getString(R.string.home_camera_summary)) {
            startActivity(CameraActivity.intent(this))
        })
        main.addView(homeCard(R.drawable.ic_kanji_writing, getString(R.string.kanji_title), getString(R.string.home_kanji_summary)) {
            startActivity(KanjiActivity.intent(this))
        })
        val history = RustHistory.period(this, null)
        val historySummary = if (history.words == 0 && history.cards == 0) getString(R.string.page_stats_none)
        else resources.getQuantityString(R.plurals.page_stats_words, history.words, history.words) + " · " +
            resources.getQuantityString(R.plurals.page_stats_cards, history.cards, history.cards)
        main.addView(homeCard(R.drawable.ic_lookups, getString(R.string.stats_title), historySummary) {
            startActivity(Intent(this, StatsActivity::class.java))
        })
        val saved = SavedScreens(this).count()
        main.addView(homeCard(R.drawable.ic_saved_screens, getString(R.string.saved_screens_title), resources.getQuantityString(R.plurals.page_saved_screens_summary, saved, saved)) {
            startActivity(Intent(this, SavedScreensActivity::class.java))
        })

        val list = findViewById<LinearLayout>(R.id.home_pages)
        list.removeAllViews()
        fun row(page: Page, summary: String, title: String) = list.addView(pageRow(title, summary) { showPage(page, back = null) })
        if (!ready) {
            row(Page.DICTIONARIES, dictionariesSummary(), getString(R.string.step_dictionaries))
            row(Page.ANKI, getString(R.string.page_anki_summary), getString(R.string.step_anki))
            list.addView(pageRow(getString(R.string.step_example), getString(R.string.page_usage_summary)) {
                openHelpTry = true
                showPage(Page.USAGE, back = null)
            })
        }
        val updateCount = foundUpdates.pending(dictionaries.dictionaries()).size
        val settingsSummary = if (updateCount == 0) getString(R.string.settings_summary)
        else resources.getQuantityString(R.plurals.settings_summary_updates, updateCount, getString(R.string.settings_summary), updateCount)
        list.addView(pageRow(getString(R.string.settings_title), settingsSummary, R.drawable.ic_settings) { showPage(Page.SETTINGS) })
        showNotices()
        if (!check) return
        checkDuplicates()
        checkForUpdatesWeekly()
    }

    /**
     * What's wrong or missing in the setup, then news, at the top of the home screen: the service
     * off, dictionaries missing, off, damaged or with updates, Anki's settings, duplicates in the
     * cards' deck, and What's new after an update.
     */
    private fun showNotices() {
        val notices = ArrayList<Notice>()
        fun notice(title: String, summary: String, problem: Boolean = true, icon: Int = R.drawable.ic_warning, open: () -> Unit) {
            notices += Notice(icon, title, summary, problem, open)
        }
        fun toPage(page: Page): () -> Unit = { showPage(page, back = null) }
        if (!accessibilityServiceEnabled()) {
            notice(getString(R.string.notice_service_off), getString(if (serviceWasOn()) R.string.notice_service_stopped_summary else R.string.notice_service_off_summary)) {
                open(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS))
            }
        } else if (!runsInBackground()) {
            // With the service on, a phone that may stop Hiroi would switch it off again
            notice(getString(R.string.home_background), getString(R.string.home_background_summary), open = toPage(Page.SETUP))
        }

        val asking = DictionaryImports.asking
        if (asking.isNotEmpty()) {
            notice(getString(R.string.notice_import_asking), asking.joinToString("\n") { it.text }, open = toPage(Page.DICTIONARIES))
        }
        val failed = DictionaryImports.items.filter { it.state == DictionaryImports.State.FAILED }
        if (failed.isNotEmpty()) {
            notice(getString(R.string.notice_import_failed), failed.joinToString("\n") { "${it.name}: ${it.text}" }, open = toPage(Page.DICTIONARIES))
        }
        val installed = dictionaries.dictionaries()
        val names = DictionarySettings(this)
        if (installed.isEmpty()) {
            // Unless the first ones are on their way
            if (!DictionaryImports.running) notice(getString(R.string.notice_no_dictionaries), getString(R.string.page_dictionaries_none), open = toPage(Page.DICTIONARIES))
        } else if (installed.none { it.enabled }) {
            notice(getString(R.string.notice_dictionaries_off), getString(R.string.notice_dictionaries_off_summary), open = toPage(Page.DICTIONARIES))
        }
        val broken = installed.filter { it.id in dictionaryProblems }
        if (broken.isNotEmpty()) {
            notice(
                resources.getQuantityString(R.plurals.notice_dictionaries_damaged, broken.size, broken.size),
                getString(R.string.notice_dictionaries_damaged_summary, broken.joinToString(", ") { names.name(it.title) }),
                open = toPage(Page.DICTIONARIES),
            )
        }

        val format = anki.cardFormat
        if (anki.ankiDroid && (anki.enabled || format.complete) && !AnkiDroidApi.hasPermission(this)) {
            notice(
                getString(R.string.notice_anki), getString(if (AnkiDroidApi.installed(this)) R.string.ankidroid_permission_missing else R.string.ankidroid_missing),
                open = toPage(Page.ANKI),
            )
        }
        if (!format.complete && (format.deck.isNotEmpty() || format.model.isNotEmpty())) {
            notice(getString(R.string.notice_cards), getString(R.string.notice_cards_summary), open = toPage(Page.ANKI))
        }
        duplicatesNotice()?.let { notices += it }

        val pending = foundUpdates.pending(installed)
        val updates = installed.filter { it.id in pending && it.id !in DictionaryImports.updating }
        if (updates.isNotEmpty()) {
            notice(
                resources.getQuantityString(R.plurals.notice_updates, updates.size, updates.size), updates.joinToString(", ") { names.name(it.title) },
                problem = false, icon = R.drawable.ic_download,
            ) {
                showPage(Page.DICTIONARIES, back = null)
                confirmUpdate(updates)
            }
        }
        val seen = seenVersion()
        if (seen.updated) {
            notice(
                getString(R.string.changelog_title), getString(R.string.page_changelog_updated, seen.seen, BuildConfig.VERSION_NAME),
                problem = false, icon = R.drawable.ic_new, open = toPage(Page.CHANGELOG),
            )
        }
        findViewById<NoticeSlider>(R.id.home_notices).show(notices)
    }

    /** The cards' deck's duplicates as last found ([checkDuplicates]), with the card format they were found for */
    private var duplicates: Pair<CardFormat, List<RustSetup.Duplicate>>? = null

    private var checkingDuplicates = false

    /**
     * Asks Anki for the cards' deck's duplicates ([RustSetup.duplicates]), off the main thread, each
     * time the home screen shows, and shows the warning if there are any. When Anki can't be
     * reached, the warning stays as it was, and nothing is said.
     */
    private fun checkDuplicates() {
        val format = anki.cardFormat
        if (!format.complete || checkingDuplicates) return
        checkingDuplicates = true
        ankiChecks.execute {
            val found = runCatching { if (!format.complete) emptyList() else RustSetup.duplicates(this, anki.client(DUPLICATES_TIMEOUT_MS), format.toJson()) }
            runOnUiThread {
                checkingDuplicates = false
                if (isDestroyed) return@runOnUiThread
                found.fold({ duplicates = format to it }, { Log.i(TAG, "No duplicate check: ${it.message}") })
                if (page == null) showNotices()
            }
        }
    }

    /**
     * The home screen's warning: the words with more than one note in the cards' deck, as last
     * found for the card format as it is, a tap listing them; null while all of them are hidden.
     */
    private fun duplicatesNotice(): Notice? {
        val (format, all) = duplicates?.takeIf { it.first == anki.cardFormat } ?: return null
        // Unless all of them were hidden: the warning comes back with another duplicate, or note of one
        val hidden = hiddenDuplicates()
        if (all.all { hidden.containsAll(it.ids) }) return null
        val words = all.take(DUPLICATES_NAMED).joinToString("、", transform = ::duplicateLabel) + if (all.size > DUPLICATES_NAMED) "…" else ""
        return Notice(
            R.drawable.ic_warning, getString(R.string.home_duplicates, format.deck),
            resources.getQuantityString(R.plurals.home_duplicates_summary, all.size, all.size, words),
        ) { listDuplicates(format.deck, all) }
    }

    /** A duplicate's word, with its context if it has one */
    private fun duplicateLabel(duplicate: RustSetup.Duplicate) =
        if (duplicate.context.isEmpty()) duplicate.word else getString(R.string.duplicates_with_context, duplicate.word, duplicate.context)

    /**
     * The duplicates, each with how many notes it has: a tap shows its notes in Anki, Show all
     * shows all of them; Hide hides the warning until another duplicate (or note of one) comes.
     */
    private fun listDuplicates(deck: String, all: List<RustSetup.Duplicate>) {
        val items = all.map { duplicateLabel(it) + " · " + resources.getQuantityString(R.plurals.duplicates_notes, it.ids.size, it.ids.size) }
        AlertDialog.Builder(this)
            .setTitle(getString(R.string.duplicates_title, deck))
            .setItems(items.toTypedArray()) { _, which -> browseNotes(all[which].ids) }
            .setNeutralButton(R.string.duplicates_browse_all) { _, _ -> browseNotes(all.flatMap { it.ids }) }
            .setNegativeButton(R.string.duplicates_hide) { _, _ ->
                duplicatesPrefs().edit().putStringSet(hiddenKey(), all.flatMap { it.ids }.mapTo(HashSet(), Long::toString)).apply()
                showNotices()
                Toast.makeText(this, R.string.duplicates_hidden, Toast.LENGTH_LONG).show()
            }
            .setPositiveButton(R.string.duplicates_close, null)
            .show()
    }

    /**
     * Notes [ids] in Anki's card browser: AnkiDroid's when it's on this phone and reached directly
     * or at this phone's address, AnkiConnect's guiBrowse otherwise (as a result's ＋ Anki does).
     */
    private fun browseNotes(ids: List<Long>) {
        val query = "nid:" + ids.joinToString(",")
        val local = anki.ankiDroid || runCatching { Uri.parse(anki.url).host }.getOrNull() in setOf("127.0.0.1", "localhost")
        ankiChecks.execute {
            if (local && AnkiDroidApi.browse(this, query, ids.first())) return@execute
            runCatching { anki.client().guiBrowse(query) }.exceptionOrNull()?.let { error ->
                runOnUiThread { Toast.makeText(this, getString(R.string.anki_unreachable, error.message ?: error.javaClass.simpleName), Toast.LENGTH_LONG).show() }
            }
        }
    }

    /** Where hidden duplicates are kept, apart from the settings and their backup */
    private fun duplicatesPrefs() = getSharedPreferences(DUPLICATES_PREFS, MODE_PRIVATE)

    /** The settings profile's hidden duplicates' key: each profile has its own cards' deck */
    private fun hiddenKey() = KEY_HIDDEN_DUPLICATES + profile.profile

    /** The notes of the duplicates last hidden */
    private fun hiddenDuplicates(): Set<Long> =
        duplicatesPrefs().getStringSet(hiddenKey(), null).orEmpty().mapNotNullTo(HashSet(), String::toLongOrNull)

    /** The installed dictionaries and how many have updates, for their page's row */
    private fun dictionariesSummary(): String {
        val all = dictionaries.dictionaries()
        val installed = all.size
        val updateCount = foundUpdates.pending(all).size
        return if (installed == 0) getString(R.string.page_dictionaries_none)
        else resources.getQuantityString(R.plurals.page_dictionaries_summary, installed, installed).let { count ->
            if (updateCount == 0) count else getString(R.string.page_dictionaries_updates, count, updateCount)
        }
    }

    /** Settings: all the settings' pages, each with a line on what's in it */
    private fun showSettings() {
        val ready = accessibilityServiceEnabled()
        val list = findViewById<LinearLayout>(R.id.settings_pages)
        list.removeAllViews()
        fun row(page: Page, summary: String) = list.addView(pageRow(getString(page.title), summary) { showPage(page) })
        val assistant = getSystemService(RoleManager::class.java).isRoleHeld(RoleManager.ROLE_ASSISTANT)
        row(Page.SETUP, getString(R.string.page_setup_summary, getString(if (ready) R.string.status_on else R.string.status_off), getString(if (assistant) R.string.status_on else R.string.status_off)))
        row(Page.DICTIONARIES, dictionariesSummary())
        val profiles = Profiles(this)
        val profileCount = profiles.list().size
        row(
            Page.PROFILES,
            if (profileCount < 2) getString(R.string.page_profiles_one)
            else resources.getQuantityString(R.plurals.page_profiles_summary, profileCount, profileCount, profiles.get(profile.profile)?.name),
        )
        row(Page.RESULTS, getString(R.string.page_results_summary))
        row(Page.AUDIO, getString(R.string.page_audio_summary))
        row(Page.TRANSLATION, getString(R.string.page_translation_summary))
        row(Page.ANKI, getString(R.string.page_anki_summary))
        row(Page.MARKS, getString(R.string.page_marks_summary))
        row(Page.SHARING, getString(R.string.page_sharing_summary))
        row(Page.BACKUP, getString(R.string.page_backup_summary))
        row(Page.USAGE, getString(R.string.page_usage_summary))
        val seen = seenVersion()
        row(
            Page.CHANGELOG,
            if (seen.updated) getString(R.string.page_changelog_updated, seen.seen, BuildConfig.VERSION_NAME)
            else getString(R.string.page_changelog_summary, BuildConfig.VERSION_NAME),
        )
        row(Page.ABOUT, getString(R.string.page_about_summary, versionName(), BuildConfig.GIT_COMMIT))
    }

    /** CHANGELOG.md, which the build puts in the assets */
    private val changelog by lazy { assets.open(CHANGELOG_ASSET).bufferedReader().use { it.readText() } }

    /**
     * The version What's new was last opened in, and whether it's older than this build's. The
     * first time Hiroi starts with a version, that's the one seen: there's nothing new to point out
     * after installing it.
     */
    private fun seenVersion(): RustSetup.News {
        val prefs = getSharedPreferences(CHANGELOG_PREFS, MODE_PRIVATE)
        val news = RustSetup.changelog("", BuildConfig.VERSION_NAME, prefs.getString(KEY_SEEN_VERSION, null))
        if (!prefs.contains(KEY_SEEN_VERSION)) prefs.edit().putString(KEY_SEEN_VERSION, news.seen).apply()
        return news
    }

    /**
     * What's new: every version's changes up to this build's (CHANGELOG.md's newest,
     * app/build.gradle.kts), newest first (the Rust core makes the HTML), and after an update the
     * version used before ([seenVersion]).
     */
    private fun showChangelog() {
        val prefs = getSharedPreferences(CHANGELOG_PREFS, MODE_PRIVATE)
        val news = RustSetup.changelog(changelog, BuildConfig.VERSION_NAME, prefs.getString(KEY_SEEN_VERSION, null))
        findViewById<TextView>(R.id.changelog_updated).apply {
            visibility = if (news.updated) View.VISIBLE else View.GONE
            text = getString(R.string.changelog_updated, news.seen)
        }
        findViewById<TextView>(R.id.changelog_text).apply {
            text = Html.fromHtml(news.html, Html.FROM_HTML_MODE_LEGACY or Html.FROM_HTML_SEPARATOR_LINE_BREAK_LIST_ITEM)
            movementMethod = LinkMovementMethod.getInstance()
        }
        prefs.edit().putString(KEY_SEEN_VERSION, BuildConfig.VERSION_NAME).apply()
    }

    private fun versionName() = runCatching { packageManager.getPackageInfo(packageName, 0).versionName }.getOrNull() ?: "?"

    /**
     * The About page: the version and the commit the APK was built from (podman-build-apk.sh puts
     * it in), Yomitan's code and Android's version, to copy into a bug report; and the licenses.
     */
    private fun showAbout() {
        val dirty = BuildConfig.GIT_COMMIT.endsWith("-dirty")
        val commit = BuildConfig.GIT_COMMIT.removeSuffix("-dirty") + BuildConfig.GIT_DATE.takeIf { it.isNotEmpty() }?.let { " ($it)" }.orEmpty()
        val version = getString(
            R.string.about_version, versionName(), commit, if (dirty) getString(R.string.about_dirty) else "",
            AnkiTemplates.version(this), Build.VERSION.RELEASE,
        )
        findViewById<TextView>(R.id.about_version).text = version
        findViewById<Button>(R.id.about_copy).setOnClickListener {
            getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText(getString(R.string.about_title), version))
            Toast.makeText(this, R.string.about_copied, Toast.LENGTH_SHORT).show()
        }
        findViewById<TextView>(R.id.about_text).apply {
            text = Html.fromHtml(getString(R.string.about_text), Html.FROM_HTML_MODE_LEGACY)
            movementMethod = LinkMovementMethod.getInstance()
        }
    }

    /** The setup steps on the home screen, or on their own page. */
    private fun placeSetupSteps(onHome: Boolean) {
        val steps = findViewById<View>(R.id.setup_steps)
        val home = findViewById<LinearLayout>(R.id.home_setup)
        val into = if (onHome) home else findViewById<LinearLayout>(R.id.page_setup_content)
        if (steps.parent !== into) {
            (steps.parent as ViewGroup).removeView(steps)
            into.addView(steps)
        }
        home.visibility = if (onHome) View.VISIBLE else View.GONE
    }

    /** A row in a list of pages: a page's [title] and [summary] (after its [icon], if any), opening it on a tap. */
    private fun pageRow(title: String, summary: String, icon: Int? = null, open: () -> Unit): View {
        val density = resources.displayMetrics.density
        return LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, (12 * density).toInt(), 0, (12 * density).toInt())
            background = obtainStyledAttributes(intArrayOf(android.R.attr.selectableItemBackground)).run {
                getDrawable(0).also { recycle() }
            }
            setOnClickListener { open() }
            if (icon != null) addView(ImageView(this@MainActivity).apply {
                setImageResource(icon)
                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            }, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { marginEnd = (16 * density).toInt() })
            addView(LinearLayout(this@MainActivity).apply {
                orientation = LinearLayout.VERTICAL
                addView(TextView(this@MainActivity).apply {
                    text = title
                    setTextAppearance(android.R.style.TextAppearance_DeviceDefault_Medium)
                })
                addView(TextView(this@MainActivity).apply { text = summary })
            }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            addView(TextView(this@MainActivity).apply {
                text = "›"
                textSize = 24f
                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            })
        }
    }

    /**
     * A card on the home screen, for what Hiroi is used for: its [icon], [title] in large type and
     * [summary], on a tinted background with rounded corners, opening it on a tap.
     */
    private fun homeCard(icon: Int, title: String, summary: String, open: () -> Unit): View {
        val density = resources.displayMetrics.density
        val (tint, ripple) = obtainStyledAttributes(intArrayOf(android.R.attr.textColorPrimary, android.R.attr.colorControlHighlight)).run {
            (getColor(0, Color.GRAY) to getColorStateList(1)).also { recycle() }
        }
        val shape = GradientDrawable().apply {
            cornerRadius = 16 * density
            setColor(tint and 0xFFFFFF or (CARD_ALPHA shl 24))
        }
        return LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            val pad = (16 * density).toInt()
            setPadding(pad, pad, pad, pad)
            background = RippleDrawable(ripple ?: ColorStateList.valueOf(Color.GRAY), shape, shape)
            setOnClickListener { open() }
            addView(ImageView(this@MainActivity).apply {
                setImageResource(icon)
                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            }, LinearLayout.LayoutParams((32 * density).toInt(), (32 * density).toInt()).apply { marginEnd = pad })
            addView(LinearLayout(this@MainActivity).apply {
                orientation = LinearLayout.VERTICAL
                addView(TextView(this@MainActivity).apply {
                    text = title
                    setTextAppearance(android.R.style.TextAppearance_DeviceDefault_Large)
                })
                addView(TextView(this@MainActivity).apply { text = summary })
            }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, WRAP_CONTENT).apply { bottomMargin = (12 * density).toInt() }
        }
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        if (page != null) showPage(back) else @Suppress("DEPRECATION") super.onBackPressed()
    }

    override fun onOptionsItemSelected(item: MenuItem): Boolean {
        if (item.itemId != android.R.id.home) return super.onOptionsItemSelected(item)
        showPage(back)
        return true
    }

    override fun onStop() {
        // Hidden: settings read meanwhile (a search from the launcher) aren't this screen's
        profile.release()
        super.onStop()
    }

    override fun onDestroy() {
        profile.release()
        OfflineExamples.removeListener(showOfflineExamples)
        // A new one may be there already
        if (DictionaryImports.onChange === onImports) {
            DictionaryImports.onChange = null
            DictionaryImports.onProgress = null
        }
        super.onDestroy()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putString(KEY_PAGE, page?.name)
        outState.putString(KEY_BACK, back?.name)
    }

    /**
     * A sentence on a picture, like a photo someone posted with a caption on it: a sunset over
     * mountains and a lake, the text in front with an outline and a shadow. Apps don't expose such
     * text, so it's something to try OCR on. A second sentence in the corner is tiny, like a credit
     * on a photo: too small to read on the whole screen, it's for zooming in and reading an area.
     */
    private fun exampleImage(): Bitmap {
        val density = resources.displayMetrics.density
        val text = getString(R.string.example_image_text)
        val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.WHITE
            textSize = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 24f, resources.displayMetrics)
            typeface = Typeface.DEFAULT_BOLD
            setShadowLayer(4 * density, 0f, 2 * density, 0x99000000.toInt())
        }
        val outline = Paint(fill).apply {
            style = Paint.Style.STROKE
            strokeWidth = 3 * density
            strokeJoin = Paint.Join.ROUND
            color = 0xCC1B1A33.toInt()
        }
        val bounds = Rect().also { fill.getTextBounds(text, 0, text.length, it) }
        val width = bounds.width() + 48 * density
        val height = width * 0.62f
        val bitmap = Bitmap.createBitmap(width.toInt(), height.toInt(), Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        val frame = RectF(0f, 0f, width, height)
        canvas.clipPath(Path().apply { addRoundRect(frame, 12 * density, 12 * density, Path.Direction.CW) })
        // Evening sky, a low sun, two ranges of mountains, a lake reflecting the light
        paint.shader = LinearGradient(0f, 0f, 0f, height * 0.7f, intArrayOf(0xFF27346B.toInt(), 0xFF8B4F8F.toInt(), 0xFFF29E6D.toInt(), 0xFFFFD49A.toInt()), floatArrayOf(0f, 0.35f, 0.75f, 1f), Shader.TileMode.CLAMP)
        canvas.drawRect(frame, paint)
        paint.shader = RadialGradient(width * 0.7f, height * 0.58f, height * 0.35f, intArrayOf(0xFFFFF3C4.toInt(), 0x00FFE29A), null, Shader.TileMode.CLAMP)
        canvas.drawCircle(width * 0.7f, height * 0.58f, height * 0.35f, paint)
        paint.shader = null
        paint.color = 0xFFFFF0B8.toInt()
        canvas.drawCircle(width * 0.7f, height * 0.58f, height * 0.09f, paint)
        fun ridge(color: Int, base: Float, peaks: List<Pair<Float, Float>>) {
            paint.color = color
            canvas.drawPath(Path().apply {
                moveTo(0f, height * base)
                for ((x, y) in peaks) lineTo(width * x, height * y)
                lineTo(width, height * base)
                lineTo(width, height)
                lineTo(0f, height)
                close()
            }, paint)
        }
        ridge(0xFF6A4C7E.toInt(), 0.62f, listOf(0.1f to 0.5f, 0.22f to 0.42f, 0.38f to 0.55f, 0.55f to 0.44f, 0.72f to 0.56f, 0.86f to 0.47f))
        ridge(0xFF3B2F5A.toInt(), 0.7f, listOf(0.08f to 0.62f, 0.2f to 0.66f, 0.33f to 0.56f, 0.48f to 0.68f, 0.64f to 0.6f, 0.8f to 0.69f, 0.93f to 0.62f))
        paint.shader = LinearGradient(0f, height * 0.72f, 0f, height, 0xFF5B5D8F.toInt(), 0xFF2A2B4E.toInt(), Shader.TileMode.CLAMP)
        canvas.drawRect(0f, height * 0.72f, width, height, paint)
        paint.shader = null
        paint.color = 0x66FFE7B0
        for (i in 0 until 6) {
            val y = height * (0.75f + i * 0.04f)
            val half = width * (0.07f - i * 0.008f)
            canvas.drawRect(width * 0.7f - half, y, width * 0.7f + half, y + 1.5f * density, paint)
        }
        // Birds
        paint.color = 0xCC2A2346.toInt()
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = 1.5f * density
        for ((x, y) in listOf(0.2f to 0.2f, 0.26f to 0.16f, 0.31f to 0.23f)) {
            val bx = width * x
            val by = height * y
            canvas.drawPath(Path().apply {
                moveTo(bx - 6 * density, by)
                quadTo(bx - 3 * density, by - 4 * density, bx, by)
                quadTo(bx + 3 * density, by - 4 * density, bx + 6 * density, by)
            }, paint)
        }
        // The caption, in the lower middle as on a posted photo
        val x = (width - bounds.width()) / 2 - bounds.left
        val y = height * 0.86f - bounds.bottom
        canvas.drawText(text, x, y, outline)
        canvas.drawText(text, x, y, fill)
        // The credit, in the bottom right corner
        val tiny = getString(R.string.example_image_tiny_text)
        val small = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = 0xDDFFFFFF.toInt()
            textSize = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 5f, resources.displayMetrics)
            textAlign = Paint.Align.RIGHT
        }
        canvas.drawText(tiny, width - 8 * density, height - 6 * density, small)
        return bitmap
    }

    private fun setUpAnki() {
        findViewById<Button>(R.id.anki_backend).setOnClickListener {
            pickOne(R.string.anki_backend_title, AnkiSettings.BACKENDS, ::backendLabel, anki.backend) {
                anki.backend = it
                showAnkiBackend()
                if (anki.ankiDroid && AnkiDroidApi.installed(this) && !AnkiDroidApi.hasPermission(this)) askAnkiDroidPermission()
            }
        }
        findViewById<Button>(R.id.anki_permission).setOnClickListener { askAnkiDroidPermission() }
        showAnkiBackend()
        findViewById<EditText>(R.id.anki_url).apply {
            setText(anki.url)
            onChange { anki.url = it }
        }
        findViewById<EditText>(R.id.anki_key).apply {
            setText(anki.apiKey)
            onChange { anki.apiKey = it }
        }
        findViewById<Button>(R.id.anki_deck).setOnClickListener {
            askAnki({ it.deckNames() }) { decks ->
                choose(R.string.anki_choose_deck, decks) { deck ->
                    if (deck != anki.deck) anki.field = ""
                    anki.deck = deck
                }
            }
        }
        findViewById<Button>(R.id.anki_field).setOnClickListener {
            val deck = anki.deck
            askAnki({ it.fieldNames(deck) }) { fields ->
                if (fields.isEmpty()) {
                    showAnkiStatus(getString(R.string.anki_no_fields))
                } else {
                    choose(R.string.anki_choose_field, fields) { anki.field = it }
                }
            }
        }
        setUpCards()
        findViewById<Button>(R.id.marks_open).setOnClickListener { startActivity(Intent(this, MarksActivity::class.java)) }
        showAnkiChoices()
    }

    private fun backendLabel(backend: String) =
        getString(if (backend == "ankidroid") R.string.anki_backend_ankidroid else R.string.anki_backend_ankiconnect)

    /** The backend, with AnkiConnect's address and key, or whether Hiroi may use AnkiDroid. */
    private fun showAnkiBackend() {
        val ankiDroid = anki.ankiDroid
        findViewById<Button>(R.id.anki_backend).text = getString(R.string.anki_backend, backendLabel(anki.backend))
        val allowed = AnkiDroidApi.hasPermission(this)
        val installed = AnkiDroidApi.installed(this)
        findViewById<TextView>(R.id.anki_backend_hint).text = if (!ankiDroid) {
            getString(R.string.anki_backend_ankiconnect_hint)
        } else {
            getString(R.string.anki_backend_ankidroid_hint) + "\n" + getString(
                when {
                    !installed -> R.string.ankidroid_missing
                    !allowed -> R.string.ankidroid_permission_missing
                    else -> R.string.ankidroid_ready
                },
            )
        }
        findViewById<Button>(R.id.anki_permission).visibility = if (ankiDroid && installed && !allowed) View.VISIBLE else View.GONE
        for (id in listOf(R.id.anki_url, R.id.anki_key)) findViewById<View>(id).visibility = if (ankiDroid) View.GONE else View.VISIBLE
    }

    private fun askAnkiDroidPermission() = requestPermissions(arrayOf(AnkiDroidApi.PERMISSION), REQUEST_ANKIDROID)

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode != REQUEST_ANKIDROID) return
        showAnkiBackend()
        if (grantResults.firstOrNull() != PackageManager.PERMISSION_GRANTED) showAnkiStatus(getString(R.string.ankidroid_permission_denied))
    }

    private fun setUpCards() {
        findViewById<Button>(R.id.cards_deck).setOnClickListener {
            askAnki({ it.deckNames() }) { decks -> choose(R.string.anki_choose_deck, decks) { deck -> anki.cardFormat = anki.cardFormat.copy(deck = deck) } }
        }
        findViewById<Button>(R.id.cards_model).setOnClickListener {
            askAnki({ it.modelNames() }) { models ->
                choose(R.string.anki_choose_model, models) { model ->
                    if (model.isEmpty()) {
                        anki.cardFormat = anki.cardFormat.copy(model = "", fields = emptyMap())
                        showDuplicateOptions()
                    } else {
                        askAnki({ it.modelFieldNames(model) }) { names ->
                            // Keep templates for fields that stay, guess the rest from their names.
                            val old = anki.cardFormat.fields
                            val guessed = CardFormat.guessTemplates(names)
                            anki.cardFormat = anki.cardFormat.copy(model = model, fields = names.associateWithTo(LinkedHashMap()) { old[it] ?: guessed.getValue(it) })
                            showAnkiChoices()
                            // The context field, if the new note type has it
                            showDuplicateOptions()
                        }
                    }
                }
            }
        }
        findViewById<Button>(R.id.cards_fields).setOnClickListener { editFieldTemplates() }
        findViewById<Button>(R.id.cards_templates).setOnClickListener { startActivity(Intent(this, TemplatesActivity::class.java)) }
        findViewById<EditText>(R.id.cards_tags).apply {
            setText(anki.cardFormat.tags.joinToString(" "))
            onChange { text -> anki.cardFormat = anki.cardFormat.copy(tags = text.split(Regex("\\s+")).filter { it.isNotEmpty() }) }
        }
        findViewById<EditText>(R.id.cards_tag_choices).apply {
            setText(anki.cardFormat.tagChoices.joinToString(" "))
            onChange { text -> anki.cardFormat = anki.cardFormat.copy(tagChoices = text.split(Regex("\\s+")).filter { it.isNotEmpty() }.distinct()) }
        }
        findViewById<Button>(R.id.cards_long_press).setOnClickListener { editLongPressEdits() }
        findViewById<CheckBox>(R.id.cards_check_duplicates).setOnCheckedChangeListener { _, checked ->
            anki.cardFormat = anki.cardFormat.copy(checkForDuplicates = checked)
            showDuplicateOptions()
        }
        findViewById<CheckBox>(R.id.cards_check_all_models).setOnCheckedChangeListener { _, checked ->
            anki.cardFormat = anki.cardFormat.copy(checkAllModels = checked)
        }
        findViewById<CheckBox>(R.id.cards_replace_new).setOnCheckedChangeListener { _, checked ->
            anki.cardFormat = anki.cardFormat.copy(replaceNew = checked)
        }
        findViewById<Button>(R.id.cards_context_field).setOnClickListener {
            val format = anki.cardFormat
            // Any field but the first, which the context sets apart
            pickOne(R.string.cards_context_field_title, listOf("") + format.fields.keys.drop(1), ::contextFieldLabel, format.context.orEmpty()) {
                anki.cardFormat = anki.cardFormat.copy(contextField = it)
                showDuplicateOptions()
            }
        }
        findViewById<Button>(R.id.cards_duplicate_behavior).setOnClickListener {
            pickOne(R.string.cards_check_duplicates, CardFormat.DUPLICATE_BEHAVIORS, ::behaviorLabel, anki.cardFormat.duplicateBehavior) {
                anki.cardFormat = anki.cardFormat.copy(duplicateBehavior = it)
                showDuplicateOptions()
            }
        }
        findViewById<Button>(R.id.cards_duplicate_scope).setOnClickListener {
            pickOne(R.string.cards_check_duplicates, CardFormat.DUPLICATE_SCOPES, ::scopeLabel, anki.cardFormat.duplicateScope) {
                anki.cardFormat = anki.cardFormat.copy(duplicateScope = it)
                showDuplicateOptions()
            }
        }
        showDuplicateOptions()
        findViewById<CheckBox>(R.id.cards_dedup_styles).apply {
            isChecked = anki.dedupStyles
            setOnCheckedChangeListener { _, checked ->
                anki.dedupStyles = checked
                showNoteTypeStyles()
            }
        }
        findViewById<CheckBox>(R.id.cards_update_note_type).apply {
            isChecked = anki.updateNoteTypeCss
            setOnCheckedChangeListener { _, checked ->
                anki.updateNoteTypeCss = checked
                showNoteTypeStyles()
            }
        }
        findViewById<Button>(R.id.cards_note_type_css).setOnClickListener { exportNoteTypeStyles() }
        findViewById<Button>(R.id.cards_update_note_type_now).setOnClickListener { updateNoteTypeStyles() }
        showNoteTypeStyles()
        findViewById<Button>(R.id.cards_screenshot_format).setOnClickListener {
            val formats = AnkiSettings.SCREENSHOT_FORMATS
            AlertDialog.Builder(this)
                .setSingleChoiceItems(formats.map { getString(screenshotFormatLabel(it)) }.toTypedArray(), formats.indexOf(anki.screenshotFormat)) { dialog, which ->
                    anki.screenshotFormat = formats[which]
                    showScreenshotOptions()
                    dialog.dismiss()
                }
                .show()
        }
        findViewById<SeekBar>(R.id.cards_screenshot_quality).setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            override fun onProgressChanged(bar: SeekBar, value: Int, fromUser: Boolean) {
                if (!fromUser) return
                anki.screenshotQuality = value
                showScreenshotOptions()
            }
            override fun onStartTrackingTouch(bar: SeekBar) {}
            override fun onStopTrackingTouch(bar: SeekBar) {}
        })
        showScreenshotOptions()
        findViewById<CheckBox>(R.id.cards_word_audio).apply {
            isChecked = anki.wordAudio
            setOnCheckedChangeListener { _, checked -> anki.wordAudio = checked }
        }
        findViewById<Button>(R.id.cards_example_sources).setOnClickListener { editExampleSources() }
        showExampleSources()
        findViewById<CheckBox>(R.id.cards_examples_offline).apply {
            isChecked = OfflineExamples.enabled(this@MainActivity)
            setOnCheckedChangeListener { _, checked -> OfflineExamples.setEnabled(this@MainActivity, checked) }
        }
        findViewById<Button>(R.id.cards_examples_offline_download).setOnClickListener { OfflineExamples.download(this) }
        OfflineExamples.addListener(showOfflineExamples)
        showOfflineExamples(OfflineExamples.status(this))
        findViewById<Button>(R.id.cards_conjugation_rows).apply {
            text = getString(R.string.cards_conjugation_rows, anki.conjugationCardRows.count { key -> RustSetup.conjugationRows().first.any { it.first == key } })
            setOnClickListener { editConjugationRows(this) }
        }
        findViewById<Button>(R.id.cards_examples_per_source).apply {
            fun show() { text = getString(R.string.cards_examples_per_source, anki.examplesPerSource) }
            show()
            setOnClickListener {
                val counts = AnkiSettings.EXAMPLES_PER_SOURCES.toList()
                AlertDialog.Builder(this@MainActivity)
                    .setTitle(R.string.cards_examples_per_source_title)
                    .setSingleChoiceItems(counts.map { it.toString() }.toTypedArray(), counts.indexOf(anki.examplesPerSource)) { dialog, which ->
                        anki.examplesPerSource = counts[which]
                        show()
                        dialog.dismiss()
                    }
                    .show()
            }
        }
    }

    /**
     * What a long-pressed ＋ Anki's dialog offers under More: the translation, a hint, the picture,
     * tags, the deck and each field, as checkboxes in that order (those checked first, in their
     * order); Default goes back to what the format suggests ([CardFormat.defaultEdits]).
     */
    private fun editLongPressEdits() {
        val format = anki.cardFormat
        val chosen = format.edits()
        val all = chosen + (CardFormat.EDITS + format.fields.keys.map { CardFormat.FIELD_EDIT + it }).filter { it !in chosen }
        val checked = BooleanArray(all.size) { all[it] in chosen }
        AlertDialog.Builder(this)
            .setTitle(R.string.cards_long_press_title)
            .setMultiChoiceItems(all.map(::longPressEditLabel).toTypedArray(), checked) { _, which, on -> checked[which] = on }
            .setPositiveButton(android.R.string.ok) { _, _ ->
                anki.cardFormat = anki.cardFormat.copy(longPressEdits = all.filterIndexed { i, _ -> checked[i] })
                showAnkiChoices()
            }
            .setNeutralButton(R.string.cards_long_press_default) { _, _ ->
                anki.cardFormat = anki.cardFormat.copy(longPressEdits = null)
                showAnkiChoices()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /** What [edit] is called in [editLongPressEdits], saying so where no field has its marker */
    private fun longPressEditLabel(edit: String): String {
        val format = anki.cardFormat
        fun needs(label: Int, marker: String) = getString(label).let { if (format.uses(marker)) it else getString(R.string.cards_edit_unused, it, marker) }
        return when (edit) {
            CardFormat.EDIT_TRANSLATION -> needs(R.string.cards_edit_translation, AnkiMarkers.SENTENCE_TRANSLATION)
            CardFormat.EDIT_HINT -> needs(R.string.cards_edit_hint, CardFormat.HINT)
            CardFormat.EDIT_PICTURE -> getString(R.string.cards_edit_picture)
            CardFormat.EDIT_TAGS -> getString(R.string.cards_edit_tags)
            CardFormat.EDIT_DECK -> getString(R.string.cards_edit_deck)
            else -> getString(R.string.cards_edit_field, edit.removePrefix(CardFormat.FIELD_EDIT))
        }
    }

    /** The rows {conjugations} puts on cards: every row the results' tables have, as checkboxes; Default puts back the default ones */
    private fun editConjugationRows(button: Button) {
        val (rows, default) = RustSetup.conjugationRows()
        val checked = BooleanArray(rows.size) { rows[it].first in anki.conjugationCardRows }
        fun show() { button.text = getString(R.string.cards_conjugation_rows, anki.conjugationCardRows.count { key -> rows.any { it.first == key } }) }
        AlertDialog.Builder(this)
            .setTitle(R.string.cards_conjugation_rows_title)
            .setMultiChoiceItems(rows.map { it.second }.toTypedArray(), checked) { _, which, on -> checked[which] = on }
            .setPositiveButton(android.R.string.ok) { _, _ ->
                anki.conjugationCardRows = rows.filterIndexed { i, _ -> checked[i] }.map { it.first }.toSet()
                show()
            }
            .setNeutralButton(R.string.cards_conjugation_rows_default) { _, _ ->
                anki.conjugationCardRows = default
                show()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /** What the phone has of Tatoeba's sentences, or how far their download is, and the button to download them now */
    private val showOfflineExamples: (OfflineExamples.Status) -> Unit = { status ->
        val on = OfflineExamples.enabled(this)
        findViewById<TextView>(R.id.cards_examples_offline_status).apply {
            visibility = if (on) View.VISIBLE else View.GONE
            text = when {
                status.working -> getString(R.string.cards_examples_offline_working, (status.progress * 100).toInt())
                status.error != null -> getString(R.string.cards_examples_offline_failed, status.error)
                status.sentences > 0 -> getString(
                    R.string.cards_examples_offline_has,
                    java.text.NumberFormat.getIntegerInstance().format(status.sentences),
                    java.text.DateFormat.getDateInstance(java.text.DateFormat.MEDIUM).format(java.util.Date(status.updated)),
                    fileSize(status.size),
                )
                else -> getString(R.string.cards_examples_offline_none)
            }
        }
        findViewById<Button>(R.id.cards_examples_offline_download).apply {
            visibility = if (on && !status.working) View.VISIBLE else View.GONE
            setText(if (status.sentences > 0) R.string.cards_examples_offline_update else R.string.cards_examples_offline_download)
        }
    }

    private fun showExampleSources() {
        val labels = RustSetup.exampleSources().second
        val sources = anki.exampleSources.joinToString(", ") { labels[it] ?: it }.ifEmpty { getString(R.string.cards_example_sources_none) }
        findViewById<Button>(R.id.cards_example_sources).text = getString(R.string.cards_example_sources, sources)
    }

    /** The order {example-sentence} tries the sources in: move them, remove one, add it back. */
    private fun editExampleSources() {
        val (all, labels) = RustSetup.exampleSources()
        val dp = resources.displayMetrics.density
        val list = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            val pad = (20 * dp).toInt()
            setPadding(pad, (8 * dp).toInt(), pad, 0)
        }
        fun small(text: String, enabled: Boolean = true, onClick: () -> Unit) = Button(this, null, android.R.attr.borderlessButtonStyle).apply {
            this.text = text
            minWidth = 0
            minimumWidth = 0
            isEnabled = enabled
            setOnClickListener { onClick() }
        }
        lateinit var render: () -> Unit
        fun change(sources: List<String>) {
            anki.exampleSources = sources
            showExampleSources()
            render()
        }
        render = {
            list.removeAllViews()
            val sources = anki.exampleSources
            sources.forEachIndexed { i, source ->
                val row = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL }
                row.addView(TextView(this).apply { text = "${i + 1}. ${labels[source] ?: source}" }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
                row.addView(small("▲", i > 0) { change(sources.toMutableList().apply { add(i - 1, removeAt(i)) }) })
                row.addView(small("▼", i < sources.lastIndex) { change(sources.toMutableList().apply { add(i + 1, removeAt(i)) }) })
                row.addView(small("✕") { change(sources - source) })
                list.addView(row)
            }
            for (source in all - sources.toSet()) {
                list.addView(small(getString(R.string.example_sources_add, labels[source] ?: source)) { change(anki.exampleSources + source) })
            }
        }
        render()
        AlertDialog.Builder(this)
            .setTitle(R.string.example_sources_title)
            .setView(list)
            .setPositiveButton(R.string.done, null)
            .show()
    }

    /** Yomitan's duplicate options for cards: whether to check, what to do, where to look, which note types; replacing notes not studied yet, and the context field. */
    private fun showDuplicateOptions() {
        val format = anki.cardFormat
        findViewById<CheckBox>(R.id.cards_check_duplicates).isChecked = format.checkForDuplicates
        findViewById<CheckBox>(R.id.cards_check_all_models).apply {
            isChecked = format.checkAllModels
            isEnabled = format.checkForDuplicates
        }
        findViewById<Button>(R.id.cards_duplicate_behavior).apply {
            text = getString(R.string.cards_duplicate_behavior, behaviorLabel(format.duplicateBehavior))
            isEnabled = format.checkForDuplicates
        }
        findViewById<Button>(R.id.cards_duplicate_scope).apply {
            text = getString(R.string.cards_duplicate_scope, scopeLabel(format.duplicateScope))
            isEnabled = format.checkForDuplicates
        }
        // Overwriting duplicates, it's overwritten anyway
        findViewById<CheckBox>(R.id.cards_replace_new).apply {
            isChecked = format.replaceNew
            isEnabled = format.checkForDuplicates && format.duplicateBehavior != "overwrite"
        }
        findViewById<Button>(R.id.cards_context_field).apply {
            text = getString(R.string.cards_context_field, contextFieldLabel(format.context.orEmpty()))
            isEnabled = format.fields.size > 1
        }
    }

    private fun contextFieldLabel(field: String) = field.ifEmpty { getString(R.string.cards_context_field_none) }

    private fun behaviorLabel(behavior: String) = getString(
        when (behavior) {
            "prevent" -> R.string.cards_duplicate_prevent
            "overwrite" -> R.string.cards_duplicate_overwrite
            else -> R.string.cards_duplicate_new
        },
    )

    private fun scopeLabel(scope: String) = getString(
        when (scope) {
            "deck" -> R.string.cards_scope_deck
            "deck-root" -> R.string.cards_scope_deck_root
            else -> R.string.cards_scope_collection
        },
    )

    private fun boxStyleLabel(style: OverlayView.BoxStyle) = getString(
        when (style) {
            OverlayView.BoxStyle.FILLED -> R.string.box_style_filled
            OverlayView.BoxStyle.OUTLINE -> R.string.box_style_outline
            OverlayView.BoxStyle.HIDDEN -> R.string.box_style_hidden
        },
    )

    private fun pickOne(title: Int, values: List<String>, label: (String) -> String, current: String, onPicked: (String) -> Unit) {
        AlertDialog.Builder(this)
            .setTitle(title)
            .setSingleChoiceItems(values.map(label).toTypedArray(), values.indexOf(current)) { dialog, which ->
                dialog.dismiss()
                onPicked(values[which])
            }
            .show()
    }

    /**
     * The markers a field can use, in the order of Yomitan's field menu: its standard ones (and
     * Hiroi's {sentence-translation}), one per dictionary, then the user's own (inline templates
     * their templates add).
     */
    private fun markerChoices(): List<String> {
        val default = AnkiTemplates.defaultTemplates(this)
        return RustSetup.markers(this, AnkiTemplates.standardMarkers(this), anki.fieldTemplates, default)
    }

    /**
     * A form with a template per field of the note type, like Yomitan's card format editor. Under
     * each field are the markers its name suggests, to put in with a tap; {…} has all of them,
     * and the field's filled value for a test word can be shown under it.
     */
    private fun editFieldTemplates() {
        val format = anki.cardFormat
        if (format.fields.isEmpty()) {
            showCardStatus(getString(R.string.cards_incomplete))
            return
        }
        val pad = (16 * resources.displayMetrics.density).toInt()
        val form = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, pad / 2, pad, 0)
        }
        // With "overwrite the existing note", each field also says how (Yomitan's overwrite mode).
        val overwriting = format.checkForDuplicates && format.duplicateBehavior == "overwrite"
        val modeLabels = resources.getStringArray(R.array.cards_overwrite_modes)
        val modes = HashMap<String, Spinner>()
        val markers = markerChoices()
        // What each field's name suggests (the Rust core's marker catalog)
        val catalog = RustSetup.catalog(markers, format.fields.keys.toList())
        val samples = MarkerSamples(this, anki, markers)
        val previews = HashMap<String, TextView>()
        val tryButton = Button(this).apply { setText(R.string.cards_fields_try) }
        val tryStatus = TextView(this).apply {
            textSize = 12f
            visibility = View.GONE
        }
        form.addView(tryButton, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
        form.addView(tryStatus)
        // Once filled in, the previews follow the fields as they're changed
        var filling = false
        lateinit var fillIn: () -> Unit
        val refill = Runnable { fillIn() }
        val chipOutline = obtainStyledAttributes(intArrayOf(android.R.attr.colorAccent)).run { getColor(0, 0).also { recycle() } }
        // Listed A to Z to find them in a long note type; saved in the note type's order
        val inputs = format.fields.entries.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.key }).associate { (name, template) ->
            form.addView(TextView(this).apply {
                text = name
                setTypeface(typeface, Typeface.BOLD)
                setPadding(0, pad, 0, 0)
            })
            val input = EditText(this).apply {
                setText(template)
                textSize = 14f
            }
            /** Puts [marker] in at the cursor, in place of what's selected */
            fun insert(marker: String) {
                val start = maxOf(input.selectionStart, 0)
                val end = maxOf(input.selectionEnd, 0)
                input.text.replace(minOf(start, end), maxOf(start, end), "{$marker}")
            }
            /** Puts [marker] in for a suggestion: in place of the field's value if that's empty or one marker, else at the cursor */
            fun put(marker: String) {
                val value = input.text.toString().trim()
                if (value.isNotEmpty() && !RustSetup.isMarker(value)) return insert(marker)
                input.setText("{$marker}")
                input.setSelection(input.text.length)
            }
            val row = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL }
            row.addView(input, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            fun small(label: String, description: Int, onClick: () -> Unit) = Button(this, null, android.R.attr.borderlessButtonStyle).apply {
                text = label
                minWidth = 0
                minimumWidth = 0
                contentDescription = getString(description)
                setOnClickListener { onClick() }
                row.addView(this)
            }
            // Like Yomitan's field menu, with the markers grouped and searchable
            small("{…}", R.string.cards_marker_menu) {
                MarkerPicker.show(this, name, markers, samples) { insert(it) }
            }
            small("✕", R.string.cards_field_clear) { input.setText("") }
            input.onChange {
                if (!filling) return@onChange
                form.removeCallbacks(refill)
                form.postDelayed(refill, PREVIEW_DELAY_MS)
            }
            form.addView(row)
            // The markers the field's name suggests, the one it has in bold
            val suggestions = catalog.suggestions[name].orEmpty().take(MAX_SUGGESTED_MARKERS)
            if (suggestions.isNotEmpty()) {
                val chips = LinearLayout(this).apply { setPadding(0, pad / 4, 0, pad / 4) }
                val chipButtons = suggestions.map { marker ->
                    Button(this, null, android.R.attr.borderlessButtonStyle).apply {
                        text = "{$marker}"
                        isAllCaps = false
                        textSize = 12f
                        minWidth = 0
                        minimumWidth = 0
                        minHeight = 0
                        minimumHeight = 0
                        setPadding(pad * 3 / 4, pad / 4, pad * 3 / 4, pad / 4)
                        background = GradientDrawable().apply {
                            cornerRadius = pad.toFloat()
                            setStroke((resources.displayMetrics.density).toInt().coerceAtLeast(1), chipOutline)
                        }
                        setOnClickListener { put(marker) }
                        chips.addView(this, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { marginEnd = pad / 2 })
                    }
                }
                fun markChosen() = chipButtons.zip(suggestions).forEach { (button, marker) ->
                    button.setTypeface(null, if (input.text.toString().trim() == "{$marker}") Typeface.BOLD else Typeface.NORMAL)
                }
                markChosen()
                input.onChange { markChosen() }
                form.addView(HorizontalScrollView(this).apply {
                    isHorizontalScrollBarEnabled = false
                    addView(chips)
                })
            }
            previews[name] = TextView(this).apply {
                textSize = 12f
                setTypeface(typeface, Typeface.ITALIC)
                visibility = View.GONE
                form.addView(this)
            }
            if (overwriting) {
                val row = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL }
                row.addView(TextView(this).apply { setText(R.string.cards_overwrite_mode); textSize = 12f })
                modes[name] = Spinner(this).apply {
                    adapter = ArrayAdapter(this@MainActivity, android.R.layout.simple_spinner_dropdown_item, modeLabels)
                    setSelection(CardFormat.OVERWRITE_MODES.indexOf(format.overwriteMode(name)))
                    row.addView(this)
                }
                form.addView(row)
            }
            name to input
        }
        fillIn = {
            filling = true
            val fields = format.fields.keys.associateWithTo(LinkedHashMap()) { inputs.getValue(it).text.toString() }
            val text = getString(R.string.templates_test_word_default)
            tryStatus.visibility = View.VISIBLE
            tryStatus.setText(R.string.looking_up)
            background.execute {
                val result = runCatching { FieldPreview.fill(this, text, fields, anki.fieldTemplates) }
                runOnUiThread {
                    if (isDestroyed) return@runOnUiThread
                    val note = result.getOrNull()
                    tryStatus.text = when {
                        result.isFailure -> getString(R.string.templates_test_failed, result.exceptionOrNull()?.message ?: "")
                        note == null -> getString(R.string.templates_test_no_word)
                        else -> listOfNotNull(
                            getString(R.string.cards_fields_tried, note.word, text),
                            note.errors.takeIf { it.isNotEmpty() }?.let { getString(R.string.templates_test_errors, it.joinToString("\n")) },
                            note.media.takeIf { it.isNotEmpty() }?.let { getString(R.string.templates_test_media, it.joinToString(", ")) },
                        ).joinToString("\n")
                    }
                    for ((name, view) in previews) {
                        view.visibility = if (note == null) View.GONE else View.VISIBLE
                        view.text = note?.fields?.get(name)?.let { MarkerSamples.plain(it, 300) }?.takeIf { it.isNotEmpty() }?.let { "→ $it" }
                            ?: getString(R.string.cards_field_empty)
                    }
                }
            }
        }
        tryButton.setOnClickListener { fillIn() }
        form.addView(TextView(this).apply {
            setText(R.string.cards_fields_help)
            textSize = 12f
            setPadding(0, pad, 0, pad)
        })
        AlertDialog.Builder(this)
            .setTitle(format.model)
            .setView(ScrollView(this).apply { addView(form) })
            .setPositiveButton(R.string.save) { _, _ ->
                anki.cardFormat = anki.cardFormat.copy(
                    fields = format.fields.keys.associateWithTo(LinkedHashMap()) { inputs.getValue(it).text.toString() },
                    overwriteModes = if (!overwriting) anki.cardFormat.overwriteModes else
                        modes.mapValues { (_, spinner) -> CardFormat.OVERWRITE_MODES[spinner.selectedItemPosition] },
                )
                showAnkiChoices()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .setOnDismissListener { form.removeCallbacks(refill) }
            .show()
    }

    /** Takes a card format from a Yomitan settings export; with several profiles, the user picks one. */
    private fun importYomitanSettings(uri: Uri) {
        val formats = try {
            RustSetup.yomitanFormats(contentResolver.openInputStream(uri)!!.bufferedReader().use { it.readText() })
        } catch (e: Exception) {
            showCardStatus(getString(R.string.cards_import_failed, e.message ?: e.javaClass.simpleName))
            return
        }
        when (formats.size) {
            0 -> showCardStatus(getString(R.string.cards_import_none))
            1 -> useCardFormat(formats.single())
            else -> AlertDialog.Builder(this)
                .setTitle(R.string.cards_import_choose)
                .setItems(formats.map { f -> CardFormat.fromJson(f.formatJson).let { "${f.name} (${it.model} → ${it.deck})" } }.toTypedArray()) { _, which ->
                    useCardFormat(formats[which])
                }
                .show()
        }
    }

    /** A card format from Yomitan, with its profile's templates and glossary and tag layout. */
    private fun useCardFormat(imported: RustSetup.YomitanFormat) {
        // Yomitan has no context field: the one chosen stays, if the note type has it
        val format = CardFormat.fromJson(imported.formatJson).copy(contextField = anki.cardFormat.contextField)
        anki.cardFormat = format
        anki.fieldTemplates = imported.templates
        anki.compactGlossaries = imported.compactGlossaries
        anki.compactTags = imported.compactTags
        anki.screenshotFormat = imported.screenshotFormat
        anki.screenshotQuality = imported.screenshotQuality
        showScreenshotOptions()
        findViewById<EditText>(R.id.cards_tags).setText(format.tags.joinToString(" "))
        showDuplicateOptions()
        showAnkiChoices()
    }

    /**
     * Whether the stylesheets kept for the note type changed since they were copied, or, with
     * Hiroi updating it, since Hiroi last put them there.
     */
    private fun showNoteTypeStyles() {
        val model = anki.cardFormat.model
        val styles = RustSetup.styles(this, model)
        val updating = anki.dedupStyles && anki.updateNoteTypeCss
        findViewById<CheckBox>(R.id.cards_update_note_type).isEnabled = anki.dedupStyles
        findViewById<Button>(R.id.cards_update_note_type_now).isEnabled = styles.sheets > 0 && model.isNotEmpty()
        findViewById<TextView>(R.id.cards_note_type_css_status).text = when {
            styles.sheets == 0 -> getString(R.string.dedup_status_empty)
            updating && model.isNotEmpty() ->
                getString(if (styles.needsApplying) R.string.dedup_status_pending else R.string.dedup_status_applied, model)
            styles.changedSinceCopied -> getString(R.string.dedup_status_changed)
            else -> getString(R.string.dedup_status_ok)
        }
    }

    /** Puts the stylesheets into the card format's note type now; how it went shows below the button. */
    private fun updateNoteTypeStyles() {
        val status = findViewById<TextView>(R.id.cards_note_type_css_status)
        val model = anki.cardFormat.model
        if (model.isEmpty()) {
            status.setText(R.string.dedup_update_no_model)
            return
        }
        val client = anki.client()
        status.setText(R.string.anki_asking)
        background.execute {
            val result = runCatching { RustSetup.applyStyles(this, client, model) }
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                showNoteTypeStyles()
                result.fold(
                    { changed -> if (changed != null) status.text = getString(if (changed) R.string.dedup_update_done else R.string.dedup_update_unchanged, model) },
                    { status.text = getString(R.string.anki_unreachable, it.message ?: it.javaClass.simpleName) },
                )
            }
        }
    }

    /** Shows the note type's section, to copy or share it. */
    private fun exportNoteTypeStyles() {
        val styles = RustSetup.styles(this, anki.cardFormat.model)
        val section = styles.section
        if (section == null) {
            AlertDialog.Builder(this).setTitle(R.string.dedup_export_title).setMessage(R.string.dedup_export_empty).setPositiveButton(R.string.done, null).show()
            return
        }
        val pad = (20 * resources.displayMetrics.density).toInt()
        val text = TextView(this).apply {
            this.text = section
            setTextIsSelectable(true)
            typeface = android.graphics.Typeface.MONOSPACE
            textSize = 11f
            setPadding(pad, 0, pad, 0)
        }
        val size = android.text.format.Formatter.formatShortFileSize(this, section.toByteArray().size.toLong())
        AlertDialog.Builder(this)
            .setTitle(R.string.dedup_export_title)
            .setMessage(getString(R.string.dedup_export_message, styles.sheets, size))
            .setView(object : ScrollView(this) {
                // At most part of the screen, so the buttons stay on it
                override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) = super.onMeasure(
                    widthMeasureSpec,
                    MeasureSpec.makeMeasureSpec((resources.displayMetrics.heightPixels * 0.45f).toInt(), MeasureSpec.AT_MOST),
                )
            }.apply { addView(text) })
            .setPositiveButton(R.string.dedup_copy) { _, _ ->
                getSystemService(android.content.ClipboardManager::class.java)
                    .setPrimaryClip(android.content.ClipData.newPlainText(getString(R.string.dedup_export_title), section))
                RustSetup.stylesCopied(this)
                showNoteTypeStyles()
            }
            .setNeutralButton(R.string.dedup_share) { _, _ ->
                startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, section), null))
                RustSetup.stylesCopied(this)
                showNoteTypeStyles()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    private fun screenshotFormatLabel(format: String) = when (format) {
        "webp" -> R.string.cards_screenshot_webp
        "webp-lossless" -> R.string.cards_screenshot_webp_lossless
        "jpeg" -> R.string.cards_screenshot_jpeg
        else -> R.string.cards_screenshot_png
    }

    /** {screenshot}'s format, and its quality (only for the lossy ones). */
    private fun showScreenshotOptions() {
        val lossy = anki.screenshotFormat in AnkiSettings.LOSSY_SCREENSHOT_FORMATS
        findViewById<Button>(R.id.cards_screenshot_format).text = getString(R.string.cards_screenshot_format, getString(screenshotFormatLabel(anki.screenshotFormat)))
        val label = findViewById<TextView>(R.id.cards_screenshot_quality_label)
        val quality = findViewById<SeekBar>(R.id.cards_screenshot_quality)
        label.text = getString(R.string.cards_screenshot_quality, anki.screenshotQuality)
        quality.progress = anki.screenshotQuality
        label.visibility = if (lossy) View.VISIBLE else View.GONE
        quality.visibility = if (lossy) View.VISIBLE else View.GONE
    }

    private fun showCardStatus(text: String) {
        findViewById<TextView>(R.id.cards_status).text = text
    }

    /** A list to pick from, with "none" first to switch the Anki check off. */
    private fun choose(title: Int, items: List<String>, onChosen: (String) -> Unit) {
        val choices = listOf(getString(R.string.anki_none)) + items
        AlertDialog.Builder(this)
            .setTitle(title)
            .setItems(choices.toTypedArray()) { _, which ->
                onChosen(if (which == 0) "" else items[which - 1])
                showAnkiChoices()
            }
            .show()
    }

    private fun <T> askAnki(call: (AnkiBackend) -> T, onResult: (T) -> Unit) {
        showAnkiStatus(getString(R.string.anki_asking))
        val client = anki.client()
        background.execute {
            val result = runCatching { call(client) }
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                result.fold(
                    { showAnkiChoices(); onResult(it) },
                    { showAnkiStatus(getString(R.string.anki_unreachable, it.message ?: it.javaClass.simpleName)) },
                )
            }
        }
    }

    private fun showAnkiChoices() {
        val none = getString(R.string.anki_none)
        findViewById<Button>(R.id.anki_deck).text = getString(R.string.anki_deck, anki.deck.ifEmpty { none })
        findViewById<Button>(R.id.anki_field).apply {
            text = getString(R.string.anki_field, anki.field.ifEmpty { none })
            isEnabled = anki.deck.isNotEmpty()
        }
        showAnkiStatus(if (anki.enabled) getString(R.string.anki_ready, anki.deck, anki.field) else "")

        val format = anki.cardFormat
        findViewById<Button>(R.id.cards_deck).text = getString(R.string.cards_deck, format.deck.ifEmpty { none })
        findViewById<Button>(R.id.cards_model).text = getString(R.string.cards_model, format.model.ifEmpty { none })
        findViewById<Button>(R.id.cards_fields).isEnabled = format.fields.isNotEmpty()
        findViewById<Button>(R.id.cards_long_press).apply {
            text = getString(R.string.cards_long_press, format.edits().size)
            isEnabled = format.fields.isNotEmpty()
        }
        showCardStatus(
            if (!format.complete) {
                getString(R.string.cards_incomplete)
            } else {
                val ready = getString(R.string.cards_ready, format.model, format.deck, format.fields.values.count { it.isNotBlank() })
                val templates = anki.fieldTemplates
                val unknown = RustSetup.unknownMarkers(this, format.toJson(), templates ?: AnkiTemplates.defaultTemplates(this))
                val lines = listOfNotNull(
                    ready,
                    getString(if (templates == null) R.string.cards_templates_default else R.string.cards_templates_custom, AnkiTemplates.version(this)),
                    unknown.takeIf { it.isNotEmpty() }?.let { getString(R.string.cards_unsupported, it.joinToString(" ") { m -> "{$m}" }) },
                )
                lines.joinToString("\n")
            },
        )
    }

    private fun showAnkiStatus(text: String) {
        findViewById<TextView>(R.id.anki_status).apply {
            this.text = text
            visibility = if (text.isEmpty()) View.GONE else View.VISIBLE
        }
    }

    private fun EditText.onChange(save: (String) -> Unit) = addTextChangedListener(object : TextWatcher {
        override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
        override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
        override fun afterTextChanged(s: Editable?) = save(s.toString())
    })

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        // For the part of Help it asks for
        setIntent(intent)
        pageFrom(intent)?.let(::showPage)
        importFrom(intent)
    }

    /** "Open with" / "Share" a dictionary zip, or several, e.g. right after downloading it in a browser, or a settings export. */
    private fun importFrom(intent: Intent) {
        val uri = when (intent.action) {
            Intent.ACTION_VIEW -> intent.data
            Intent.ACTION_SEND -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
            } else {
                @Suppress("DEPRECATION")
                intent.getParcelableExtra(Intent.EXTRA_STREAM)
            }
            Intent.ACTION_SEND_MULTIPLE -> {
                val uris = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
                }
                val dictionaries = uris.orEmpty().filter { it.scheme == ContentResolver.SCHEME_CONTENT }
                if (dictionaries.isNotEmpty()) {
                    showPage(Page.DICTIONARIES)
                    importDictionaries(dictionaries)
                }
                return
            }
            else -> null
        } ?: return
        // file:// URIs only in debug builds, where scripts/emulator.sh imports through the app's own cache.
        val debuggable = (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
        if (uri.scheme == ContentResolver.SCHEME_CONTENT || (uri.scheme == ContentResolver.SCHEME_FILE && debuggable)) {
            // A JSON file is a Yomitan settings export (scripts/emulator.sh yomitan); anything else a
            // dictionary, or a collection of them.
            if (intent.type != "application/json" && !uri.path.orEmpty().endsWith(".json")) {
                val settings = runCatching { contentResolver.openInputStream(uri)!!.buffered().use(SettingsArchive::isSettings) }.getOrDefault(false)
                if (settings) {
                    showPage(Page.BACKUP)
                    importSettings(uri)
                } else {
                    showPage(Page.DICTIONARIES)
                    importDictionaries(listOf(uri))
                }
            } else {
                showPage(Page.ANKI)
                importYomitanSettings(uri)
            }
        }
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
        val uri = data?.data
        if (requestCode == REQUEST_IMPORT && resultCode == RESULT_OK && data != null) {
            // Several come as clip data
            val clip = data.clipData
            importDictionaries(if (clip != null) List(clip.itemCount) { clip.getItemAt(it).uri } else listOfNotNull(uri))
        }
        if (requestCode == REQUEST_YOMITAN_SETTINGS && resultCode == RESULT_OK && uri != null) importYomitanSettings(uri)
        if (requestCode == REQUEST_EXPORT_COLLECTION && resultCode == RESULT_OK && uri != null) exportCollection({ contentResolver.openOutputStream(uri, "wt")!! })
        if (requestCode == REQUEST_IMPORT_COLLECTION && resultCode == RESULT_OK && uri != null) importCollection(uri)
        if (requestCode == REQUEST_IMPORT_SETTINGS && resultCode == RESULT_OK && uri != null) importSettings(uri)
        if (requestCode == REQUEST_LOCAL_AUDIO && resultCode == RESULT_OK && uri != null) importLocalAudio(uri)
    }

    /**
     * Shows the settings anew, on [page] (the home screen if null): every section reads them
     * again. Not recreate(): it restores the old switches and sliders, whose listeners would save
     * them over the new ones.
     */
    private fun restart(page: Page?) {
        finish()
        startActivity(Intent(this, MainActivity::class.java).putExtra(EXTRA_PAGE, page?.name))
        @Suppress("DEPRECATION")
        overridePendingTransition(0, 0)
    }

    /**
     * The Profiles page, as Yomitan's: each profile with what it's used for (by default, for some
     * apps) and whether the settings pages show it; a tap opens its menu.
     */
    private fun showProfiles() {
        val profiles = Profiles(this)
        val list = findViewById<LinearLayout>(R.id.profile_list)
        list.removeAllViews()
        val all = profiles.list()
        for (p in all) {
            val lines = listOfNotNull(
                getString(R.string.profile_is_default).takeIf { p.id == profiles.default },
                p.apps.takeIf { it.isNotEmpty() }?.let { apps -> getString(R.string.profile_apps, apps.map(::appName).sorted().joinToString(", ")) },
                getString(R.string.profile_is_edited).takeIf { p.id == profile.profile },
            )
            val row = pageRow(p.name, lines.joinToString("\n").ifEmpty { getString(R.string.profile_unused) }) {}
            row.setOnClickListener { showProfileMenu(row, p, all.size) }
            list.addView(row)
        }
    }

    /** What app [packageName] is called; its package name if it isn't installed */
    private fun appName(packageName: String): String =
        runCatching { packageManager.getApplicationLabel(packageManager.getApplicationInfo(packageName, 0)).toString() }.getOrDefault(packageName)

    private fun showProfileMenu(anchor: View, p: Profile, count: Int) {
        val profiles = Profiles(this)
        PopupMenu(this, anchor).apply {
            if (p.id != profile.profile) menu.add(0, 1, 0, R.string.profile_menu_edit)
            if (p.id != profiles.default) menu.add(0, 2, 1, R.string.profile_menu_default)
            menu.add(0, 3, 2, R.string.profile_menu_apps)
            menu.add(0, 4, 3, R.string.profile_menu_rename)
            menu.add(0, 5, 4, R.string.profile_menu_copy)
            menu.add(0, 6, 5, R.string.profile_menu_delete).isEnabled = count > 1
            setOnMenuItemClickListener { item ->
                when (item.itemId) {
                    1 -> {
                        profiles.edited = p.id
                        restart(Page.PROFILES)
                    }
                    2 -> {
                        profiles.default = p.id
                        showProfiles()
                    }
                    3 -> askProfileApps(p)
                    4 -> askProfileName(R.string.profile_menu_rename, null, p.name) { name ->
                        profiles.rename(p.id, name)
                        showPage(Page.PROFILES)
                    }
                    5 -> askProfileName(R.string.profile_add_title, getString(R.string.profile_copy_of, p.name), getString(R.string.profile_copy_name, p.name)) { name ->
                        Profiles.copy(this@MainActivity, p.id, name)
                        showPage(Page.PROFILES)
                    }
                    6 -> confirmDeleteProfile(p)
                }
                true
            }
        }.show()
    }

    /** Adds a profile, a copy of the one the settings pages show (as Yomitan's "Add"), and shows its settings. */
    private fun askAddProfile() {
        val profiles = Profiles(this)
        val from = profiles.get(profile.profile) ?: return
        askProfileName(R.string.profile_add_title, getString(R.string.profile_copy_of, from.name), getString(R.string.profile_new_name, profiles.list().size + 1)) { name ->
            profiles.edited = Profiles.copy(this, from.id, name).id
            restart(Page.PROFILES)
        }
    }

    /** Asks for a profile's name, [message] under the title, [name] filled in; [then] gets it if it isn't blank. */
    private fun askProfileName(title: Int, message: String?, name: String, then: (String) -> Unit) {
        val pad = (20 * resources.displayMetrics.density).toInt()
        val input = EditText(this).apply {
            setSingleLine()
            setText(name)
            selectAll()
            setHint(R.string.profile_name_hint)
        }
        AlertDialog.Builder(this)
            .setTitle(title)
            .apply { if (message != null) setMessage(message) }
            .setView(LinearLayout(this).apply {
                setPadding(pad, pad / 2, pad, 0)
                addView(input, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, WRAP_CONTENT))
            })
            .setPositiveButton(android.R.string.ok) { _, _ -> input.text.toString().trim().takeIf { it.isNotEmpty() }?.let(then) }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /**
     * Asks which apps use profile [p], as Yomitan's profile conditions on the page's address: the
     * overlay over one of them uses its settings. An app is in one profile at most.
     */
    private fun askProfileApps(p: Profile) {
        val others = Profiles(this).list().filter { it.id != p.id }
        AppPicker.show(this, getString(R.string.profile_apps_title, p.name), p.apps, { app ->
            others.firstOrNull { app in it.apps }?.let { getString(R.string.profile_app_elsewhere, it.name) }
        }) { apps ->
            Profiles(this).setApps(p.id, apps)
            showProfiles()
        }
    }

    private fun confirmDeleteProfile(p: Profile) {
        AlertDialog.Builder(this)
            .setTitle(R.string.profile_menu_delete)
            .setMessage(getString(R.string.profile_delete_confirm, p.name))
            .setPositiveButton(R.string.profile_menu_delete) { _, _ ->
                val shown = p.id == profile.profile
                if (!Profiles.remove(this, p.id)) return@setPositiveButton
                // The settings pages showed it: they show the default one now.
                if (shown) restart(Page.PROFILES) else showPage(Page.PROFILES)
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /** Asks whether the API keys go in the settings file, then sends it to an app from the share sheet. */
    private fun askExportSettings() {
        val name = SettingsArchive.fileName(java.time.LocalDate.now().toString())
        val pad = (20 * resources.displayMetrics.density).toInt()
        val keys = CheckBox(this).apply { setText(R.string.settings_export_keys) }
        val form = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, pad / 2, pad, 0)
            addView(keys)
            addView(TextView(this@MainActivity).apply { setText(R.string.settings_export_keys_hint) })
        }
        AlertDialog.Builder(this)
            .setTitle(R.string.settings_export)
            .setView(form)
            .setPositiveButton(R.string.share) { _, _ ->
                val file = FileTransfer.sendFile(this, name)
                if (exportSettings(keys.isChecked) { file.outputStream() }) FileTransfer.send(this, file)
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /** The settings, with the API keys if [withKeys], written to what [open] opens; whether that went well (it says how it went). */
    private fun exportSettings(withKeys: Boolean, open: () -> OutputStream): Boolean {
        val result = runCatching { open().use { SettingsFile.export(this, it, withKeys) } }
        val message = result.fold(
            { getString(if (withKeys) R.string.settings_exported_keys else R.string.settings_exported) },
            {
                Log.w(TAG, "Settings export failed", it)
                getString(R.string.settings_failed, it.message ?: it.javaClass.simpleName)
            },
        )
        Toast.makeText(this, message, Toast.LENGTH_LONG).show()
        return result.isSuccess
    }

    /** Reads a settings file, asks before replacing the settings, then shows them. */
    private fun importSettings(uri: Uri) {
        val read = runCatching { contentResolver.openInputStream(uri)!!.use { SettingsFile.read(this, it) } }.getOrElse {
            Toast.makeText(this, getString(R.string.settings_failed, it.message ?: it.javaClass.simpleName), Toast.LENGTH_LONG).show()
            return
        }
        val backup = read.backup
        val profiles = Profiles(this)
        val about = listOfNotNull(
            getString(R.string.settings_import_from, backup.exported.substringBefore('T'), backup.app),
            getString(R.string.settings_import_no_keys).takeIf { !backup.includesKeys },
            when {
                backup.profiles.isNotEmpty() && (backup.profiles.size > 1 || profiles.list().size > 1) ->
                    getString(R.string.settings_import_profiles, backup.profiles.joinToString(", ") { it.name })
                backup.profiles.isEmpty() && profiles.list().size > 1 -> getString(R.string.settings_import_one_profile, profiles.get(profile.profile)?.name)
                else -> null
            },
            getString(R.string.settings_import_words, read.words.comments, read.words.lookups, read.words.cards)
                .takeIf { read.words.comments > 0 || read.words.lookups + read.words.cards > 0 },
            getString(R.string.settings_import_script).takeIf { read.fieldScript },
        ).joinToString(" ")
        AlertDialog.Builder(this)
            .setTitle(R.string.settings_import)
            .setMessage(getString(R.string.settings_import_confirm, about))
            .setPositiveButton(R.string.settings_import_button) { _, _ ->
                val message = runCatching {
                    val missing = SettingsFile.apply(this, backup, profile.profile)
                    val (comments, lookups) = SettingsFile.addWords(this, read)
                    listOfNotNull(
                        if (missing.isEmpty()) getString(R.string.settings_imported) else getString(R.string.settings_imported_missing, missing.joinToString(", ")),
                        getString(R.string.settings_imported_words, comments, lookups).takeIf { comments + lookups > 0 },
                    ).joinToString(" ")
                }.getOrElse {
                    Log.w(TAG, "Settings import failed", it)
                    getString(R.string.settings_failed, it.message ?: it.javaClass.simpleName)
                }
                Toast.makeText(this, message, Toast.LENGTH_LONG).show()
                restart(null)
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /** Runs [work] in the background with its progress in the status line and bar under the collections' buttons, keeping the screen on. */
    private fun dictionaryWork(start: Int, work: ((RustDictionaries.Progress) -> Unit) -> String) {
        val buttons = listOf(R.id.export_collection, R.id.import_collection).map { findViewById<Button>(it) }
        buttons.forEach { it.isEnabled = false }
        val progress = startProgress(start, R.id.collection_status, R.id.collection_progress)
        background.execute {
            val message = try {
                work(progress)
            } catch (e: Exception) {
                Log.w(TAG, "Dictionary work failed: ${e.message}", e)
                getString(R.string.collection_failed, e.message ?: e.javaClass.simpleName)
            }
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                buttons.forEach { it.isEnabled = true }
                endProgress(message, R.id.collection_status, R.id.collection_progress)
                showDictionaries()
            }
        }
    }

    /**
     * Shows [start] in the status line [statusView], with the bar going, and keeps the screen on; what
     * it returns, called from any thread, shows how far the work is: a few times a second at most,
     * as some work tells it after each 64 kB.
     */
    private fun startProgress(start: Int, statusView: Int, barView: Int): (RustDictionaries.Progress) -> Unit {
        val status = findViewById<TextView>(statusView)
        val bar = findViewById<ProgressBar>(barView)
        status.visibility = View.VISIBLE
        status.setText(start)
        bar.visibility = View.VISIBLE
        bar.isIndeterminate = true
        working++
        keepScreenOn()
        var shown = 0L
        var known = false
        return { progress ->
            val now = SystemClock.elapsedRealtime()
            // At once when the bar goes from unknown to known or back, so a long last step shows as one
            if (now - shown >= 100 || (progress.total > 0) != known) {
                shown = now
                known = progress.total > 0
                val determinate = known
                runOnUiThread {
                    if (!isDestroyed) {
                        bar.isIndeterminate = !determinate
                        if (determinate) {
                            val permille = (progress.done * 1000 / progress.total).toInt().coerceIn(0, 1000)
                            bar.setProgress(permille, true)
                            status.text = getString(R.string.progress_percent, progress.text, permille / 10)
                        } else {
                            status.text = progress.text
                        }
                    }
                }
            }
        }
    }

    /** Shows [message] in the status line, in place of the progress, and lets the screen turn off. */
    private fun endProgress(message: String, statusView: Int, barView: Int) {
        working--
        keepScreenOn()
        findViewById<ProgressBar>(barView).visibility = View.GONE
        findViewById<TextView>(statusView).text = message
    }

    /** The size of the file at [uri], or 0 if its app doesn't say */
    private fun sizeOf(uri: Uri): Long = runCatching {
        if (uri.scheme == ContentResolver.SCHEME_FILE) File(uri.path!!).length()
        else contentResolver.query(uri, arrayOf(OpenableColumns.SIZE), null, null, null)?.use { c -> if (c.moveToFirst() && !c.isNull(0)) c.getLong(0) else 0L }
    }.getOrNull() ?: 0L

    /** The name of the file at [uri], or its address's end if its app doesn't say */
    private fun nameOf(uri: Uri): String = runCatching {
        if (uri.scheme == ContentResolver.SCHEME_FILE) null
        else contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c -> if (c.moveToFirst()) c.getString(0) else null }
    }.getOrNull() ?: uri.lastPathSegment.orEmpty().substringAfterLast('/')

    private fun fileSize(bytes: Long): String = android.text.format.Formatter.formatShortFileSize(this, bytes)

    /**
     * All dictionaries as one file (their own files, zipped), for Hiroi on another phone or a copy
     * to keep, written to what [open] opens; [then], on the worker, once it's written.
     */
    private fun exportCollection(open: () -> OutputStream, then: () -> Unit = {}) = dictionaryWork(R.string.collection_exporting) { progress ->
        val count = open().use { out ->
            dictionaries.exportCollection(out) { done, total -> progress(RustDictionaries.Progress(getString(R.string.collection_export_progress, done, total), done, total)) }
        }
        then()
        getString(R.string.collection_exported, count)
    }

    /** Dictionaries from a collection Hiroi exported, added after the ones here. */
    private fun importCollection(uri: Uri) = dictionaryWork(R.string.collection_importing) { progress ->
        contentResolver.openInputStream(uri)!!.use { input -> DictionaryImports.importCollection(this, input, sizeOf(uri), progress) }
    }

    override fun onResume() {
        super.onResume()
        profile.resume()
        OfflineExamples.start(this)
        val ready = accessibilityServiceEnabled()
        setStatus(R.id.accessibility_status, ready)
        findViewById<View>(R.id.accessibility_switched_off).visibility = if (!ready && serviceWasOn()) View.VISIBLE else View.GONE
        findViewById<TextView>(R.id.background_status).setText(if (runsInBackground()) R.string.background_status_on else R.string.background_status_off)
        setStatus(R.id.assistant_status, getSystemService(RoleManager::class.java).isRoleHeld(RoleManager.ROLE_ASSISTANT))
        showAnkiBackend()
        showNoteTypeStyles()
        showDictionaries()
        if (page == null) showHome()
    }

    /**
     * Imports the dictionaries (or collections) in [uris], one after another: [DictionaryImports]
     * shows how far each is under the import button, and asks about those already here.
     */
    private fun importDictionaries(uris: List<Uri>) {
        for (uri in uris) DictionaryImports.add(this, nameOf(uri), sizeOf(uri)) { contentResolver.openInputStream(uri)!! }
        // The page scrolled down, where the last import's results aren't in sight
        findViewById<ScrollView>(Page.DICTIONARIES.view).smoothScrollTo(0, 0)
    }

    private val onImports: () -> Unit = ::showImports

    /** How many of [DictionaryImports] were finished when the dictionaries were last listed */
    private var importsListed = 0

    /** The imports and updates under their buttons, with the dictionaries they added in the list */
    private fun showImports() {
        findViewById<ImportList>(R.id.import_list).show()
        keepScreenOn()
        val finished = DictionaryImports.items.count { it.finished }
        if (finished > importsListed) showDictionaries() else if (page == null) showNotices()
        importsListed = finished
    }

    /** The dictionary works going on ([startProgress]) */
    private var working = 0

    /** Keeps the screen on while dictionaries are imported or worked on */
    private fun keepScreenOn() {
        if (working > 0 || DictionaryImports.running) window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        else window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }

    /** The dictionaries that can't be used, as last found ([checkDictionaryProblems]) */
    private var dictionaryProblems: Map<Long, DictionaryProblem> = emptyMap()

    /** Looks for dictionaries that can't be used, off the main thread, and shows the list again if that changed */
    private fun checkDictionaryProblems() {
        background.execute {
            val problems = runCatching { dictionaries.problems() }.onFailure { Log.e(TAG, "Checking the dictionaries failed", it) }.getOrDefault(dictionaryProblems)
            runOnUiThread {
                if (!isDestroyed && problems != dictionaryProblems) {
                    dictionaryProblems = problems
                    showDictionaries(check = false)
                }
            }
        }
    }

    /** The line of a dictionary's row and details that says why it can't be used */
    private fun problemLine(problem: DictionaryProblem): CharSequence =
        SpannableStringBuilder(getString(if (problem.damaged) R.string.dictionary_damaged else R.string.dictionary_unopenable, problem.reason)).apply {
            setSpan(ForegroundColorSpan(themeColor(android.R.attr.colorError)), 0, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }

    private fun showDictionaries(check: Boolean = true) {
        if (check) checkDictionaryProblems()
        if (page == null) showNotices()
        val list = findViewById<LinearLayout>(R.id.dictionary_list)
        list.removeAllViews()
        val installed = dictionaries.dictionaries()
        if (installed.isEmpty()) {
            list.addView(TextView(this).apply { setText(R.string.no_dictionaries_installed) })
        }
        showSorting()
        showGrouping()
        val pending = foundUpdates.pending(installed)
        showUpdateBanner(installed.filter { it.id in pending && it.id !in DictionaryImports.updating })
        val density = resources.displayMetrics.density
        val kinds = DictionarySettings(this).kinds(dictionaries, enabledOnly = false)
        for ((index, info) in installed.withIndex()) {
            val row = LinearLayout(this).apply {
                gravity = Gravity.CENTER_VERTICAL
                setPadding(0, (6 * density).toInt(), 0, (6 * density).toInt())
            }
            // On or off, as Yomitan's switch per dictionary
            row.addView(CheckBox(this).apply {
                isChecked = info.enabled
                contentDescription = getString(R.string.dictionary_enabled, info.title)
                setOnCheckedChangeListener { _, checked -> setDictionaryEnabled(info, checked) }
            })
            // Its place in the order, which is its priority
            row.addView(
                TextView(this).apply {
                    text = getString(R.string.dictionary_position, index + 1)
                    setTextAppearance(android.R.style.TextAppearance_DeviceDefault_Medium)
                    setTextColor(themeColor(android.R.attr.textColorSecondary))
                    gravity = Gravity.END
                    minWidth = (32 * density).toInt()
                    setPadding(0, 0, (10 * density).toInt(), 0)
                    alpha = if (info.enabled) 1f else 0.5f
                },
            )
            row.addView(
                TextView(this).apply {
                    text = SpannableStringBuilder(describe(info, kinds[info.title])).apply {
                        pending[info.id]?.let { append('\n').append(getString(R.string.update_available_line, it.revision)) }
                        dictionaryProblems[info.id]?.let { append('\n').append(problemLine(it)) }
                    }
                    alpha = if (info.enabled) 1f else 0.5f
                    // Its details and settings, as Yomitan's per dictionary
                    setOnClickListener { showDictionaryDetails(info) }
                },
                LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f),
            )
            // The order is the priority, as in Yomitan: results show higher dictionaries first.
            for ((label, by) in listOf("▲" to -1, "▼" to 1)) {
                row.addView(
                    Button(this, null, android.R.attr.borderlessButtonStyle).apply {
                        text = label
                        minWidth = 0
                        minimumWidth = 0
                        contentDescription = getString(if (by < 0) R.string.dictionary_up else R.string.dictionary_down)
                        isEnabled = if (by < 0) info != installed.first() else info != installed.last()
                        setOnClickListener { moveDictionary(info, by) }
                    },
                )
            }
            // Yomitan's menu per dictionary
            row.addView(
                Button(this, null, android.R.attr.borderlessButtonStyle).apply {
                    text = "⋮"
                    minWidth = 0
                    minimumWidth = 0
                    contentDescription = getString(R.string.dictionary_more, DictionarySettings(this@MainActivity).name(info.title))
                    setOnClickListener { showDictionaryMenu(this, info, installed.size) }
                },
            )
            list.addView(row)
        }
    }

    private fun setDictionaryEnabled(info: DictionaryInfo, enabled: Boolean) {
        background.execute {
            dictionaries.setEnabled(info.id, enabled)
            runOnUiThread { if (!isDestroyed) showDictionaries() }
        }
    }

    private fun moveDictionary(info: DictionaryInfo, by: Int) {
        background.execute {
            dictionaries.move(info.id, by)
            runOnUiThread { if (!isDestroyed) showDictionaries() }
        }
    }

    /** As Yomitan's dictionary menu: details, rename, move to a place, delete. */
    private fun showDictionaryMenu(anchor: View, info: DictionaryInfo, count: Int) {
        PopupMenu(this, anchor).apply {
            menu.add(0, 1, 0, R.string.dictionary_details)
            menu.add(0, 2, 1, R.string.dictionary_rename)
            // Only dictionaries with definitions have a tab to show them in
            if (info.terms > 0) menu.add(0, 5, 2, R.string.dictionary_tab)
            if (info.terms > 0) menu.add(0, 6, 2, R.string.dictionary_kind)
            menu.add(0, 3, 3, R.string.dictionary_move_to).isEnabled = count > 1
            menu.add(0, 4, 4, R.string.dictionary_delete)
            setOnMenuItemClickListener { item ->
                when (item.itemId) {
                    1 -> showDictionaryDetails(info)
                    2 -> renameDictionaryAlias(info)
                    5 -> askTab(info)
                    6 -> askKind(info)
                    3 -> askMoveTo(info, count)
                    4 -> confirmDelete(info)
                }
                true
            }
        }.show()
    }

    /** Asks for the name to show for [info] (Yomitan's alias): Reset names it by its title again. */
    private fun renameDictionaryAlias(info: DictionaryInfo) {
        val settings = DictionarySettings(this)
        val pad = (20 * resources.displayMetrics.density).toInt()
        val input = EditText(this).apply {
            setSingleLine()
            setText(settings.name(info.title))
            selectAll()
        }
        AlertDialog.Builder(this)
            .setTitle(R.string.dictionary_rename_title)
            .setMessage(getString(R.string.dictionary_rename_message, info.title))
            .setView(LinearLayout(this).apply {
                setPadding(pad, 0, pad, 0)
                addView(input, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, WRAP_CONTENT))
            })
            .setPositiveButton(R.string.dictionary_rename_save) { _, _ ->
                // As Yomitan, a blank name changes nothing
                if (input.text.isNotBlank()) settings.setAlias(info.title, input.text.toString())
                showDictionaries()
            }
            .setNeutralButton(R.string.dictionary_rename_reset) { _, _ ->
                settings.setAlias(info.title, null)
                showDictionaries()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /** Asks for the tab to show [info]'s definitions in: Reset puts it in its kind's or language's again. */
    private fun askTab(info: DictionaryInfo) {
        background.execute {
            val settings = DictionarySettings(this)
            val language = settings.defaultTabs(dictionaries, enabledOnly = false)[info.title] ?: RustSetup.japaneseTab
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                val pad = (20 * resources.displayMetrics.density).toInt()
                val input = EditText(this).apply {
                    setSingleLine()
                    setText(settings.tabOverrides[info.title] ?: language)
                    selectAll()
                }
                AlertDialog.Builder(this)
                    .setTitle(R.string.dictionary_tab_title)
                    .setMessage(getString(R.string.dictionary_tab_message, settings.name(info.title), language))
                    .setView(LinearLayout(this).apply {
                        setPadding(pad, 0, pad, 0)
                        addView(input, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, WRAP_CONTENT))
                    })
                    .setPositiveButton(R.string.dictionary_rename_save) { _, _ -> settings.setTab(info.title, input.text.toString(), language) }
                    .setNeutralButton(R.string.dictionary_rename_reset) { _, _ -> settings.setTab(info.title, null, language) }
                    .setNegativeButton(android.R.string.cancel, null)
                    .show()
            }
        }
    }

    /**
     * Asks for [info]'s kind ([DictionaryKind]): words, names, grammar or an encyclopedia, the
     * detected one marked. Choosing that one goes back to detecting it.
     */
    private fun askKind(info: DictionaryInfo) {
        background.execute {
            val settings = DictionarySettings(this)
            val detected = dictionaries.detectedKinds(enabledOnly = false)[info.title] ?: DictionaryKind.WORDS
            val current = settings.kinds(dictionaries, enabledOnly = false)[info.title] ?: detected
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                val kinds = DictionaryKind.entries
                val labels = kinds.map { kind ->
                    val about = getString(kindAbout(kind))
                    if (kind == detected) getString(R.string.dictionary_kind_detected, about) else about
                }
                AlertDialog.Builder(this)
                    .setTitle(getString(R.string.dictionary_kind_title, settings.name(info.title)))
                    .setSingleChoiceItems(labels.toTypedArray(), kinds.indexOf(current)) { dialog, which ->
                        settings.setKind(info.title, kinds[which], detected)
                        dialog.dismiss()
                        showDictionaries()
                    }
                    .setNegativeButton(android.R.string.cancel, null)
                    .show()
            }
        }
    }

    /** What a dictionary of [kind] has, and where its results show */
    private fun kindAbout(kind: DictionaryKind): Int = when (kind) {
        DictionaryKind.WORDS -> R.string.dictionary_kind_words_about
        DictionaryKind.NAMES -> R.string.dictionary_kind_names_about
        DictionaryKind.GRAMMAR -> R.string.dictionary_kind_grammar_about
        DictionaryKind.ENCYCLOPEDIA -> R.string.dictionary_kind_encyclopedia_about
    }

    /** Asks for the place (1 to [count]) to move [info] to, as Yomitan's "Move to…". */
    private fun askMoveTo(info: DictionaryInfo, count: Int) {
        val pad = (20 * resources.displayMetrics.density).toInt()
        val place = dictionaries.dictionaries().indexOfFirst { it.id == info.id } + 1
        val input = EditText(this).apply {
            inputType = android.text.InputType.TYPE_CLASS_NUMBER
            setText(place.toString())
            selectAll()
        }
        AlertDialog.Builder(this)
            .setTitle(R.string.dictionary_move_title)
            .setMessage(getString(R.string.dictionary_move_message, DictionarySettings(this).name(info.title), count))
            .setView(LinearLayout(this).apply {
                setPadding(pad, 0, pad, 0)
                addView(input, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, WRAP_CONTENT))
            })
            .setPositiveButton(R.string.dictionary_move) { _, _ ->
                val to = input.text.toString().toIntOrNull() ?: return@setPositiveButton
                background.execute {
                    dictionaries.moveTo(info.id, to.coerceIn(1, count) - 1)
                    runOnUiThread { if (!isDestroyed) showDictionaries() }
                }
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /**
     * A dictionary in the list: its name (with its title below, if it was renamed), what kinds of
     * dictionary it is (its definitions by [kind]), then its revision and what it has.
     */
    private fun describe(info: DictionaryInfo, kind: DictionaryKind?): CharSequence {
        val name = DictionarySettings(this).name(info.title)
        val secondary = themeColor(android.R.attr.textColorSecondary)
        val text = SpannableStringBuilder()
        fun styled(part: String, vararg spans: Any) {
            val start = text.length
            text.append(part)
            for (span in spans) text.setSpan(span, start, text.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
        styled(name, StyleSpan(Typeface.BOLD), RelativeSizeSpan(1.15f), ForegroundColorSpan(themeColor(android.R.attr.textColorPrimary)))
        if (name != info.title) {
            text.append('\n')
            styled(getString(R.string.dictionary_title_line, info.title), ForegroundColorSpan(secondary))
        }
        val kinds = dictionaryKinds(info, kind)
        if (kinds.isNotEmpty()) {
            text.append('\n')
            styled(kinds.joinToString(" · "), StyleSpan(Typeface.BOLD), ForegroundColorSpan(themeColor(android.R.attr.colorAccent)))
        }
        val details = listOfNotNull(
            info.revision.takeIf { it.isNotEmpty() }?.let { getString(R.string.dictionary_revision, it) },
            info.terms.takeIf { it > 0 }?.let { getString(R.string.count_terms, it) },
            info.frequencies.takeIf { it > 0 }?.let { getString(R.string.count_frequency_values, it) },
            (info.meta - info.frequencies).takeIf { it > 0 }?.let { getString(R.string.count_pitch_accents, it) },
            info.kanji.takeIf { it > 0 }?.let { getString(R.string.count_kanji, it) },
            info.images.takeIf { it > 0 }?.let { getString(R.string.count_images, it) },
        )
        if (details.isNotEmpty()) {
            text.append('\n')
            styled(details.joinToString(" · "), ForegroundColorSpan(secondary), RelativeSizeSpan(0.9f))
        }
        return text
    }

    /**
     * What kinds of dictionary [info] is, by what it has: definitions (names, grammar or an
     * encyclopedia's by its [kind]), frequencies (ranks or occurrence counts, as its index.json
     * says), pitch accents or IPA (its other values per word), kanji.
     */
    private fun dictionaryKinds(info: DictionaryInfo, kind: DictionaryKind?): List<String> = listOfNotNull(
        info.takeIf { it.terms > 0 }?.let {
            getString(
                when (kind) {
                    DictionaryKind.NAMES -> R.string.dictionary_kind_names
                    DictionaryKind.GRAMMAR -> R.string.dictionary_kind_grammar
                    DictionaryKind.ENCYCLOPEDIA -> R.string.dictionary_kind_encyclopedia
                    DictionaryKind.WORDS, null -> R.string.dictionary_kind_terms
                },
            )
        },
        info.takeIf { it.frequencies > 0 }?.let {
            when (it.frequencyMode) {
                "rank-based" -> getString(R.string.dictionary_kind_frequency_mode, getString(R.string.frequency_rank))
                "occurrence-based" -> getString(R.string.dictionary_kind_frequency_mode, getString(R.string.frequency_occurrence))
                else -> getString(R.string.dictionary_kind_frequency)
            }
        },
        getString(R.string.dictionary_kind_pronunciation).takeIf { info.meta > info.frequencies },
        getString(R.string.dictionary_kind_kanji).takeIf { info.kanji > 0 },
    )

    private fun themeColor(attr: Int): Int {
        val attrs = obtainStyledAttributes(intArrayOf(attr))
        try {
            return attrs.getColor(0, Color.GRAY)
        } finally {
            attrs.recycle()
        }
    }

    /** Yomitan's audio settings: the 🔊 button, its sources in order, auto-play, volume and fallback sound. */
    private fun showAudioSources() {
        val audio = AudioSettings(this)
        findViewById<Button>(R.id.audio_sources).text =
            getString(R.string.audio_sources, audio.sources.joinToString(", ") { AudioSources.label(this, AudioSource(it.type)) }.ifEmpty { getString(R.string.sort_none) })
    }

    /** The local audio database's size and recordings per source, or that there's none; its buttons as fit */
    private fun showLocalAudio() {
        background.execute {
            val file = AndroidLocalAudio.file(this)
            val counts = runCatching { AndroidLocalAudio.open(this)?.counts() }.getOrNull()
            // A database put there by hand: the first audio source, once (removing it there stays)
            val added = counts != null && AudioSettings(this).offerLocal("${file.length()}:${file.lastModified()}")
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                if (added) showAudioSources()
                val status = findViewById<TextView>(R.id.local_audio_status)
                status.visibility = View.VISIBLE
                status.text = if (counts == null) getString(R.string.local_audio_none) else {
                    val order = AudioSettings(this).localOrder
                    val sources = LocalAudio.sorted(counts.keys.map { LocalRecording(it, null, null, "") }, order).map { it.source }
                    getString(R.string.local_audio_info, fileSize(file.length()), sources.joinToString(" · ") { "${LocalAudio.sourceName(it)} ${"%,d".format(counts.getValue(it))}" })
                }
                findViewById<Button>(R.id.local_audio_order).isEnabled = counts != null && counts.size > 1
                findViewById<Button>(R.id.local_audio_remove).isEnabled = file.exists()
            }
        }
    }

    /**
     * Copies the local audio database at [uri] (android.db, made by the Local Audio Server add-on)
     * into Hiroi's files, checks it's one, and puts it first among the audio sources.
     */
    private fun importLocalAudio(uri: Uri) {
        val progress = startProgress(R.string.local_audio_copying, R.id.local_audio_status, R.id.local_audio_progress)
        background.execute {
            val target = AndroidLocalAudio.file(this)
            val copy = File(target.path + ".copying")
            val result = runCatching {
                val total = sizeOf(uri)
                val text = getString(R.string.local_audio_copying)
                contentResolver.openInputStream(uri)!!.use { input ->
                    copy.outputStream().use { output ->
                        val buffer = ByteArray(1 shl 16)
                        var done = 0L
                        while (true) {
                            val n = input.read(buffer)
                            if (n < 0) break
                            output.write(buffer, 0, n)
                            done += n
                            progress(RustDictionaries.Progress(text, done, total))
                        }
                    }
                }
                AndroidLocalAudio(copy).close() // throws if it isn't one
                AndroidLocalAudio.close()
                if (target.exists() && !target.delete()) throw java.io.IOException("Couldn't replace ${target.name}")
                if (!copy.renameTo(target)) throw java.io.IOException("Couldn't move ${copy.name} into place")
                val audio = AudioSettings(this)
                audio.offerLocal("${target.length()}:${target.lastModified()}")
            }
            if (result.isFailure) copy.delete()
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                endProgress(
                    result.fold({ getString(R.string.local_audio_ready) }, { getString(R.string.local_audio_failed, it.message ?: it.javaClass.simpleName) }),
                    R.id.local_audio_status, R.id.local_audio_progress,
                )
                showAudioSources()
                if (result.isSuccess) showLocalAudio()
            }
        }
    }

    /** The order of the local audio database's sources, the first tried first */
    private fun orderLocalAudio() {
        background.execute {
            val counts = runCatching { AndroidLocalAudio.open(this)?.counts() }.getOrNull() ?: return@execute
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                val audio = AudioSettings(this)
                val dp = resources.displayMetrics.density
                val list = LinearLayout(this).apply {
                    orientation = LinearLayout.VERTICAL
                    setPadding((20 * dp).toInt(), (8 * dp).toInt(), (20 * dp).toInt(), 0)
                }
                fun render() {
                    list.removeAllViews()
                    val order = LocalAudio.sorted(counts.keys.map { LocalRecording(it, null, null, "") }, audio.localOrder).map { it.source }
                    order.forEachIndexed { i, source ->
                        val row = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL }
                        row.addView(TextView(this).apply { text = "${i + 1}. ${LocalAudio.sourceName(source)}" }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
                        for ((label, by) in listOf("▲" to -1, "▼" to 1)) {
                            row.addView(Button(this, null, android.R.attr.borderlessButtonStyle).apply {
                                text = label
                                minWidth = 0
                                minimumWidth = 0
                                isEnabled = i + by in order.indices
                                setOnClickListener {
                                    audio.localOrder = order.toMutableList().apply { add(i + by, removeAt(i)) }
                                    render()
                                }
                            })
                        }
                        list.addView(row)
                    }
                }
                render()
                AlertDialog.Builder(this)
                    .setTitle(R.string.local_audio_order_title)
                    .setView(list)
                    .setPositiveButton(R.string.done, null)
                    .setOnDismissListener { showLocalAudio() }
                    .show()
            }
        }
    }

    /** Deletes Hiroi's copy of the local audio database, after asking */
    private fun removeLocalAudio() {
        val file = AndroidLocalAudio.file(this)
        AlertDialog.Builder(this)
            .setMessage(getString(R.string.local_audio_remove_confirm, fileSize(file.length())))
            .setPositiveButton(R.string.local_audio_remove) { _, _ ->
                AndroidLocalAudio.close()
                file.delete()
                findViewById<TextView>(R.id.local_audio_status).text = getString(R.string.local_audio_none)
                showLocalAudio()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    private fun setUpAudio() {
        val audio = AudioSettings(this)
        findViewById<CheckBox>(R.id.audio_enabled).apply {
            isChecked = audio.enabled
            setOnCheckedChangeListener { _, checked -> audio.enabled = checked }
        }
        findViewById<CheckBox>(R.id.audio_auto_play).apply {
            isChecked = audio.autoPlay
            setOnCheckedChangeListener { _, checked -> audio.autoPlay = checked }
        }
        showAudioSources()
        findViewById<Button>(R.id.audio_sources).setOnClickListener { AudioSources.edit(this, audio) { showAudioSources() } }
        showLocalAudio()
        findViewById<Button>(R.id.local_audio_choose).setOnClickListener {
            startActivityForResult(FileTransfer.openIntent(), REQUEST_LOCAL_AUDIO)
        }
        findViewById<Button>(R.id.local_audio_order).setOnClickListener { orderLocalAudio() }
        findViewById<Button>(R.id.local_audio_remove).setOnClickListener { removeLocalAudio() }
        val volumeLabel = findViewById<TextView>(R.id.audio_volume_label)
        findViewById<SeekBar>(R.id.audio_volume).apply {
            progress = audio.volume
            volumeLabel.text = getString(R.string.audio_volume, audio.volume)
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(bar: SeekBar, value: Int, fromUser: Boolean) {
                    audio.volume = value
                    volumeLabel.text = getString(R.string.audio_volume, value)
                }
                override fun onStartTrackingTouch(bar: SeekBar) {}
                override fun onStopTrackingTouch(bar: SeekBar) {}
            })
        }
        val fallback = findViewById<Button>(R.id.audio_fallback)
        val fallbackLabels = mapOf("none" to R.string.audio_fallback_none, "click" to R.string.audio_fallback_click, "bloop" to R.string.audio_fallback_bloop)
        fun showFallback() { fallback.text = getString(R.string.audio_fallback, getString(fallbackLabels.getValue(audio.fallbackSound))) }
        showFallback()
        fallback.setOnClickListener {
            val sounds = AudioSettings.FALLBACK_SOUNDS
            AlertDialog.Builder(this)
                .setSingleChoiceItems(sounds.map { getString(fallbackLabels.getValue(it)) }.toTypedArray(), sounds.indexOf(audio.fallbackSound)) { dialog, which ->
                    audio.fallbackSound = sounds[which]
                    showFallback()
                    dialog.dismiss()
                }
                .show()
        }
    }

    /** The languages to translate into, the services in their order, automatic translation and Firefox's models. */
    private fun setUpTranslation() {
        val settings = TranslationSettings(this)
        val target = findViewById<Button>(R.id.translation_target)
        val moreTargets = findViewById<Button>(R.id.translation_more_targets)
        fun showTarget() {
            target.text = getString(R.string.translation_target, TargetLanguage.of(settings.target).name)
            moreTargets.text = getString(R.string.translation_more_targets, settings.moreTargets.joinToString(", ") { TargetLanguage.of(it).name }.ifEmpty { getString(R.string.sort_none) })
        }
        showTarget()
        target.setOnClickListener {
            val languages = TargetLanguage.ALL
            AlertDialog.Builder(this)
                .setSingleChoiceItems(languages.map { it.name }.toTypedArray(), languages.indexOfFirst { it.code == settings.target }) { dialog, which ->
                    settings.target = languages[which].code
                    showTarget()
                    showModel()
                    dialog.dismiss()
                }
                .show()
        }
        moreTargets.setOnClickListener {
            val languages = TargetLanguage.ALL.filter { it.code != settings.target }
            val chosen = settings.moreTargets.toSet()
            val checked = BooleanArray(languages.size) { languages[it].code in chosen }
            AlertDialog.Builder(this)
                .setTitle(R.string.translation_more_targets_title)
                .setMultiChoiceItems(languages.map { it.name }.toTypedArray(), checked) { _, which, isChecked -> checked[which] = isChecked }
                .setPositiveButton(android.R.string.ok) { _, _ ->
                    settings.moreTargets = languages.filterIndexed { i, _ -> checked[i] }.map { it.code }
                    showTarget()
                    showModel()
                }
                .setNegativeButton(android.R.string.cancel, null)
                .show()
        }
        val services = findViewById<Button>(R.id.translation_services)
        fun showServices() {
            services.text = getString(
                R.string.translation_services,
                settings.services.joinToString(", ") { TranslationServices.label(this, it, withDetail = false) }.ifEmpty { getString(R.string.sort_none) },
            )
        }
        showServices()
        services.setOnClickListener {
            TranslationServices.edit(this, settings) {
                showServices()
                showDeepLUsage()
            }
        }
        val formality = findViewById<Button>(R.id.translation_formality)
        val formalities = TranslationSettings.FORMALITIES
        val formalityLabels = listOf(R.string.translation_formality_default, R.string.translation_formality_more, R.string.translation_formality_less)
        fun showFormality() { formality.text = getString(R.string.translation_formality, getString(formalityLabels[formalities.indexOf(settings.formality)])) }
        showFormality()
        formality.setOnClickListener {
            AlertDialog.Builder(this)
                .setTitle(R.string.translation_formality_title)
                .setSingleChoiceItems(formalityLabels.map(::getString).toTypedArray(), formalities.indexOf(settings.formality)) { dialog, which ->
                    settings.formality = formalities[which]
                    showFormality()
                    dialog.dismiss()
                }
                .show()
        }
        findViewById<CheckBox>(R.id.translation_auto).apply {
            isChecked = settings.auto
            setOnCheckedChangeListener { _, checked -> settings.auto = checked }
        }
        // Only where LFM2 runs
        findViewById<CheckBox>(R.id.translation_background).apply {
            visibility = if (Lfm2Translation.unavailable(this@MainActivity) == null) View.VISIBLE else View.GONE
            isChecked = settings.background
            setOnCheckedChangeListener { _, checked -> settings.background = checked }
        }
        findViewById<Button>(R.id.translation_model_download).setOnClickListener { modelAction(R.string.translation_model_downloading) { OnDeviceTranslation.download(this, it) } }
        findViewById<Button>(R.id.translation_model_delete).setOnClickListener { modelAction(R.string.translation_model_deleting) { OnDeviceTranslation.deleteModels(this) } }
        showModel()
    }

    /** How much of the month's characters the DeepL key (the first one set up) has used, if there is one */
    private fun showDeepLUsage() {
        val view = findViewById<TextView>(R.id.translation_deepl_usage)
        val key = TranslationSettings(this).services.firstOrNull { it.type == "deepl" && it.key.isNotBlank() }?.key
        view.visibility = if (key == null) View.GONE else View.VISIBLE
        if (key == null) return
        view.text = getString(R.string.translation_deepl_usage_checking)
        translationWorker.execute {
            val usage = runCatching { RustTranslation.deeplUsage(this, key) }
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                view.text = usage.fold(
                    { getString(R.string.translation_deepl_usage, "%,d".format(it.used), "%,d".format(it.limit), if (it.limit > 0) (it.used * 100 / it.limit).toInt() else 0) },
                    { getString(R.string.translation_deepl_usage_failed, it.message ?: it.javaClass.simpleName) },
                )
            }
        }
    }

    /** Whether Firefox's models for the languages translated into are on the phone. */
    private fun showModel(state: String? = null) {
        val status = findViewById<TextView>(R.id.translation_model_status)
        val targets = TranslationSettings(this).targets
        val language = targets.joinToString(", ") { TargetLanguage.of(it).name }
        if (state != null) {
            status.text = getString(R.string.translation_model_status, language, state)
            return
        }
        status.text = getString(R.string.translation_model_status, language, getString(R.string.translation_model_checking))
        translationWorker.execute {
            val ready = runCatching { targets.all { OnDeviceTranslation.isReady(this, it) } }.getOrDefault(false)
            runOnUiThread {
                if (isDestroyed || TranslationSettings(this).targets != targets) return@runOnUiThread
                // Japanese → English, and from English into each other language
                val missing = getString(R.string.translation_model_missing, 70 + 40 * targets.count { it != "en" })
                status.text = getString(R.string.translation_model_status, language, if (ready) getString(R.string.translation_model_ready) else missing)
                findViewById<Button>(R.id.translation_model_download).isEnabled = !ready
                findViewById<Button>(R.id.translation_model_delete).isEnabled = ready
            }
        }
    }

    /** Downloads or deletes Firefox's models in the background (for each language translated into), then shows how that went. */
    private fun modelAction(working: Int, action: (target: String) -> Unit) {
        val targets = TranslationSettings(this).targets
        findViewById<Button>(R.id.translation_model_download).isEnabled = false
        findViewById<Button>(R.id.translation_model_delete).isEnabled = false
        showModel(getString(working))
        translationWorker.execute {
            val result = runCatching { targets.forEach(action) }
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                result.exceptionOrNull()?.let { showModel(getString(R.string.translation_model_failed, it.message ?: it.javaClass.simpleName)) } ?: showModel()
            }
        }
    }

    /** Yomitan's ways a dictionary's definitions can be collapsed ([DictionarySettings.COLLAPSIBLE]) */
    private val collapsibleLabels = mapOf(
        DictionarySettings.NOT_COLLAPSIBLE to R.string.collapsible_not, "expanded" to R.string.collapsible_expanded,
        "collapsed" to R.string.collapsible_collapsed, "force-expanded" to R.string.collapsible_force_expanded,
        "force-collapsed" to R.string.collapsible_force_collapsed,
    )

    /** How a dictionary can write its word in its definitions ([HeadwordMark]): short, for its button, and what it does, to choose */
    private val headwordMarkLabels = mapOf(
        HeadwordMark.NONE to R.string.headword_mark_none, HeadwordMark.WORD to R.string.headword_mark_word, HeadwordMark.STEM to R.string.headword_mark_stem,
    )
    private val headwordMarkAbout = mapOf(
        HeadwordMark.NONE to R.string.headword_mark_none_about, HeadwordMark.WORD to R.string.headword_mark_word_about, HeadwordMark.STEM to R.string.headword_mark_stem_about,
    )

    private val groupingLabels = mapOf(
        "split" to R.string.grouping_split, "group" to R.string.grouping_group,
        "term" to R.string.grouping_term, "merge" to R.string.grouping_merge,
    )

    /** Yomitan's result grouping mode; for related terms, the primary and secondary dictionaries. */
    private fun showGrouping() {
        val settings = DictionarySettings(this)
        val mode = settings.resultGrouping
        val related = mode == "merge"
        val titles = dictionaries.dictionaries().map { it.title }
        findViewById<Button>(R.id.result_grouping).apply {
            text = getString(R.string.grouping_mode, getString(groupingLabels.getValue(mode)))
            setOnClickListener {
                val modes = Grouping.MODES
                AlertDialog.Builder(this@MainActivity)
                    .setTitle(R.string.grouping_title)
                    .setSingleChoiceItems(modes.map { getString(groupingLabels.getValue(it)) }.toTypedArray(), modes.indexOf(settings.resultGrouping)) { dialog, which ->
                        settings.resultGrouping = modes[which]
                        showGrouping()
                        dialog.dismiss()
                    }
                    .show()
            }
        }
        for (id in listOf(R.id.related_hint, R.id.main_dictionary, R.id.secondary_dictionaries)) {
            findViewById<View>(id).visibility = if (related) View.VISIBLE else View.GONE
        }
        findViewById<Button>(R.id.main_dictionary).apply {
            text = getString(R.string.grouping_main, settings.mainDictionary.ifEmpty { getString(R.string.sort_none) })
            setOnClickListener {
                val choices = listOf("") + titles
                AlertDialog.Builder(this@MainActivity)
                    .setSingleChoiceItems(choices.map { it.ifEmpty { getString(R.string.sort_none) } }.toTypedArray(), choices.indexOf(settings.mainDictionary)) { dialog, which ->
                        settings.mainDictionary = choices[which]
                        showGrouping()
                        dialog.dismiss()
                    }
                    .show()
            }
        }
        findViewById<Button>(R.id.secondary_dictionaries).apply {
            val secondary = settings.secondaryDictionaries.filter { it in titles }
            text = getString(R.string.grouping_secondary, secondary.joinToString(", ").ifEmpty { getString(R.string.sort_none) })
            setOnClickListener {
                val checked = BooleanArray(titles.size) { titles[it] in settings.secondaryDictionaries }
                AlertDialog.Builder(this@MainActivity)
                    .setMultiChoiceItems(titles.toTypedArray(), checked) { _, which, on ->
                        settings.secondaryDictionaries = if (on) settings.secondaryDictionaries + titles[which] else settings.secondaryDictionaries - titles[which]
                    }
                    .setPositiveButton(R.string.done) { _, _ -> showGrouping() }
                    .setOnDismissListener { showGrouping() }
                    .show()
            }
        }
    }

    /** The frequency list results are sorted by, or the lists' average (until one is chosen), and its order. */
    private fun showSorting() {
        val settings = DictionarySettings(this)
        val dictionary = findViewById<Button>(R.id.sort_dictionary)
        val order = findViewById<Button>(R.id.sort_order)
        background.execute {
            val sort = settings.frequencySort(dictionaries)
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                val name = when {
                    sort == null -> getString(R.string.sort_none)
                    sort.average -> getString(R.string.sort_average)
                    else -> sort.dictionaries.first()
                }
                dictionary.text = getString(R.string.sort_dictionary, name)
                order.setText(if (sort?.ascending != false) R.string.sort_ascending else R.string.sort_descending)
                // The average is of ranks, the lowest first
                order.isEnabled = sort != null && !sort.average
            }
        }
    }

    private fun chooseSortDictionary() {
        val lists = dictionaries.enabledDictionaries().filter { it.frequencies > 0 }.map { it.title }
        if (lists.isEmpty()) {
            AlertDialog.Builder(this).setMessage(R.string.sort_no_lists).setPositiveButton(android.R.string.ok, null).show()
            return
        }
        val choices = listOf(getString(R.string.sort_none), getString(R.string.sort_average_choice)) + lists
        val current = DictionarySettings(this).sortDictionary
        val checked = when (current) {
            "" -> 0
            in lists -> lists.indexOf(current) + 2
            else -> 1
        }
        AlertDialog.Builder(this)
            .setTitle(R.string.sort_title)
            .setSingleChoiceItems(choices.toTypedArray(), checked) { dialog, which ->
                dialog.dismiss()
                val title = when (which) {
                    0 -> ""
                    1 -> DictionarySettings.AVERAGE
                    else -> lists[which - 2]
                }
                background.execute {
                    DictionarySettings(this).choose(dictionaries, title)
                    runOnUiThread { if (!isDestroyed) showSorting() }
                }
            }
            .show()
    }

    /** Updates found by the checks, kept until they're installed */
    private val foundUpdates by lazy { FoundUpdates(this) }

    /** The dictionaries with updates at the top of the dictionaries page, with a button to choose which to install */
    private fun showUpdateBanner(withUpdates: List<DictionaryInfo>) {
        findViewById<View>(R.id.update_banner).visibility = if (withUpdates.isEmpty()) View.GONE else View.VISIBLE
        val settings = DictionarySettings(this)
        findViewById<TextView>(R.id.update_banner_text).text = getString(R.string.updates_banner, withUpdates.joinToString(", ") { settings.name(it.title) })
    }

    /**
     * The weekly check, when the home screen or the dictionaries page opens, if it's on and a week
     * has passed since the last one. It shows nothing unless it finds updates, and then only there.
     */
    private fun checkForUpdatesWeekly() {
        if (!DictionarySettings(this).weeklyUpdateCheck || !foundUpdates.due(System.currentTimeMillis())) return
        checkForUpdates(quiet = true)
    }

    /**
     * Asks each dictionary's update link for its latest revision, then offers the newer ones;
     * [quiet] (the weekly check) shows only what it found, in the list, the page's banner and the
     * home screen.
     */
    private fun checkForUpdates(only: DictionaryInfo? = null, quiet: Boolean = false) {
        val status = findViewById<TextView>(R.id.update_status)
        val error = findViewById<TextView>(R.id.update_error)
        val bar = findViewById<View>(R.id.update_progress)
        val button = findViewById<Button>(R.id.check_updates)
        if (!quiet) {
            DictionaryImports.clearFinished()
            findViewById<View>(R.id.update_check).visibility = View.VISIBLE
            findViewById<TextView>(R.id.update_check_title).text = only?.let { DictionarySettings(this).name(it.title) } ?: getString(R.string.updates_check)
            status.setText(R.string.updates_checking)
            status.visibility = View.VISIBLE
            error.visibility = View.GONE
            bar.visibility = View.VISIBLE
            button.isEnabled = false
            // Asked for in a dictionary's settings, further down
            findViewById<ScrollView>(Page.DICTIONARIES.view).smoothScrollTo(0, 0)
        }
        updateChecks.execute {
            // One queued behind another (the page opened again meanwhile) finds it done
            if (quiet && !foundUpdates.due(System.currentTimeMillis())) return@execute
            val installed = (only?.let(::listOf) ?: dictionaries.dictionaries())
            // Checked by the Rust core, those with an update source (their index.json's links)
            val result = RustSetup.checkUpdates(this, installed.map { it.id to dictionaries.summary(it.id) })
            val byId = installed.associateBy { it.id }
            val checked = object {
                val found = result.found.mapNotNull { (id, update) -> byId[id]?.let { it to DictionaryUpdates.Update(update.first, update.second) } }.toMap()
                val current = result.current.mapNotNull(byId::get)
                val failed = result.failed.mapNotNull { (id, error) -> byId[id]?.let { it to error } }.toMap()
            }
            for ((info, error) in checked.failed) Log.w(TAG, "Update check of ${info.title} failed: $error")
            // The weekly check tries again the next time the page opens if none was reached (most likely no
            // connection), or there were none to check yet (no dictionary has update links till Jitendex is imported)
            val reached = checked.failed.size < result.updatable
            foundUpdates.record(checked.found.keys + checked.current, checked.found, all = only == null && reached, now = System.currentTimeMillis())
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                if (!quiet) {
                    button.isEnabled = true
                    bar.visibility = View.GONE
                    val names = DictionarySettings(this)
                    status.text = if (result.updatable == 0) getString(R.string.updates_none_updatable) else listOfNotNull(
                        checked.found.takeIf { it.isNotEmpty() }?.let { getString(R.string.updates_available, it.entries.joinToString(", ") { (i, u) -> "${names.name(i.title)} → ${u.revision}" }) },
                        checked.current.takeIf { it.isNotEmpty() }?.let { getString(R.string.updates_up_to_date, it.joinToString(", ") { i -> names.name(i.title) }) },
                    ).joinToString("\n")
                    status.visibility = if (status.text.isEmpty()) View.GONE else View.VISIBLE
                    error.text = checked.failed.entries.joinToString("\n") { (i, e) -> getString(R.string.updates_failed, "${names.name(i.title)}: $e") }
                    error.visibility = if (checked.failed.isEmpty()) View.GONE else View.VISIBLE
                }
                showDictionaries()
                if (page == null) showHome(check = false)
                if (!quiet && checked.found.isNotEmpty()) confirmUpdate(checked.found.keys.toList())
            }
        }
    }

    /**
     * Asks which of [list]'s updates to install, all ticked to start (and says so on mobile data),
     * then updates the ones ticked.
     */
    private fun confirmUpdate(list: List<DictionaryInfo>) {
        val pending = foundUpdates.pending(list)
        val offered = list.filter { it.id in pending && it.id !in DictionaryImports.updating }
        if (offered.isEmpty()) return
        val settings = DictionarySettings(this)
        val metered = getSystemService(android.net.ConnectivityManager::class.java)?.isActiveNetworkMetered == true
        val pad = (20 * resources.displayMetrics.density).toInt()
        val ticked = LinkedHashSet(offered)
        var dialog: AlertDialog? = null
        val form = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, pad / 2, pad, 0)
            addView(TextView(this@MainActivity).apply {
                setText(R.string.updates_confirm)
                setPadding(0, 0, 0, pad / 2)
            })
            for (info in offered) {
                addView(CheckBox(this@MainActivity).apply {
                    text = getString(R.string.updates_confirm_line, settings.name(info.title), info.revision, pending.getValue(info.id).revision)
                    isChecked = true
                    setOnCheckedChangeListener { _, checked ->
                        if (checked) ticked += info else ticked -= info
                        dialog?.getButton(AlertDialog.BUTTON_POSITIVE)?.isEnabled = ticked.isNotEmpty()
                    }
                })
            }
            if (metered) {
                addView(TextView(this@MainActivity).apply {
                    setText(R.string.updates_metered)
                    setPadding(0, pad / 2, 0, 0)
                })
            }
        }
        dialog = AlertDialog.Builder(this)
            .setTitle(R.string.updates_confirm_title)
            .setView(ScrollView(this).apply { addView(form) })
            .setPositiveButton(R.string.updates_update) { _, _ -> updateDictionaries(offered.filter { it in ticked }) }
            .setNegativeButton(R.string.updates_later, null)
            .show()
    }

    /**
     * Downloads each new version and imports it in place of the old one, among the imports
     * ([DictionaryImports]), which show how far each is; one that fails doesn't stop the others.
     * Settings that name the old one by its title (an update can change it: Jitendex and JMdict
     * have their date in it) then name the new one.
     */
    private fun updateDictionaries(list: List<DictionaryInfo>) {
        val pending = foundUpdates.pending(list)
        val names = DictionarySettings(this)
        // What the check said is no longer so
        findViewById<View>(R.id.update_check).visibility = View.GONE
        for (old in list) {
            val update = pending[old.id] ?: continue
            DictionaryImports.update(this, names.name(old.title), old.id) { progress ->
                val zip = File(cacheDir, "update.zip")
                try {
                    DictionaryDownload.download(update.downloadUrl, zip) { bytes, total ->
                        progress(
                            if (total > 0) RustDictionaries.Progress(getString(R.string.updates_downloading_of, fileSize(bytes), fileSize(total)), bytes, total)
                            else RustDictionaries.Progress(getString(R.string.updates_downloading, fileSize(bytes))),
                        )
                    }
                    dictionaries.replace(old.id, zip, progress).also {
                        renameDictionary(old.title, it.title)
                        foundUpdates.remove(old.id)
                    }
                } finally {
                    zip.delete()
                }
            }
        }
        // Without those being updated in the banner
        showDictionaries()
        findViewById<ScrollView>(Page.DICTIONARIES.view).smoothScrollTo(0, 0)
    }

    /**
     * Settings that name dictionary [old] name [new], in every profile: sorting, grouping, the
     * part of speech switch, and the card format's per-dictionary markers.
     */
    private fun renameDictionary(old: String, new: String) {
        if (old == new) return
        val markers = listOf("single-glossary-", "single-frequency-number-").associate { "{$it${RustSetup.kebabCase(old)}}" to "{$it${RustSetup.kebabCase(new)}}" }
        for (profile in Profiles(this).list()) {
            DictionarySettings(this, profile.id).rename(old, new)
            val anki = AnkiSettings(this, profile.id)
            val format = anki.cardFormat
            val fields = format.fields.mapValuesTo(LinkedHashMap()) { (_, value) -> markers.entries.fold(value) { v, (from, to) -> v.replace(from, to) } }
            if (fields != format.fields) anki.cardFormat = format.copy(fields = fields)
        }
    }

    /**
     * A dictionary's details, as Yomitan's: its switches (prefix wildcards, part of speech
     * filtering, deinflections), what its index.json and file say about it, and its updates.
     */
    private fun showDictionaryDetails(info: DictionaryInfo) {
        background.execute {
            val facts = dictionaries.facts(info.id)
            val summary = dictionaries.summary(info.id)
            runOnUiThread { if (!isDestroyed) showDictionaryDetails(info, facts, summary) }
        }
    }

    private fun showDictionaryDetails(info: DictionaryInfo, facts: DictionaryFacts?, summary: String?) {
        val settings = DictionarySettings(this)
        val pad = (20 * resources.displayMetrics.density).toInt()
        val indexUrl = RustSetup.updateIndexUrl(summary)
        val index = summary?.let { runCatching { org.json.JSONObject(it) }.getOrNull() }
        fun hint(text: String) = TextView(this).apply {
            this.text = text
            alpha = 0.7f
            setPadding(0, 0, 0, pad / 2)
        }
        fun switch(label: Int, on: Boolean, enabled: Boolean = true, onChange: (Boolean) -> Unit = {}) = CheckBox(this).apply {
            setText(label)
            isChecked = on
            isEnabled = enabled
            setOnCheckedChangeListener { _, checked -> onChange(checked) }
        }
        val problem = dictionaryProblems[info.id]
        val form = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, pad / 2, pad, 0)
            if (problem != null) addView(TextView(this@MainActivity).apply {
                setPadding(0, 0, 0, pad / 2)
                text = problemLine(problem)
            })
            addView(TextView(this@MainActivity).apply {
                setPadding(0, 0, 0, pad / 2)
                text = indexUrl?.let { getString(R.string.dictionary_settings_updates, android.net.Uri.parse(it).host) }
                    ?: getString(R.string.dictionary_settings_no_updates)
            })
            // Every dictionary has them in Hiroi, so it's not a switch
            addView(switch(R.string.dictionary_prefix_wildcards, on = true, enabled = false))
            addView(hint(getString(R.string.dictionary_prefix_wildcards_hint)))
            if (info.terms > 0) {
                addView(switch(R.string.dictionary_parts_of_speech, info.title !in settings.partsOfSpeechFilterOff) { on ->
                    settings.partsOfSpeechFilterOff = if (on) settings.partsOfSpeechFilterOff - info.title else settings.partsOfSpeechFilterOff + info.title
                })
                addView(hint(getString(R.string.dictionary_parts_of_speech_hint)))
                addView(switch(R.string.dictionary_deinflections, info.title !in settings.deinflectionsOff) { on ->
                    settings.deinflectionsOff = if (on) settings.deinflectionsOff - info.title else settings.deinflectionsOff + info.title
                })
                val forms = when (val n = info.forms) {
                    null -> getString(R.string.dictionary_deinflections_unknown)
                    0 -> getString(R.string.dictionary_deinflections_none)
                    else -> getString(R.string.dictionary_deinflections_count, n)
                }
                addView(hint(getString(R.string.dictionary_deinflections_hint) + " " + forms))
                addView(Button(this@MainActivity).apply {
                    fun show() {
                        val mode = settings.definitionsCollapsible[info.title] ?: DictionarySettings.NOT_COLLAPSIBLE
                        text = getString(R.string.dictionary_collapsible, getString(collapsibleLabels.getValue(mode)))
                    }
                    show()
                    setOnClickListener {
                        val modes = DictionarySettings.COLLAPSIBLE
                        val mode = settings.definitionsCollapsible[info.title] ?: DictionarySettings.NOT_COLLAPSIBLE
                        AlertDialog.Builder(this@MainActivity)
                            .setTitle(R.string.dictionary_collapsible_title)
                            .setSingleChoiceItems(modes.map { getString(collapsibleLabels.getValue(it)) }.toTypedArray(), modes.indexOf(mode)) { dialog, which ->
                                settings.setCollapsible(info.title, modes[which])
                                show()
                                dialog.dismiss()
                            }
                            .show()
                    }
                })
                addView(hint(getString(R.string.dictionary_collapsible_hint)))
                addView(Button(this@MainActivity).apply {
                    fun show() {
                        text = getString(R.string.dictionary_headword_mark, getString(headwordMarkLabels.getValue(settings.headwordMark(info.title))))
                    }
                    show()
                    setOnClickListener {
                        val marks = HeadwordMark.entries
                        val detected = HeadwordMark.detect(info.title)
                        val labels = marks.map { mark ->
                            val label = getString(headwordMarkAbout.getValue(mark))
                            if (mark == detected) getString(R.string.dictionary_kind_detected, label) else label
                        }
                        AlertDialog.Builder(this@MainActivity)
                            .setTitle(R.string.dictionary_headword_mark_title)
                            .setSingleChoiceItems(labels.toTypedArray(), marks.indexOf(settings.headwordMark(info.title))) { dialog, which ->
                                settings.setHeadwordMark(info.title, marks[which])
                                show()
                                dialog.dismiss()
                            }
                            .show()
                    }
                })
                addView(hint(getString(R.string.dictionary_headword_mark_hint)))
            }
            addView(View(this@MainActivity).apply { setBackgroundColor(0x33888888) }, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 1).apply { setMargins(0, pad / 4, 0, pad / 2) })
            addView(TextView(this@MainActivity).apply {
                setTextIsSelectable(true)
                autoLinkMask = android.text.util.Linkify.WEB_URLS
                text = dictionaryDetails(info, facts, index).joinToString("\n") { (label, value) -> getString(R.string.dictionary_detail, getString(label), value) }
            })
        }
        val update = foundUpdates.pending(listOf(info))[info.id]
        AlertDialog.Builder(this)
            .setTitle(listOf(settings.name(info.title), info.revision).filter { it.isNotEmpty() }.joinToString(" "))
            .setView(ScrollView(this).apply { addView(form) })
            .apply {
                when {
                    update != null -> setPositiveButton(getString(R.string.dictionary_update_to, update.revision)) { _, _ -> confirmUpdate(listOf(info)) }
                    indexUrl != null -> setNeutralButton(R.string.updates_check) { _, _ -> checkForUpdates(info) }
                }
                // What it says to do about it, when it can't be used: delete it, then import it again
                if (problem != null && update == null) setPositiveButton(R.string.dictionary_delete) { _, _ -> confirmDelete(info) }
            }
            .setNegativeButton(R.string.done, null)
            .show()
    }

    /** The rows of Yomitan's dictionary details that [info] has, label and value: those of its index.json, then its counts. */
    private fun dictionaryDetails(info: DictionaryInfo, facts: DictionaryFacts?, index: org.json.JSONObject?): List<Pair<Int, String>> {
        val rows = ArrayList<Pair<Int, String>>()
        for ((label, key) in listOf(
            R.string.detail_author to "author", R.string.detail_url to "url", R.string.detail_description to "description",
            R.string.detail_attribution to "attribution", R.string.detail_source_language to "sourceLanguage", R.string.detail_target_language to "targetLanguage",
        )) {
            index?.optString(key)?.takeIf { it.isNotBlank() }?.let { rows += label to it }
        }
        val kanjiMeta = facts?.kanjiMeta
        for ((label, count) in listOf(
            R.string.detail_terms to info.terms,
            R.string.detail_term_meta to (if (kanjiMeta != null) info.meta - kanjiMeta else info.meta),
            R.string.detail_kanji to info.kanji,
            R.string.detail_kanji_meta to (kanjiMeta ?: 0),
            R.string.detail_tags to (facts?.tags ?: 0),
            R.string.detail_media to info.images,
        )) {
            if (count > 0) rows += label to count.toString()
        }
        info.frequencyMode?.let { rows += R.string.detail_frequency_mode to it }
        // Hiroi lists a dictionary once its import finished, and can search any with a wildcard first
        rows += R.string.detail_prefix_wildcards to "true"
        rows += R.string.detail_import_success to "true"
        return rows
    }

    private fun confirmDelete(info: DictionaryInfo) {
        AlertDialog.Builder(this)
            .setMessage(getString(R.string.dictionary_delete_confirm, DictionarySettings(this).name(info.title)))
            .setPositiveButton(R.string.dictionary_delete) { _, _ ->
                background.execute {
                    dictionaries.delete(info.id)
                    runOnUiThread { if (!isDestroyed) showDictionaries() }
                }
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /** Asks the system rather than checking for a running service, which binds a moment after the app starts. */
    private fun accessibilityServiceEnabled(): Boolean {
        val enabled = Settings.Secure.getString(contentResolver, Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES).orEmpty()
        val component = ComponentName(this, HiroiAccessibilityService::class.java)
        return enabled.split(':').any { ComponentName.unflattenFromString(it) == component }
    }

    /** Whether the service was on before: it's off now though it wasn't, if the phone stopped Hiroi */
    private fun serviceWasOn() = getSharedPreferences(HiroiAccessibilityService.PREFS, MODE_PRIVATE).getBoolean(HiroiAccessibilityService.KEY_WAS_ON, false)

    /**
     * Whether Android lets Hiroi run in the background: no battery optimisation for it, and not
     * restricted. Phones' own savers (realme's "Allow background activity") can't be asked.
     */
    private fun runsInBackground(): Boolean =
        getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(packageName) &&
            !getSystemService(ActivityManager::class.java).isBackgroundRestricted

    private fun setStatus(id: Int, enabled: Boolean) {
        findViewById<TextView>(id).setText(if (enabled) R.string.status_on else R.string.status_off)
    }

    /** Settings pages other screens open */
    object Pages {
        /** Translation's settings (from the Translate page) */
        fun translation(context: Context): Intent = Intent(context, MainActivity::class.java).putExtra(EXTRA_PAGE, Page.TRANSLATION.name)
    }

    /** A picture or an animation in Help (res/raw, WebP), under its section's line [after], or above them all if -1 */
    private class HelpPicture(val raw: Int, val description: Int, val after: Int = -1)

    /**
     * A part of Help: its title, and its lines, one thing a line, what's before the first ": " in
     * bold, with [pictures] among them; or, instead of lines, the views [content] (Try it).
     */
    private class HelpSection(val title: Int, val text: Int = 0, val pictures: List<HelpPicture> = emptyList(), val content: View? = null)

    /**
     * Try it's sentences and picture, from the layout. [showHelp] moves them into their section,
     * which is no longer in the activity's views once Help is shown again.
     */
    private val helpTry by lazy { findViewById<View>(R.id.help_try) }

    /** Whether [showHelp] opens Try it, scrolled to, instead of the first section (step 5 on the home screen) */
    private var openHelpTry = false

    /** Help's sections, each opened and closed by a tap on its title: the first open, or Try it after [openHelpTry] */
    private fun showHelp() {
        val sections = listOf(
            HelpSection(R.string.help_open, R.string.help_open_text, listOf(HelpPicture(R.raw.help_open, R.string.help_picture_open))),
            HelpSection(R.string.help_words, R.string.help_words_text, listOf(
                HelpPicture(R.raw.help_tap, R.string.help_picture_tap, after = 0),
                HelpPicture(R.raw.help_slide, R.string.help_picture_slide, after = 1),
            )),
            HelpSection(R.string.help_boxes, R.string.help_boxes_text, listOf(
                HelpPicture(R.raw.help_hold, R.string.help_picture_hold, after = 0),
                HelpPicture(R.raw.help_join, R.string.help_picture_join, after = 1),
                HelpPicture(R.raw.help_area, R.string.help_picture_area, after = 3),
            )),
            HelpSection(R.string.help_round, R.string.help_round_text, listOf(HelpPicture(R.raw.help_round, R.string.help_picture_round))),
            HelpSection(R.string.help_kept, R.string.help_kept_text),
            HelpSection(R.string.help_panel, R.string.help_panel_text, listOf(HelpPicture(R.raw.help_panel, R.string.help_picture_panel))),
            HelpSection(R.string.help_saved, R.string.help_saved_text),
            HelpSection(R.string.page_try, content = helpTry),
        )
        val openTry = openHelpTry
        openHelpTry = false
        val density = resources.displayMetrics.density
        val container = findViewById<LinearLayout>(R.id.help_sections)
        container.removeAllViews()
        var scrollTo: View? = null
        for ((i, section) in sections.withIndex()) {
            val open = if (openTry) section.content == helpTry else i == 0
            // A line each, apart, so where one ends shows
            val body = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(0, 0, 0, (12 * density).toInt())
                fun addPictures(after: Int) {
                    for (picture in section.pictures) if (picture.after == after) addView(helpPicture(picture))
                }
                addPictures(-1)
                if (section.text != 0) for ((n, line) in getString(section.text).split('\n').withIndex()) {
                    addView(TextView(this@MainActivity).apply {
                        text = SpannableString(line).apply {
                            val bold = line.indexOf(": ")
                            if (bold > 0) setSpan(StyleSpan(Typeface.BOLD), 0, bold, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                        }
                        setPadding(0, 0, 0, (8 * density).toInt())
                    })
                    addPictures(n)
                }
                section.content?.let { content ->
                    // From the layout, or from this section's body before, if Help was shown already
                    (content.parent as? ViewGroup)?.removeView(content)
                    addView(content)
                }
                visibility = if (open) View.VISIBLE else View.GONE
            }
            val arrow = TextView(this).apply {
                text = if (open) "▾" else "▸"
                textSize = 18f
                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            }
            val header = LinearLayout(this).apply {
                gravity = Gravity.CENTER_VERTICAL
                setPadding(0, (12 * density).toInt(), 0, (12 * density).toInt())
                background = obtainStyledAttributes(intArrayOf(android.R.attr.selectableItemBackground)).run {
                    getDrawable(0).also { recycle() }
                }
                addView(TextView(this@MainActivity).apply {
                    setText(section.title)
                    setTextAppearance(android.R.style.TextAppearance_DeviceDefault_Medium)
                }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
                addView(arrow)
                setOnClickListener {
                    val opening = body.visibility != View.VISIBLE
                    body.visibility = if (opening) View.VISIBLE else View.GONE
                    arrow.text = if (opening) "▾" else "▸"
                    playHelpAnimations(body, opening)
                }
            }
            container.addView(header)
            container.addView(body)
            playHelpAnimations(body, open)
            if (open && openTry) scrollTo = header
        }
        scrollTo?.let { header -> header.post { findViewById<ScrollView>(Page.USAGE.view).scrollTo(0, container.top + header.top) } }
    }

    /**
     * One of Help's pictures, as wide as the page at most and framed, so a screenshot stands apart
     * from the page. An animation plays while its section is open, unless Android's animations are
     * off; a tap stops or starts it.
     */
    private fun helpPicture(picture: HelpPicture): View {
        val density = resources.displayMetrics.density
        val drawable = ImageDecoder.decodeDrawable(ImageDecoder.createSource(resources, picture.raw))
        val image = ImageView(this).apply {
            setImageDrawable(drawable)
            adjustViewBounds = true
            scaleType = ImageView.ScaleType.FIT_CENTER
            contentDescription = getString(picture.description)
            maxHeight = (HELP_PICTURE_MAX_HEIGHT_DP * density).toInt()
            background = GradientDrawable().apply {
                cornerRadius = 12 * density
                setStroke((1 * density).toInt(), (themeColor(android.R.attr.textColorPrimary) and 0xFFFFFF) or (0x33 shl 24))
            }
            clipToOutline = true
            val inset = (1 * density).toInt()
            setPadding(inset, inset, inset, inset)
            if (drawable is AnimatedImageDrawable) {
                drawable.repeatCount = AnimatedImageDrawable.REPEAT_INFINITE
                tag = drawable
                setOnClickListener { if (drawable.isRunning) drawable.stop() else drawable.start() }
            }
        }
        return FrameLayout(this).apply {
            setPadding(0, (4 * density).toInt(), 0, (12 * density).toInt())
            addView(image, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.CENTER_HORIZONTAL))
        }
    }

    /** Starts the animations among a section's pictures as it opens (if Android's animations are on), and stops them as it closes */
    private fun playHelpAnimations(body: ViewGroup, open: Boolean) {
        for (i in 0 until body.childCount) {
            val animation = (body.getChildAt(i) as? ViewGroup)?.getChildAt(0)?.tag as? AnimatedImageDrawable ?: continue
            if (!open) animation.stop() else if (ValueAnimator.areAnimatorsEnabled()) animation.start()
        }
    }

    private companion object {
        /** The sentence scan extents to choose from */
        val SENTENCE_EXTENTS = 0..1000

        const val TAG = "HiroiImport"
        const val EXTRA_PAGE = "page"

        /** [EXTRA_PAGE] for Help opened at Try it */
        const val PAGE_TRY = "try"

        /** How many of the markers a field's name suggests are under it */
        private const val MAX_SUGGESTED_MARKERS = 5

        /** How long after a field's last change its preview is filled in again */
        private const val PREVIEW_DELAY_MS = 600L

        /** How tall Help's pictures are at most, so a phone's screen fits beside its text */
        const val HELP_PICTURE_MAX_HEIGHT_DP = 480

        /** The opacity of the home screen's cards: the text colour, faint */
        const val CARD_ALPHA = 0x14
        const val KEY_PAGE = "page"
        const val KEY_BACK = "back"
        const val REQUEST_IMPORT = 1
        const val REQUEST_YOMITAN_SETTINGS = 2
        const val REQUEST_EXPORT_COLLECTION = 3
        const val REQUEST_IMPORT_COLLECTION = 4
        const val REQUEST_IMPORT_SETTINGS = 6
        const val REQUEST_ANKIDROID = 7
        const val REQUEST_LOCAL_AUDIO = 8

        const val CHANGELOG_ASSET = "CHANGELOG.md"

        /** The version What's new was last opened in ([seenVersion]), kept apart from the settings and their backup */
        const val CHANGELOG_PREFS = "changelog"
        const val KEY_SEEN_VERSION = "seen"

        /** Everything done to the dictionaries, one at a time, imports too */
        val background = DictionaryImports.worker

        /** Update checks, apart from [background], so waiting on the network doesn't hold up the rest */
        val updateChecks = Executors.newSingleThreadExecutor()

        /** Asking Anki for the cards' deck's duplicates, apart from [background], so a slow Anki doesn't hold up imports */
        private val ankiChecks = Executors.newSingleThreadExecutor()

        /** Long enough to read a deck of thousands of notes */
        const val DUPLICATES_TIMEOUT_MS = 30_000

        /** The duplicates the home screen's warning names; the list has all of them */
        const val DUPLICATES_NAMED = 5

        const val DUPLICATES_PREFS = "deck_duplicates"
        const val KEY_HIDDEN_DUPLICATES = "hidden_"

        /** For Firefox's translation models, apart from imports (which can take minutes) */
        private val translationWorker = Executors.newSingleThreadExecutor()
    }

    /** Settings pages differ between vendors, so try each intent until one opens. */
    private fun open(vararg intents: Intent) {
        for (intent in intents) {
            try {
                startActivity(intent)
                return
            } catch (_: ActivityNotFoundException) {
            } catch (_: SecurityException) {
                // A phone's Settings page that isn't exported
            }
        }
    }
}
