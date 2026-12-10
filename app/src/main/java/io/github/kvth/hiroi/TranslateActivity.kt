package io.github.kvth.hiroi

import android.app.Activity
import android.app.AlertDialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.InputType
import android.text.TextUtils
import android.text.TextWatcher
import android.util.Log
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import io.github.kvth.hiroi.audio.AudioPlayer
import io.github.kvth.hiroi.audio.AudioSettings
import io.github.kvth.hiroi.saved.Snapshot
import io.github.kvth.hiroi.settings.ActiveProfile
import io.github.kvth.hiroi.settings.activeProfile
import io.github.kvth.hiroi.translation.TargetLanguage
import io.github.kvth.hiroi.translation.TranslateDirection
import io.github.kvth.hiroi.translation.TranslationHistory
import io.github.kvth.hiroi.translation.TranslationServices
import io.github.kvth.hiroi.translation.TranslationSettings
import io.github.kvth.hiroi.translation.Translations
import java.util.concurrent.Executors
import kotlin.math.roundToInt

/**
 * Translate, as DeepL's app does: text typed, pasted, selected in another app ("Hiroi translate"
 * in its selection menu, which can also put the translation in its place), shared, or sent with
 * Android's Translate, between Japanese and one other language, either way as the text tells
 * ([TranslateDirection]), translated once typing pauses. With the services in their order, or
 * each one's translation at once. Japanese can be heard and its words looked up (on the search
 * page, with furigana). A picture opens in the overlay, read with OCR and translated over each
 * box as the screen is. What was translated is kept to go back to ([TranslationHistory]).
 */
class TranslateActivity : Activity() {
    private lateinit var input: EditText
    private lateinit var direction: Button
    private lateinit var swap: Button
    private lateinit var listen: Button
    private lateinit var lookUp: Button
    private lateinit var compare: CheckBox
    private lateinit var results: LinearLayout
    private lateinit var historyView: LinearLayout
    private lateinit var scroll: ScrollView

    private val main = Handler(Looper.getMainLooper())
    private val worker = Executors.newFixedThreadPool(3)
    private val dp by lazy { resources.displayMetrics.density }
    private val translateSoon = Runnable { translate() }
    private val player by lazy { AudioPlayer(this) }
    private val history by lazy { io.github.kvth.hiroi.settings.TranslationHistory(this) }
    private val secondary by lazy { themeColor(android.R.attr.textColorSecondary) }

    /** Tells a translation's answer from an older one's */
    private var generation = 0

    /** While Hiroi puts text in the box itself, which isn't typing */
    private var settingText = false

    /** The text this visit put in the history last, which typing on from (or back to) replaces */
    private var remembered: String? = null

    /** The first translation shown, which ⇄ turns around */
    private var firstTranslation: String? = null

    /** Another app's selection that can be replaced by its translation (PROCESS_TEXT, not read-only) */
    private var replaceable = false

    /** The profile in use when the page was opened, for as long as it's open */
    private lateinit var profile: ActiveProfile.Use

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        profile = ActiveProfile.use(activeProfile())
        setTitle(R.string.translate_title)
        val pad = (16 * dp).toInt()

        direction = small("") { chooseLanguage() }.apply { isAllCaps = false }
        swap = small("⇄") { swapAround() }.apply {
            contentDescription = getString(R.string.translate_swap)
            tooltipText = contentDescription
        }
        val settingsButton = small("⚙") {
            startActivity(MainActivity.Pages.translation(this))
        }.apply {
            contentDescription = getString(R.string.translation_title)
            tooltipText = contentDescription
        }
        val languageRow = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(direction, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            addView(swap)
            addView(settingsButton)
        }

        input = EditText(this).apply {
            setHint(R.string.translate_hint)
            textSize = 20f
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
            minLines = 3
            maxLines = 10
            gravity = Gravity.TOP or Gravity.START
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
                override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
                override fun afterTextChanged(s: Editable?) {
                    showDirection()
                    if (settingText) return
                    // Translated once typing pauses (and the IME has committed its conversion)
                    main.removeCallbacks(translateSoon)
                    main.postDelayed(translateSoon, TRANSLATE_DELAY_MS)
                }
            })
        }

        listen = small("🔊") { speak(input.text.toString().trim()) }.apply {
            contentDescription = getString(R.string.translate_listen)
            tooltipText = contentDescription
        }
        lookUp = small("📖") { startActivity(SearchActivity.intent(this, input.text.toString().trim())) }.apply {
            contentDescription = getString(R.string.translate_look_up)
            tooltipText = contentDescription
        }
        val actions = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(small(getString(R.string.translate_paste)) { paste() })
            addView(small(getString(R.string.translate_picture)) { pickPicture() })
            addView(View(this@TranslateActivity), LinearLayout.LayoutParams(0, 0, 1f))
            addView(listen)
            addView(lookUp)
            addView(small("✕") { setInput("") }.apply {
                contentDescription = getString(R.string.search_clear)
                tooltipText = contentDescription
            })
        }

        compare = CheckBox(this).apply {
            setText(R.string.translate_compare)
            setOnCheckedChangeListener { _, checked ->
                if (TranslationSettings(this@TranslateActivity).compare == checked) return@setOnCheckedChangeListener
                TranslationSettings(this@TranslateActivity).compare = checked
                translate()
            }
        }

        results = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        historyView = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }

        scroll = ScrollView(this).apply {
            isFillViewport = true
            addView(LinearLayout(this@TranslateActivity).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(pad, pad / 2, pad, pad)
                addView(languageRow, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
                addView(input, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
                addView(actions, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
                addView(compare, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
                addView(results, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
                addView(historyView, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            })
        }
        // The insets become the frame's padding, so the content keeps its own.
        setContentView(FrameLayout(this).apply {
            fitsSystemWindows = true
            addView(scroll, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        })
        showDirection()
        if (!takeIntent(intent)) {
            translate()
            input.requestFocus()
            window.setSoftInputMode(android.view.WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE)
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        takeIntent(intent)
    }

    override fun onResume() {
        super.onResume()
        profile.resume()
        // The services may have changed in the settings meanwhile
        showCompare()
    }

    override fun onStop() {
        // Hidden: settings read meanwhile aren't this screen's
        profile.release()
        super.onStop()
    }

    override fun onDestroy() {
        main.removeCallbacks(translateSoon)
        worker.shutdownNow()
        player.release()
        profile.release()
        super.onDestroy()
    }

    /**
     * Text or a picture from another app: selected (PROCESS_TEXT), sent with Android's Translate,
     * shared, or handed over by Hiroi itself (the overlay's translation). False if there's none.
     */
    private fun takeIntent(intent: Intent): Boolean {
        replaceable = false
        val text = when (intent.action) {
            Intent.ACTION_PROCESS_TEXT -> {
                replaceable = !intent.getBooleanExtra(Intent.EXTRA_PROCESS_TEXT_READONLY, false)
                intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)
            }
            Intent.ACTION_SEND -> {
                @Suppress("DEPRECATION")
                val picture = intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM)
                if (picture != null && intent.type?.startsWith("image/") == true) {
                    openPicture(picture)
                    return true
                }
                intent.getCharSequenceExtra(Intent.EXTRA_TEXT)
            }
            else -> intent.getCharSequenceExtra(Intent.EXTRA_TEXT)
        }?.toString()?.trim()
        if (text.isNullOrEmpty()) return false
        setInput(text)
        hideKeyboard()
        return true
    }

    /** Puts [text] in the box, not typed, and translates it right away */
    private fun setInput(text: String) {
        settingText = true
        input.setText(text)
        input.setSelection(input.text.length)
        settingText = false
        remembered = null
        translate()
    }

    /** "日本語 → English" as the text goes, and the buttons for Japanese typed */
    private fun showDirection() {
        val text = input.text.toString().trim()
        val other = TranslationSettings(this).pageLanguage
        val source = TranslateDirection.sourceOf(text, other)
        val names = listOf(source, if (source == TargetLanguage.JAPANESE) other else TargetLanguage.JAPANESE).map(::languageName)
        direction.text = getString(R.string.translate_direction, names[0], names[1])
        direction.contentDescription = getString(R.string.translate_direction_description, names[0], names[1])
        val japanese = text.isNotEmpty() && source == TargetLanguage.JAPANESE
        listen.visibility = if (japanese) View.VISIBLE else View.GONE
        lookUp.visibility = if (japanese) View.VISIBLE else View.GONE
    }

    private fun languageName(code: String) = if (code == TargetLanguage.JAPANESE) getString(R.string.translate_japanese) else TargetLanguage.of(code).name

    /** The language Japanese is translated into and from here */
    private fun chooseLanguage() {
        val settings = TranslationSettings(this)
        val languages = TargetLanguage.ALL
        AlertDialog.Builder(this)
            .setTitle(R.string.translate_language)
            .setSingleChoiceItems(languages.map { it.name }.toTypedArray(), languages.indexOfFirst { it.code == settings.pageLanguage }) { dialog, which ->
                settings.pageLanguage = languages[which].code
                dialog.dismiss()
                showDirection()
                translate()
            }
            .show()
    }

    /** The translation in the box, to translate it back: the other way round */
    private fun swapAround() {
        val translation = firstTranslation ?: return
        setInput(translation)
    }

    private fun showCompare() {
        val settings = TranslationSettings(this)
        compare.visibility = if (settings.services.filter { it.inPlace }.distinct().size > 1) View.VISIBLE else View.GONE
        compare.isChecked = settings.compare
    }

    /**
     * Translates the box's text: with the services in their order (the first that has a
     * translation), or with each of them at once. Nothing typed shows the history.
     */
    private fun translate() {
        main.removeCallbacks(translateSoon)
        val generation = ++generation
        val text = input.text.toString().trim()
        results.removeAllViews()
        firstTranslation = null
        swap.isEnabled = false
        if (text.isEmpty()) return showHistory()
        historyView.removeAllViews()
        val settings = TranslationSettings(this)
        val other = settings.pageLanguage
        val source = TranslateDirection.sourceOf(text, other)
        val target = if (source == TargetLanguage.JAPANESE) other else TargetLanguage.JAPANESE
        val services = settings.services.filter { it.inPlace }.distinct()
        if (services.isEmpty()) {
            results.addView(TextView(this).apply {
                setText(R.string.translation_no_services)
                setPadding(0, (12 * dp).toInt(), 0, 0)
            })
            return
        }
        // Each service on its own, or all of them in their order as one
        val asked = if (settings.compare && services.size > 1) services.map { listOf(it) } else listOf(services)
        asked.forEachIndexed { i, list ->
            val block = ResultBlock(if (asked.size > 1) TranslationServices.label(this, list.single(), withDetail = false) else null)
            results.addView(block.view, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            fun run() {
                block.working(getString(R.string.translation_translating))
                worker.execute {
                    val result = runCatching {
                        Translations(this).translate(text, list, target, source) {
                            runOnUiThread { if (generation == this.generation) block.working(getString(R.string.translation_downloading)) }
                        }
                    }
                    runOnUiThread {
                        if (generation != this.generation || isDestroyed) return@runOnUiThread
                        result.fold(
                            { translated ->
                                block.show(translated.text, getString(R.string.translate_by, TranslationServices.label(this, translated.service, withDetail = false)), target)
                                if (i == 0 || firstTranslation == null) {
                                    firstTranslation = translated.text
                                    swap.isEnabled = true
                                    remember(TranslationHistory.Entry(text, translated.text, source, target))
                                }
                            },
                            { error -> block.failed(error.message ?: error.javaClass.simpleName) { run() } },
                        )
                    }
                }
            }
            run()
        }
    }

    /** [entry] first in the history; typed on from the last one this visit kept (or back to it), it takes its place */
    private fun remember(entry: TranslationHistory.Entry) {
        val last = remembered
        val typedOn = last != null && (entry.text.startsWith(last) || last.startsWith(entry.text))
        history.add(entry, replacing = last.takeIf { typedOn })
        remembered = entry.text
    }

    /** A translation in the results: which service it's from, the text, and what can be done with it */
    private inner class ResultBlock(private val service: String?) {
        private val header = TextView(this@TranslateActivity).apply {
            textSize = 13f
            setTextColor(secondary)
        }
        private val body = TextView(this@TranslateActivity).apply {
            textSize = 20f
            setTextIsSelectable(true)
            setPadding(0, (2 * dp).toInt(), 0, 0)
        }
        private val buttons = LinearLayout(this@TranslateActivity).apply { gravity = Gravity.CENTER_VERTICAL }
        val view = LinearLayout(this@TranslateActivity).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(0, (12 * dp).toInt(), 0, 0)
            addView(header)
            addView(body)
            addView(buttons)
        }

        fun working(message: String) {
            header.text = service ?: ""
            header.visibility = if (service == null) View.GONE else View.VISIBLE
            body.text = message
            body.setTextColor(secondary)
            body.setOnClickListener(null)
            buttons.removeAllViews()
        }

        /** [translation] into [target], [from] where it's from (a service, the history) */
        fun show(translation: String, from: String, target: String) {
            header.visibility = View.VISIBLE
            header.text = from
            body.text = translation
            body.setTextColor(themeColor(android.R.attr.textColorPrimary))
            buttons.removeAllViews()
            if (replaceable) buttons.addView(small(getString(R.string.translate_replace)) { replaceWith(translation) })
            buttons.addView(small(getString(R.string.translate_copy)) { copy(translation) })
            buttons.addView(small(getString(R.string.translate_share)) { share(translation) })
            if (target == TargetLanguage.JAPANESE) {
                buttons.addView(small("🔊") { speak(translation) }.apply { contentDescription = getString(R.string.translate_listen) })
                buttons.addView(small("📖") { startActivity(SearchActivity.intent(this@TranslateActivity, translation)) }.apply { contentDescription = getString(R.string.translate_look_up) })
            }
        }

        fun failed(message: String, retry: () -> Unit) {
            header.visibility = View.GONE
            body.text = getString(R.string.translation_failed, message)
            body.setTextColor(secondary)
            body.setOnClickListener { retry() }
            buttons.removeAllViews()
        }
    }

    /** What was translated here before, newest first: a tap shows it again (without asking a service), a long press forgets it */
    private fun showHistory() {
        historyView.removeAllViews()
        val entries = history.entries()
        if (entries.isEmpty()) {
            historyView.addView(TextView(this).apply {
                setText(R.string.translate_intro)
                textSize = 16f
                setPadding(0, (16 * dp).toInt(), 0, 0)
            })
            return
        }
        historyView.addView(LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, (16 * dp).toInt(), 0, 0)
            addView(TextView(this@TranslateActivity).apply {
                setText(R.string.translate_history)
                setTextAppearance(android.R.style.TextAppearance_DeviceDefault_Medium)
            }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            addView(small(getString(R.string.translate_history_clear)) {
                AlertDialog.Builder(this@TranslateActivity)
                    .setMessage(R.string.translate_history_clear_confirm)
                    .setPositiveButton(R.string.translate_history_clear) { _, _ ->
                        history.clear()
                        showHistory()
                    }
                    .setNegativeButton(android.R.string.cancel, null)
                    .show()
            })
        })
        for (entry in entries) {
            historyView.addView(LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(0, (8 * dp).toInt(), 0, (8 * dp).toInt())
                background = obtainStyledAttributes(intArrayOf(android.R.attr.selectableItemBackground)).run { getDrawable(0).also { recycle() } }
                addView(TextView(this@TranslateActivity).apply {
                    text = entry.text
                    textSize = 16f
                    maxLines = 2
                    ellipsize = TextUtils.TruncateAt.END
                })
                addView(TextView(this@TranslateActivity).apply {
                    text = entry.translation
                    setTextColor(secondary)
                    maxLines = 2
                    ellipsize = TextUtils.TruncateAt.END
                })
                setOnClickListener { showStored(entry) }
                setOnLongClickListener {
                    AlertDialog.Builder(this@TranslateActivity)
                        .setMessage(entry.text)
                        .setPositiveButton(R.string.translate_history_remove) { _, _ ->
                            history.remove(entry.text)
                            showHistory()
                        }
                        .setNegativeButton(android.R.string.cancel, null)
                        .show()
                    true
                }
            }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }
    }

    /** A translation from the history in the box and the results, as it was then */
    private fun showStored(entry: TranslationHistory.Entry) {
        main.removeCallbacks(translateSoon)
        generation++
        settingText = true
        input.setText(entry.text)
        input.setSelection(input.text.length)
        settingText = false
        remembered = entry.text
        historyView.removeAllViews()
        results.removeAllViews()
        val block = ResultBlock(null)
        results.addView(block.view, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        block.show(entry.translation, getString(R.string.translate_from_history), entry.target)
        firstTranslation = entry.translation
        swap.isEnabled = true
        history.add(entry)
        hideKeyboard()
    }

    private fun paste() {
        val text = getSystemService(ClipboardManager::class.java)?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(this)?.toString()?.trim()
        if (text.isNullOrEmpty()) {
            Toast.makeText(this, R.string.translate_nothing_copied, Toast.LENGTH_SHORT).show()
            return
        }
        setInput(text)
        hideKeyboard()
    }

    private fun copy(text: String) {
        getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText(getString(R.string.translate_title), text))
        // Android 13 on says so itself
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) Toast.makeText(this, R.string.copied, Toast.LENGTH_SHORT).show()
    }

    private fun share(text: String) {
        startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), null))
    }

    /** The other app's selection becomes [translation], and back to it */
    private fun replaceWith(translation: String) {
        setResult(RESULT_OK, Intent().putExtra(Intent.EXTRA_PROCESS_TEXT, translation))
        finish()
    }

    private fun speak(text: String) {
        if (text.isEmpty()) return
        player.speak(text, AudioSettings(this).volume) {
            runOnUiThread { Toast.makeText(this, R.string.audio_no_tts, Toast.LENGTH_LONG).show() }
        }
    }

    private fun pickPicture() {
        val pick = Intent(Intent.ACTION_GET_CONTENT).setType("image/*").addCategory(Intent.CATEGORY_OPENABLE)
        try {
            startActivityForResult(pick, REQUEST_PICTURE)
        } catch (e: android.content.ActivityNotFoundException) {
            Toast.makeText(this, R.string.translate_picture_failed, Toast.LENGTH_LONG).show()
        }
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == REQUEST_PICTURE && resultCode == RESULT_OK) data?.data?.let(::openPicture)
    }

    /**
     * [uri]'s picture in the overlay, fitted to the screen as a saved screen is: OCR reads it and
     * Translate draws each box's translation over it, as on a screen.
     */
    private fun openPicture(uri: Uri) {
        val screen = windowManager.currentWindowMetrics.bounds
        Toast.makeText(this, R.string.translate_picture_opening, Toast.LENGTH_SHORT).show()
        worker.execute {
            val fitted = runCatching {
                val picture = ImageDecoder.decodeBitmap(ImageDecoder.createSource(contentResolver, uri)) { decoder, info, _ ->
                    // Pixels OCR can read; no bigger than the screen shows it
                    decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                    val scale = minOf(screen.width().toFloat() / info.size.width, screen.height().toFloat() / info.size.height)
                    if (scale < 1f) decoder.setTargetSize((info.size.width * scale).roundToInt().coerceAtLeast(1), (info.size.height * scale).roundToInt().coerceAtLeast(1))
                }
                Snapshot(
                    blocks = emptyList(), screenshot = picture.copy(Bitmap.Config.ARGB_8888, false), width = picture.width, height = picture.height,
                    source = ScreenSource(), ignored = emptyList(), sourcePackage = null, appLabel = null, assistUrl = null,
                    via = CaptureStore.VIA_ACCESSIBILITY, ocrDone = false,
                ).fitted(screen.width(), screen.height())
            }
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                fitted.fold(
                    { snapshot ->
                        CaptureStore.showPicture(snapshot)
                        LookupActivity.translatePicture(this)
                    },
                    { error ->
                        Log.w(TAG, "Couldn't open the picture", error)
                        Toast.makeText(this, getString(R.string.translate_picture_unreadable, error.message ?: error.javaClass.simpleName), Toast.LENGTH_LONG).show()
                    },
                )
            }
        }
    }

    private fun small(text: String, onClick: () -> Unit) = Button(this, null, android.R.attr.borderlessButtonStyle).apply {
        this.text = text
        isAllCaps = false
        minWidth = 0
        minimumWidth = 0
        setOnClickListener { onClick() }
    }

    private fun hideKeyboard() {
        getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(input.windowToken, 0)
    }

    private fun themeColor(attr: Int): Int = obtainStyledAttributes(intArrayOf(attr)).run { getColor(0, Color.GRAY).also { recycle() } }

    companion object {
        private const val TAG = "HiroiTranslate"
        private const val REQUEST_PICTURE = 1

        /** Translated once typing pauses this long */
        private const val TRANSLATE_DELAY_MS = 800L

        /** The page with [text] to translate, if any */
        fun intent(context: Context, text: String? = null): Intent =
            Intent(context, TranslateActivity::class.java).apply { if (text != null) putExtra(Intent.EXTRA_TEXT, text) }
    }
}
