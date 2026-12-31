package io.github.kvth.hiroi

import android.animation.Animator
import android.animation.AnimatorSet
import android.animation.ObjectAnimator
import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.app.KeyguardManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Insets
import android.graphics.Paint
import android.graphics.PointF
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.LayerDrawable
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.text.InputType
import android.text.Selection
import android.text.Spannable
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.TextUtils
import android.text.format.DateUtils
import android.text.style.ForegroundColorSpan
import android.text.style.RelativeSizeSpan
import android.text.style.ReplacementSpan
import android.text.style.SuperscriptSpan
import android.util.Log
import android.view.GestureDetector
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.ViewConfiguration
import android.view.ViewOutlineProvider
import android.view.WindowInsets
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.PopupMenu
import android.widget.CheckBox
import android.widget.RadioButton
import android.widget.RadioGroup
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import io.github.kvth.hiroi.audio.MediaPause
import io.github.kvth.hiroi.dictionary.DictionarySettings
import io.github.kvth.hiroi.japanese.Japanese
import io.github.kvth.hiroi.anki.Furigana
import io.github.kvth.hiroi.marks.KnownWords
import io.github.kvth.hiroi.marks.MarkSettings
import io.github.kvth.hiroi.marks.MarkStyle
import io.github.kvth.hiroi.marks.MarkedTextView
import io.github.kvth.hiroi.marks.MarksActivity
import io.github.kvth.hiroi.ocr.ScreenOcr
import io.github.kvth.hiroi.saved.SavedScreens
import io.github.kvth.hiroi.saved.Snapshot
import io.github.kvth.hiroi.settings.ActiveProfile
import io.github.kvth.hiroi.settings.Profiles
import io.github.kvth.hiroi.settings.RecentApps
import io.github.kvth.hiroi.settings.copy
import io.github.kvth.hiroi.settings.profilePreferences
import io.github.kvth.hiroi.share.FileTransfer
import io.github.kvth.hiroi.share.ShareMenu
import io.github.kvth.hiroi.stats.RustHistory
import io.github.kvth.hiroi.translation.Lfm2Translation
import io.github.kvth.hiroi.translation.ScreenTranslation
import io.github.kvth.hiroi.translation.TranslationService
import io.github.kvth.hiroi.translation.TranslatedBoxes
import io.github.kvth.hiroi.translation.TranslationSettings
import io.github.kvth.hiroi.translation.TranslationStrip
import io.github.kvth.hiroi.translation.Translations
import java.io.File
import java.lang.ref.WeakReference
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * Transparent screen over the current app: tap a text box, then tap a word in it to look it up in
 * the imported dictionaries, or select text to copy it or send it to a dictionary app.
 */
class LookupActivity : Activity() {

    private lateinit var overlay: OverlayView
    private lateinit var panel: LinearLayout
    private lateinit var scroll: ScrollView
    private lateinit var textView: MarkedTextView
    private lateinit var editor: EditText // the panel's text being corrected, in its place
    private lateinit var alternatives: LinearLayout // what OCR thought a character beside the cursor might be, to put in its place
    private var editing = false
    private var hiddenForEdit: List<View> = emptyList() // what showed before, and shows again after
    private var editedAll: String? = null // all boxes' text as corrected, for translating and sharing it
    private lateinit var resultsScroll: ScrollView
    private lateinit var resultsList: LinearLayout

    // The panel is a sheet over the bottom of the screen ([placeSheet]): a box's icons in a row
    // that scrolls (Copy, Select all, Translate, Share, Correct, Join, Read again, Hide), the round
    // button at its right end; then the word looked up in short ([preview]), or, pulled up
    // ([sheetFull]), the box's text, its translation and the results. Done, while the text is corrected.
    private lateinit var actions: LinearLayout
    private lateinit var readAgainButton: ImageButton
    private lateinit var hideButton: ImageButton
    private var sheetFull = false // pulled up: stays so for the next word, until slid down
    private var sheetFullBeforeAll: Boolean? = null // what [sheetFull] was before all boxes' text pulled it up, for the next box
    private lateinit var preview: LinearLayout
    private lateinit var previewHead: TextView
    private var previewHeads: List<CharSequence> = emptyList() // the preview's line with less and less after the reading, the first that fits shown
    private var previewAnkiOpens = false // the preview's Anki icon opens the word's note, rather than adding a card
    private var previewCard: Pair<LookupOutcome.Found, () -> Unit>? = null // what Anki said of the results' first card button, shown again with the preview
    private lateinit var tabsButton: TextView // the results' tabs: the one chosen and how many results it has, tapped the others
    private var resultTabs: List<Pair<String, Int>> = emptyList() // each tab and its results, All ("") first; empty with none to choose
    private var selectedTab = ""
    private lateinit var previewSpeaker: TextView
    private var previewAudio: Pair<LookupOutcome.Found, String>? = null // how the results' first 🔊 is, shown again with the preview
    private lateinit var speakButton: ImageButton
    private var speaking: String? = null // the panel's text that's being read aloud ([toggleSpeech]), all of it or a part
    private lateinit var previewAnki: TextView
    private var liftAnimation: ValueAnimator? = null
    private var peekFade: Animator? = null // the sheet and the undo bar fading while a finger peeks at the screen
    private lateinit var buttons: LinearLayout
    private lateinit var rowBadge: OverlayBadge
    private lateinit var joinButton: ImageButton
    private lateinit var translateBoxButton: ImageButton
    private lateinit var boxActions: List<View>

    // Join: a tap on a box joins it onto the one in the panel, until Done ([setJoining]), as the line above the row says
    private var joining = false
    private lateinit var joinHint: TextView
    private var resultsShown: View? = null // what's under the panel's text, shown once joining is done ([showResults])

    // The round button's icons, in a tray it's the end of, out while no box is shown ([showTray])
    private lateinit var tray: LinearLayout
    private var trayIcons: List<ImageButton> = emptyList()
    private var trayLaidOut: Pair<Int, Int>? = null // the side of the round button the tray goes to, and its icons' size
    private var trayScroll: HorizontalScrollView? = null // its icons' row, scrolled back to the round button whenever the tray shows ([scrollTrayHome])
    private var trayAway = true // its row grows right from the round button, else left
    private var trayFromHome = 0 // how far the row is scrolled from the round button, px, kept when it's laid out again
    private var statsShown = false // the panel shows the screen's stats, instead of nothing, until a box is tapped
    private lateinit var marksButton: ImageButton
    private lateinit var furiganaButton: ImageButton
    private lateinit var translateButton: ImageButton
    private lateinit var translateIcon: TranslateIcon // its 文A, with LFM2's sparkle
    private lateinit var readAreaButton: ImageButton
    private lateinit var wordsButton: ImageButton
    private lateinit var saveButton: ImageButton
    private lateinit var captureAgainButton: ImageButton
    private lateinit var ocrOnlyButton: ImageButton
    private lateinit var compareButton: ImageButton
    private lateinit var profileButton: ImageButton
    private lateinit var allButton: ImageButton
    private lateinit var statsButton: ImageButton

    // Save: the file the screen was saved to (by Save, not kept as recent), until a tap on Save again or Undo removes it
    private var savedFile: File? = null
    private lateinit var undoBar: LinearLayout
    private lateinit var undoText: TextView
    private val hideUndo = Runnable { undoBar.visibility = View.GONE }

    // OCR only: the app's own text left out, every box OCR's. Null: as set for the app ([ocrOnlyApps])
    private var ocrOnlyHere: Boolean? = null
    private var ocrRead: List<TextBlock>? = null // what OCR read on [ocrReadOf], to scan it again without the app's text
    private var ocrReadOf: Bitmap? = null
    private var ocrMillis: Long? = null // how long OCR took on this screen
    private var comparing = false // a replayed screen's boxes outlined against those saved with it

    // Translate: every box's text translated over it, as Google Lens does, or those held for it ([refreshScreenTranslation])
    private val translatedBoxes = TranslatedBoxes()
    private var screenTranslating by translatedBoxes::all
    private var screenSlowly = false // by LFM2 (文A held), else by the services in their order
    private var screenTranslationsSlowly = false // whether screenTranslations are LFM2's
    @Volatile private var screenGeneration = 0 // a new one when Translate stops or changes how: what was asked before isn't translated any more
    private val screenTranslator: ExecutorService = Executors.newFixedThreadPool(SCREEN_TRANSLATIONS_AT_ONCE)

    // Every box translated by LFM2 in the background, a few at once, as soon as the overlay opens
    // ([translateInBackground]): what's waiting, the box tapped first and the others from the top,
    // and what was asked for this screen
    private val backgroundQueue = ArrayList<String>()
    private val backgroundAsked = HashSet<String>()
    private val backgroundFailed = HashSet<String>() // LFM2 couldn't translate them: Firefox's stay
    private var backgroundFeed: Lfm2Translation.Background? = null // into the first language when it was made
    private val screenTranslations = HashMap<String, String>() // a box's text and its translation, while the overlay is open
    private val screenTranslatedBy = HashMap<String, String>() // and the type of the service that made it
    private val translatingTexts = HashSet<String>() // being translated
    private val untranslated = HashSet<String>() // no service had a translation, until Translate is tapped again
    private var screenTranslationTold = false // that it couldn't translate, or is downloading, once per Translate
    private var translationScreenOf: Bitmap? = null // the frozen screen the overlay has a copy of with readable pixels


    private lateinit var lookup: DictionaryLookup
    private lateinit var resultsWebFrame: FrameLayout
    private var shownBlock: TextBlock? = null // the box whose text the panel shows, for the on-screen highlight
    private var lookedUp: Pair<Int, Int>? = null // the looked-up word in the panel's text, whose sentence is translated
    private var shownFound: LookupOutcome.Found? = null // its results
    private var previewFound: LookupOutcome.Found? = null // the word in short's results, whose kanji it underlines
    private var steppedTo: Pair<Int, Int>? = null // the word a swipe went to ([stepWord]) until its results are back, or without any
    private var picked: Pair<Int, Int>? = null // what the highlight's handles were dragged to, in the panel's text ([dragHandle]), or Select all
    private var handleDragging = false

    // A finger sliding over a box ([slideOver]): the character it's on, the one to look up once the
    // lookup under way is back, and whether the word last found counts as looked up when that is
    private var slideAt: Int? = null
    private var slideWanted: Pair<Int, Int>? = null // where, and how far a word may reach
    private var slideLooking = false
    private var slideCounts = false

    // While a finger slides, the panel shows only the word under it in brief ([setCompact]): what it
    // shows otherwise is hidden, and the lookup last shown in brief is shown in full once it's lifted
    private lateinit var brief: TextView
    private lateinit var panelContent: LinearLayout
    private var compact = false
    private var briefOutcome: LookupOutcome? = null
    private var panelSource = R.string.scope_box // where the panel's text is from: a box or all boxes
    private lateinit var translation: TranslationStrip // the box's text translated, with Translate in its row

    private val dp by lazy { resources.displayMetrics.density }
    private var systemBars = Insets.NONE
    private var hasText = false
    private lateinit var root: FrameLayout
    private lateinit var badge: OverlayBadge // the screen in short, until a box is tapped; tapped, its icons
    private val places by lazy { OverlayPlaces(this) }
    private var badgePlace: Pair<Float, Float>? = null // dragged to, for the app; null: where it hides the least
    private var dragging = false // the badge or the panel, which then stays where the finger has it
    private val scanner: ExecutorService = Executors.newSingleThreadExecutor() // OCR, apart from lookups
    private val areaReader: ExecutorService = Executors.newSingleThreadExecutor() // OCR of areas marked by hand, apart from the screen's
    private var readBlocks: List<TextBlock> = emptyList() // the boxes as read with the screen, before fixes
    private var fixes = BoxFixes() // areas read and boxes removed by hand
    private var scanning = false
    private var pendingTap: Pair<Int, Int>? = null // a tap outside the boxes while scanning
    private var pendingSave = false // Save tapped while scanning: saved once the scan is done
    private var pendingShare = false // Save held while scanning: sent to an app once the scan is done
    private var shownScreenshot: Bitmap? = null // CaptureStore's when this screen was shown
    private val saver: ExecutorService = Executors.newSingleThreadExecutor()
    private var captureGeneration = 0 // tells a scan's result from an older capture's, or the same screen's before OCR only was switched
    private var screenNumber = 0 // tells the screen shown from one shown before it in the same overlay
    private val marker: ExecutorService = Executors.newSingleThreadExecutor() // words from Anki to mark
    private var markGeneration = 0

    /** Each box's text in words with their readings, as the dictionaries split it ([refreshReadings]) */
    private val parsed = HashMap<String, List<List<Furigana.Segment>>>()
    private var readingGeneration = 0
    private var panelReadingsFor: String? = null // the panel text its furigana are for
    private var markStats: MarkStats? = null // null: nothing to mark (not synced, or off here)
    private var marksAvailable = false // synced at least once, so the Marks button has something to switch
    private val onKnownWordsChanged: () -> Unit = { refreshMarks() }

    // A word looked up often enough, or with a card added now, is marked or no longer marked as looked up
    private val onHistoryChanged: () -> Unit = { runOnUiThread { if (!isDestroyed) refreshMarks() } }
    private var panelMarksFor: String? = null // the panel text the marks in it are for

    /** The settings profile for the app the screen is from, while the overlay is open */
    private lateinit var profile: ActiveProfile.Use

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        showOverLockScreen()
        registerReceiver(unlocked, IntentFilter(Intent.ACTION_USER_PRESENT))
        profile = ActiveProfile.use(Profiles(this).forApp(CaptureStore.sourcePackage))
        screenTranslating = keepTranslating
        screenSlowly = keepTranslating && keepSlowly
        keepTranslating = false
        keepSlowly = false
        translatedBoxes.restore(keepHeld)
        keepHeld = emptySet()
        rememberApp()
        loadPlaces()
        // Edge-to-edge is the default from Android 15 on, but still has to be requested on 14.
        @Suppress("DEPRECATION")
        window.setDecorFitsSystemWindows(false)
        lookup = DictionaryLookup(
            this,
            // The page's or book's title, else the app's name (a saved screen's may be from another phone)
            { CaptureStore.source.title ?: CaptureStore.replay?.saved?.appLabel ?: CaptureStore.pictureLabel ?: appLabel(CaptureStore.sourcePackage) },
            { CaptureStore.screenshot },
            ::selectedText,
            { CaptureStore.source.copy(url = CaptureStore.pageUrl) },
            onSwipe = ::stepWord,
            briefs = true,
            ankiLocked = ::locked,
        ) {
            // The box tapped (around the boxes joined into it); all boxes ("All") are the whole screen
            shownBlock?.bounds
        }
        // The preview's + Anki says what the first result's card button says, once Anki was asked
        lookup.onCard = { index, label, enabled, kind, inAnki ->
            if (index == 0 && ::previewAnki.isInitialized) {
                val show = { showPreviewAnki(label, enabled, kind, inAnki) }
                previewCard = shownFound?.let { it to show }
                show()
            }
        }
        // The preview's 🔊 as the first result's is
        lookup.onAudio = { index, state ->
            if (index == 0 && ::previewSpeaker.isInitialized) {
                previewAudio = shownFound?.let { it to state }
                showPreviewAudio(state)
            }
        }
        // The results' tabs, chosen with the sheet's icon rather than a line of them over the results
        lookup.onTabs = { tabs, selected ->
            resultTabs = tabs.takeIf { it.size > 1 }.orEmpty()
            selectedTab = selected
            showTabsButton()
        }
        setContentView(buildContent())
        // The screen as it is while a finger is held outside the boxes: the round button and its
        // icons gone too, and the sheet with a box's icons and its word or results, if it's open
        overlay.onPeek = { on ->
            for (view in listOf(badge, tray)) view.animate().alpha(if (on) 0f else 1f).setDuration(PEEK_FADE_MS).start()
            // An animator of their own: the sheet's slides cancel its animate()
            peekFade?.cancel()
            peekFade = AnimatorSet().apply {
                playTogether(listOf(panel, undoBar).map { ObjectAnimator.ofFloat(it, View.ALPHA, if (on) 0f else 1f) })
                duration = PEEK_FADE_MS
                start()
            }
        }
        shownScreenshot = CaptureStore.screenshot
        newScreen()
        showScreen()
        startScan()
        if (!showSelection() && !showCursorWord()) showHint()
        KnownWords.listeners += onKnownWordsChanged
        RustHistory.listeners += onHistoryChanged
        refreshMarks()
        if (!locked()) KnownWords.syncIfDue(this)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        showOverLockScreen()
        // A screen from an app with another profile: its settings, from the start
        if (Profiles(this).forApp(CaptureStore.sourcePackage) != profile.profile) return recreate()
        // A picture opened over the overlay, translated or not
        if (keepTranslating) {
            screenTranslating = true
            screenSlowly = keepSlowly
        } else if (CaptureStore.picture) screenTranslating = false
        keepTranslating = false
        keepSlowly = false
        if (keepHeld.isNotEmpty()) translatedBoxes.restore(keepHeld)
        keepHeld = emptySet()
        rememberApp()
        loadPlaces()
        place()
        overlay.blocks = CaptureStore.blocks
        shownScreenshot = CaptureStore.screenshot
        newScreen()
        showScreen()
        startScan()
        if (!showSelection() && !showCursorWord()) showHint()
        refreshMarks()
        if (!locked()) KnownWords.syncIfDue(this)
    }

    /**
     * Opened on the lock screen by a trigger WakeGuard let through there (Open on the lock screen,
     * or the camera in front): shown over it, not behind it until it's unlocked. Anything else
     * opened from it (Hiroi's settings, search, saved screens; the share sheet, the browser) isn't:
     * the lock screen comes back, and it shows once the phone is unlocked. What it doesn't offer
     * meanwhile: [locked].
     */
    private fun showOverLockScreen() {
        overLockScreen = WakeGuard.onLockScreen && getSystemService(KeyguardManager::class.java).isKeyguardLocked
        setShowWhenLocked(overLockScreen)
        lockChanged()
    }

    /** Unlocked meanwhile: not over the lock screen once it's locked again, and all of it offered again */
    private val unlocked = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            overLockScreen = false
            setShowWhenLocked(false)
            lockChanged()
        }
    }

    @Volatile // read by the lookups' threads too ([locked])
    private var overLockScreen = false // shown over the lock screen ([showOverLockScreen]) until it's unlocked
    private var lockedShown = false // what the overlay offers is as [locked] was then

    /**
     * Shown over the lock screen, the phone still locked: what would reach Anki (cards, Open in
     * Anki, syncing the marks), Save and Profile aren't offered, and refuse with a short message
     * where they're still reached; lookups, translation and the rest are as ever.
     */
    private fun locked(): Boolean = overLockScreen && getSystemService(KeyguardManager::class.java).isKeyguardLocked

    /**
     * Locked or unlocked since the overlay last looked ([locked]), with it open: Save and Profile
     * hidden or back, and the results shown looked up again, with or without their card buttons.
     */
    private fun lockChanged() {
        val now = locked()
        if (now == lockedShown) return
        lockedShown = now
        if (!::tray.isInitialized) return
        showTray()
        if (now) {
            previewCard = null
            previewAnki.visibility = View.GONE
        } else {
            KnownWords.syncIfDue(this)
        }
        lookUpAgain()
    }

    /**
     * The word shown looked up again where it is, quietly, its results scrolled as they were: its
     * card buttons as Anki may be used now ([lockChanged]). Not counted again.
     */
    private fun lookUpAgain() {
        if (!hasText || slideAt != null || slideLooking) return
        val text = textView.text.toString()
        val word = lookedUp?.takeIf { it.second <= text.length } ?: return
        val chosen = picked
        val y = lookup.scrollY
        lookup.lookUp(text, word.first, page = shownBlock?.pageMarkup() ?: PageMarkup(), until = chosen?.second ?: text.length) { outcome ->
            // Not if another word was looked up meanwhile
            if (outcome !is LookupOutcome.Found || !hasText || lookedUp != word || textView.text.toString() != text) return@lookUp
            picked = chosen
            showLookup(outcome)
            lookup.scrollTo(y)
        }
    }

    /** Another screen in the overlay: not saved yet, read as set for its app, with its own OCR */
    private fun newScreen() {
        screenNumber++
        savedFile = null
        pendingShare = false
        undoBar.removeCallbacks(hideUndo)
        undoBar.visibility = View.GONE
        ocrOnlyHere = null
        ocrRead = null
        ocrReadOf = null
        ocrMillis = null
        statsShown = false
        synchronized(backgroundQueue) {
            backgroundQueue.clear()
            backgroundAsked.clear()
        }
    }

    override fun onStart() {
        super.onStart()
        showing = true
        setOpen(true)
    }

    override fun onResume() {
        super.onResume()
        inFront = WeakReference(this)
        profile.resume()
        lockChanged()
        // Not over a saved screen: the video playing then isn't the one it's from
        if (!CaptureStore.notLive && profilePreferences(PREFS).getBoolean(KEY_PAUSE_MEDIA, true)) MediaPause.hold(this) else MediaPause.release(this)
    }

    override fun onPause() {
        if (inFront?.get() === this) inFront = null
        // Its onStop can be a while coming
        if (isFinishing) setOpen(false)
        super.onPause()
    }

    override fun onStop() {
        profile.release()
        if (speaking != null && !isChangingConfigurations) lookup.stopAudio()
        // Opening again with another profile's settings decides in onResume
        if (!isChangingConfigurations) MediaPause.release(this)
        showing = false
        // Opened again right away, turned
        if (!isChangingConfigurations) setOpen(false)
        // The keyboard Hiroi hid for the capture may show again, for the app it belongs to.
        HiroiAccessibilityService.instance?.restoreKeyboard()
        super.onStop()
    }

    /**
     * Out of correcting the text (keeping it: there's no cancelling), back from results looked up
     * in a definition to those they're from, from a box to the overview, the stats and the round
     * button's icons closed, else as usual
     */
    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        when {
            editing -> applyEdit()
            joining -> setJoining(false)
            ::lookup.isInitialized && lookup.back() -> {}
            // A step down, as sliding the sheet down is
            hasText && sheetFull -> setSheetFull(false)
            hasText -> showHint()
            statsShown -> closeStats()
            else -> @Suppress("DEPRECATION") super.onBackPressed()
        }
    }

    override fun onDestroy() {
        unregisterReceiver(unlocked)
        lookup.close()
        translation.close()
        screenTranslator.shutdownNow()
        backgroundFeed?.let { Lfm2Translation.background(this, null, stopping = it) }
        scanner.shutdownNow()
        areaReader.shutdownNow()
        saver.shutdown() // a save under way finishes
        marker.shutdownNow()
        KnownWords.listeners -= onKnownWordsChanged
        RustHistory.listeners -= onHistoryChanged
        profile.release()
        if (isFinishing) {
            CaptureStore.onClosed?.invoke()
            CaptureStore.onClosed = null
            // ~10 MB; not a new capture's, which turning or scrolling the page below has taken by now (moveApp)
            if (shownScreenshot == null || CaptureStore.screenshot === shownScreenshot) CaptureStore.releasePixels()
        }
        super.onDestroy()
    }

    private fun buildContent(): FrameLayout {
        root = FrameLayout(this)
        // A double tap zooms: the tap outside the boxes before it isn't remembered for when images are read
        overlay = OverlayView(
            this, CaptureStore.blocks, ::showBlock, ::onEmptyTap, ::moveApp, ::holdBlock,
            onArea = { readArea(it) },
            onDoubleTap = { pendingTap = null },
            onSlide = ::slideOver,
            onSlideEnd = ::slideEnded,
            onHandle = ::dragHandle,
            onHandleEnd = ::handleLetGo,
        )
        root.addView(overlay, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))

        textView = MarkedTextView(this).apply {
            setTextIsSelectable(true)
            textSize = 22f
            setLineSpacing(0f, 1.2f)
        }
        listenForWordTaps()
        // Where its cursor goes, what OCR thought the characters beside it might be instead ([showAlternatives])
        editor = object : EditText(this) {
            override fun onSelectionChanged(selStart: Int, selEnd: Int) {
                super.onSelectionChanged(selStart, selEnd)
                if (::alternatives.isInitialized) showAlternatives()
            }
        }.apply {
            textSize = 22f
            setLineSpacing(0f, 1.2f)
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            visibility = View.GONE
        }
        scroll = maxHeightScrollView(0.2f)
        scroll.addView(LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(textView)
            addView(editor, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        })
        translation = TranslationStrip(this, ::translationContext, offer = false, source = ::translationSource)

        resultsList = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(0, (8 * dp).toInt(), 0, 0)
        }
        val maxResultsHeight = (resources.displayMetrics.heightPixels * 0.4f).toInt()
        val slop = ViewConfiguration.get(this).scaledTouchSlop
        resultsWebFrame = object : FrameLayout(this) {
            override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) = super.onMeasure(
                widthMeasureSpec,
                MeasureSpec.makeMeasureSpec(maxResultsHeight, MeasureSpec.AT_MOST),
            )

            // Pulled down with the results at their top (the first entry showing): the sheet slides
            // down, as by its handle ([dragSheetStart]); scrolled down, the results scroll as they do
            private var downX = 0f
            private var downY = 0f
            private var fromY = 0f
            private var atTop = false
            private var pulling = false

            // Seen before the page, which may keep a parent from taking its touches once it scrolls
            override fun dispatchTouchEvent(event: MotionEvent): Boolean {
                if (pulling) {
                    when (event.actionMasked) {
                        MotionEvent.ACTION_MOVE -> dragSheetTo(event.rawY - fromY)
                        MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                            pulling = false
                            dragSheetEnd()
                        }
                    }
                    return true
                }
                when (event.actionMasked) {
                    MotionEvent.ACTION_DOWN -> {
                        downX = event.rawX
                        downY = event.rawY
                        atTop = sheetFull && hasText && !editing && !lookup.web.canScrollVertically(-1)
                    }
                    MotionEvent.ACTION_MOVE -> if (atTop && event.pointerCount == 1) {
                        val dx = event.rawX - downX
                        val dy = event.rawY - downY
                        if (dy > slop && dy > 2 * kotlin.math.abs(dx)) {
                            pulling = true
                            fromY = event.rawY
                            // The page lets go of the touch: no scroll, tap or swipe from it
                            val cancel = MotionEvent.obtain(event).apply { action = MotionEvent.ACTION_CANCEL }
                            super.dispatchTouchEvent(cancel)
                            cancel.recycle()
                            dragSheetStart()
                            return true
                        } else if (dy < -slop || kotlin.math.abs(dx) > slop) atTop = false
                    }
                    MotionEvent.ACTION_POINTER_DOWN -> atTop = false
                }
                return super.dispatchTouchEvent(event)
            }
        }
        resultsWebFrame.addView(lookup.web, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        resultsWebFrame.visibility = View.GONE
        resultsScroll = maxHeightScrollView(0.3f)
        resultsScroll.addView(resultsList)
        resultsScroll.visibility = View.GONE

        // In the colour buttons' words have
        val iconTint = Button(this, null, android.R.attr.borderlessButtonStyle).textColors
        // Icons only: holding one shows its name, unless a long press does something else
        fun icon(drawable: Int, label: Int, onClick: () -> Unit) =
            ImageButton(this).apply {
                setImageResource(drawable)
                contentDescription = getString(label)
                tooltipText = contentDescription
                background = themeDrawable(android.R.attr.selectableItemBackgroundBorderless)
                imageTintList = iconTint
                setOnClickListener { onClick() }
            }
        // The round button's icons, in the tray beside it ([showTray])
        // Tapped, on or off; held, their menus
        marksButton = icon(R.drawable.ic_marks, R.string.marks_button) { toggleMarks() }.apply {
            setOnLongClickListener { showMarksMenu(); true }
        }
        furiganaButton = icon(R.drawable.ic_furigana, R.string.furigana_button) { toggleFurigana() }.apply {
            setOnLongClickListener { showFuriganaMenu(); true }
        }
        wordsButton = icon(R.drawable.ic_word_brackets, R.string.words_button) { toggleWords() }.apply {
            setOnLongClickListener { showWordsMenu(); true }
        }
        // Held, by LFM2
        translateButton = icon(R.drawable.ic_translate, R.string.translate_screen) { toggleScreenTranslation() }.apply {
            if (Lfm2Translation.inApk) setOnLongClickListener { toggleScreenTranslation(slowly = true); true }
            translateIcon = TranslateIcon(getDrawable(R.drawable.ic_translate)!!.mutate(), themeColor(android.R.attr.colorAccent))
            setImageDrawable(translateIcon)
        }
        readAreaButton = icon(R.drawable.ic_read_area, R.string.read_area) { startReadingArea() }
        // Held, the screen sent to an app
        saveButton = icon(R.drawable.ic_saved_screens, R.string.save_screen) { saveScreen() }.apply {
            setOnLongClickListener { shareScreen(); true }
        }
        captureAgainButton = icon(R.drawable.ic_capture_again, R.string.capture_again) { captureAgain() }
        // Held, its menu: this screen and the app apart
        ocrOnlyButton = icon(R.drawable.ic_ocr_only, R.string.ocr_only) { toggleOcrOnly() }.apply {
            setOnLongClickListener { showOcrOnlyMenu(); true }
        }
        compareButton = icon(R.drawable.ic_compare, R.string.compare) { toggleCompare() }
        profileButton = icon(R.drawable.ic_profile, R.string.profile_button) { showProfileMenu() }
        // Every box's text; with none, the stats, which say why
        allButton = icon(R.drawable.ic_all_text, R.string.all_button) {
            if (overlay.blocks.isEmpty()) toggleStats() else showAll()
        }
        statsButton = icon(R.drawable.ic_stats, R.string.stats_button) { toggleStats() }
        tray = LinearLayout(this).apply {
            gravity = Gravity.CENTER
            background = GradientDrawable().apply {
                setColor(themeColor(android.R.attr.colorBackground))
                cornerRadius = OverlayBadge.SIZE_DP * dp / 2
                // A faint outline in the text's colour, so it stands out from what's under it in either theme
                setStroke(dp.roundToInt().coerceAtLeast(1), themeColor(android.R.attr.textColorPrimary) and 0x00FFFFFF or 0x40000000)
            }
            elevation = 8 * dp
            isClickable = true // taps between its icons don't reach the boxes
            visibility = View.GONE
        }

        // A box's: what's done with the box's text, then the round button (back to its icons)
        rowBadge = OverlayBadge(
            this,
            themeColor(android.R.attr.colorBackground),
            themeColor(android.R.attr.textColorPrimary),
            themeColor(android.R.attr.textColorSecondary),
            themeColor(android.R.attr.colorAccent),
            sizeDp = ROW_BADGE_DP,
        ).apply {
            elevation = 0f
            setOnClickListener { showHint() }
            setOnLongClickListener { holdRoundButton(); true }
        }
        val strip = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL }
        // The results' tabs in short, instead of a line of them over the results
        tabsButton = TextView(this).apply {
            textSize = 14f
            gravity = Gravity.CENTER
            setTextColor(iconTint)
            val pad = (10 * dp).toInt()
            setPadding(pad, 0, pad, 0)
            background = themeDrawable(android.R.attr.selectableItemBackgroundBorderless)
            visibility = View.GONE
            setOnClickListener { showTabsMenu() }
        }
        strip.addView(tabsButton, LinearLayout.LayoutParams(WRAP_CONTENT, (44 * dp).toInt()))
        fun rowIcon(button: ImageButton) = button.also { strip.addView(it, LinearLayout.LayoutParams((44 * dp).toInt(), (44 * dp).toInt())) }
        val copy = rowIcon(icon(R.drawable.ic_copy, R.string.copy) { ShareMenu.copy(this, barText()) })
        val selectAll = rowIcon(icon(R.drawable.ic_select_all, R.string.select_all) { selectAll() })
        translateBoxButton = rowIcon(icon(R.drawable.ic_translate, R.string.translate_box) { translateShown() })
        speakButton = rowIcon(icon(R.drawable.ic_speak, R.string.speak_box) { toggleSpeech() })
        val share = rowIcon(icon(R.drawable.ic_share, R.string.share) { showShareMenu() })
        val edit = rowIcon(icon(R.drawable.ic_edit, R.string.edit_text) { startEdit() })
        joinButton = rowIcon(icon(R.drawable.ic_join, R.string.join_boxes) { setJoining(!joining) })
        readAgainButton = rowIcon(icon(R.drawable.ic_read_again, R.string.read_again) { readAgain() })
        hideButton = rowIcon(icon(R.drawable.ic_hide, R.string.hide_box) { notText() })
        val iconRow = HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
            isHorizontalFadingEdgeEnabled = true
            setFadingEdgeLength((24 * dp).toInt())
            overScrollMode = View.OVER_SCROLL_NEVER
            addView(strip)
        }
        // The round button at the right, where the thumb is
        actions = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(iconRow, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            addView(rowBadge, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { setMargins((4 * dp).toInt(), (2 * dp).toInt(), 0, (2 * dp).toInt()) })
        }
        // Hidden while boxes are joined, but for Done
        boxActions = listOf(copy, selectAll, translateBoxButton, speakButton, share, edit, readAgainButton, hideButton)

        // While the text is corrected: what a character may be instead, OCR thought; Done, which puts it in the box ([applyEdit])
        alternatives = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL }
        buttons = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL or Gravity.END
            visibility = View.GONE
        }
        buttons.addView(HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
            addView(alternatives)
        }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        buttons.addView(icon(R.drawable.ic_done, R.string.edit_done) { applyEdit() }, LinearLayout.LayoutParams((44 * dp).toInt(), (44 * dp).toInt()))

        // Pulled up, all of it; slid down, the word in short, then closed
        val handle = FrameLayout(this).apply {
            contentDescription = getString(R.string.panel_handle)
            addView(View(this@LookupActivity).apply {
                background = GradientDrawable().apply {
                    setColor(themeColor(android.R.attr.textColorSecondary))
                    cornerRadius = 2 * dp
                }
                alpha = 0.5f
            }, FrameLayout.LayoutParams((32 * dp).toInt(), (4 * dp).toInt(), Gravity.CENTER))
            sheetDraggable(this)
        }

        joinHint = TextView(this).apply {
            textSize = 15f
            setText(R.string.join_hint)
            setTextColor(themeColor(android.R.attr.colorAccent))
            setPadding(0, (6 * dp).toInt(), 0, 0)
            visibility = View.GONE
        }
        panelContent = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(scroll, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(translation.view, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(resultsScroll, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(resultsWebFrame, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(buttons, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }
        // The word looked up in short: a line with its headword, reading, mark, 🔊 and + Anki; its
        // conjugation, its first meaning; tapped or pulled up, all of it
        previewHead = TextView(this).apply {
            textSize = 16f
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            setTextColor(themeColor(android.R.attr.textColorPrimary))
            // Narrower once + Anki shows: the rule's name again only if it still fits
            addOnLayoutChangeListener { _, left, _, right, _, oldLeft, _, oldRight, _ -> if (right - left != oldRight - oldLeft) post { fitPreviewHead() } }
            // A kanji of the word tapped: all of it, with that kanji's card open; elsewhere, all of it
            var downAt = 0f to 0f
            sheetDraggable(this) { x, y -> downAt = x to y }
            setOnClickListener {
                val character = previewKanjiAt(downAt.first, downAt.second)
                setSheetFull(true)
                val found = previewFound
                if (character != null && found != null) lookup.openKanji(found, character)
            }
        }
        previewSpeaker = TextView(this).apply {
            textSize = 20f
            val pad = (8 * dp).toInt()
            setPadding(pad, pad, pad, pad)
            background = themeDrawable(android.R.attr.selectableItemBackgroundBorderless)
            setOnClickListener { lookup.playAudio(0) }
        }
        previewAnki = TextView(this).apply {
            textSize = 14f
            setTextColor(themeColor(android.R.attr.colorAccent))
            val padX = (12 * dp).toInt()
            val padY = (6 * dp).toInt()
            setPadding(padX, padY, padX, padY)
            background = GradientDrawable().apply {
                setStroke((1.5f * dp).toInt(), themeColor(android.R.attr.colorAccent))
                cornerRadius = 16 * dp
            }
            visibility = View.GONE
            setOnClickListener { if (previewAnkiOpens) lookup.openNote(0) else lookup.addCard(0) }
            // As the results' card buttons: what the card gets, chosen by hand
            setOnLongClickListener {
                lookup.editCard(0)
                true
            }
        }
        brief = TextView(this).apply {
            textSize = 16f
            setTextColor(themeColor(android.R.attr.textColorPrimary))
            maxLines = 4
            ellipsize = TextUtils.TruncateAt.END
            setPadding(0, (2 * dp).toInt(), 0, (8 * dp).toInt())
        }
        preview = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(LinearLayout(this@LookupActivity).apply {
                gravity = Gravity.CENTER_VERTICAL
                addView(previewHead, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
                addView(previewSpeaker, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
                addView(previewAnki, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { marginStart = (4 * dp).toInt() })
            }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(brief, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            visibility = View.GONE
            setOnClickListener { setSheetFull(true) }
            sheetDraggable(this)
        }

        panel = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            isClickable = true // keep taps on the panel from reaching the overlay
            setOnClickListener { if (!hasText) closeStats() }
            elevation = 8 * dp
            background = GradientDrawable().apply {
                setColor(themeColor(android.R.attr.colorBackground))
                val r = 20 * dp
                cornerRadii = floatArrayOf(r, r, r, r, 0f, 0f, 0f, 0f)
            }
            val pad = (16 * dp).toInt()
            setPadding(pad, 0, pad, (4 * dp).toInt())
            addView(handle, LinearLayout.LayoutParams(MATCH_PARENT, (24 * dp).toInt()))
            addView(actions, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(joinHint, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(preview, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(panelContent, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }
        root.addView(panel)
        // Its height changes with what it shows, and with it the room it has to move in
        panel.addOnLayoutChangeListener { _, _, top, _, bottom, _, oldTop, _, oldBottom -> if (bottom - top != oldBottom - oldTop) positionPanel() }
        badge = OverlayBadge(
            this,
            themeColor(android.R.attr.colorBackground),
            themeColor(android.R.attr.textColorPrimary),
            themeColor(android.R.attr.textColorSecondary),
            themeColor(android.R.attr.colorAccent),
        ).apply {
            // Closes Hiroi; dragged, it stays against the edge it's let go nearest, for the app
            setOnClickListener { finish() }
            setOnLongClickListener { holdRoundButton(); true }
            var startX = 0f
            var startY = 0f
            draggable(
                onStart = {
                    dragging = true
                    animate().cancel()
                    startX = x
                    startY = y
                },
                onDrag = { dx, dy ->
                    val room = room()
                    x = (startX + dx).coerceIn(room.left.toFloat(), (room.right - width).toFloat())
                    y = (startY + dy).coerceIn(room.top.toFloat(), (room.bottom - height).toFloat())
                    placeTray()
                },
                onDrop = {
                    dragging = false
                    val room = room()
                    setBadgePlace(OverlayPlaces.snapToEdge(x - room.left, y - room.top, (room.width() - width).toFloat(), (room.height() - height).toFloat()))
                },
            )
        }
        // The badge over the tray it's the end of
        root.addView(tray, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.TOP or Gravity.LEFT))
        root.addView(badge, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.TOP or Gravity.LEFT))
        undoBar = buildUndoBar()
        root.addView(undoBar, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM))
        place()

        root.setOnApplyWindowInsetsListener { _, insets ->
            systemBars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            overlay.liveBars = insets.getInsets(WindowInsets.Type.systemBars())
            place()
            insets
        }
        root.addOnLayoutChangeListener { _, left, top, right, bottom, oldLeft, oldTop, oldRight, oldBottom ->
            if (right - left != oldRight - oldLeft || bottom - top != oldBottom - oldTop) place()
        }
        return root
    }

    private fun maxHeightScrollView(fractionOfScreen: Float): ScrollView {
        val maxHeight = (resources.displayMetrics.heightPixels * fractionOfScreen).toInt()
        return object : ScrollView(this) {
            override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) = super.onMeasure(
                widthMeasureSpec,
                MeasureSpec.makeMeasureSpec(maxHeight, MeasureSpec.AT_MOST),
            )
        }
    }

    /**
     * A plain tap on a character looks up the word starting there; long-press still selects text.
     * A quick swipe sideways goes to the next word (to the left) or the one before ([stepWord]).
     */
    @SuppressLint("ClickableViewAccessibility")
    private fun listenForWordTaps() {
        val taps = GestureDetector(this, object : GestureDetector.SimpleOnGestureListener() {
            override fun onSingleTapUp(e: MotionEvent): Boolean {
                if (!hasText) {
                    closeStats()
                    return true
                }
                val offset = textView.characterAt(e.x, e.y)
                // Run after the TextView has handled the tap, which would clear our selection.
                if (offset >= 0) textView.post { lookUpAt(offset) }
                return false
            }
        })
        // Where and when a finger came down, for a swipe: as far and as quick as over the results
        // (ResultsHtml), not by its speed as it's lifted, which is none if it stopped a moment before
        val swipeFrom = PointF()
        var swipeAt = 0L
        textView.setOnTouchListener { _, event ->
            taps.onTouchEvent(event)
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    swipeFrom.set(event.rawX, event.rawY)
                    swipeAt = event.eventTime
                }
                MotionEvent.ACTION_UP -> {
                    val dx = event.rawX - swipeFrom.x
                    // Not while selecting text by hand
                    val selecting = textView.hasSelection() && textView.selectionStart.let { it to textView.selectionEnd } != (steppedTo ?: lookedUp)
                    if (event.eventTime - swipeAt <= SWIPE_MS && abs(dx) >= SWIPE_DP * dp && abs(dx) >= 2 * abs(event.rawY - swipeFrom.y) && !selecting) stepWord(next = dx < 0)
                }
            }
            // The hint isn't selectable, so take its touches ourselves, or the tap's end never arrives.
            !hasText
        }
    }

    /** The stats in the panel closed, uncovering what's under them */
    private fun closeStats() {
        statsShown = false
        showHint()
    }

    /** [quiet]: the results shown stay until the new ones are there, instead of "Looking up…" */
    private fun lookUpAt(offset: Int, quiet: Boolean = false) {
        if (!hasText) return
        // A slide's lookup it replaces won't be back
        slideLooking = false
        slideWanted = null
        slideCounts = false
        steppedTo = null
        picked = null
        if (!quiet) showResultsText(getString(R.string.looking_up))
        // A word counts once per screen in the lookup history; one a web page wrote furigana over is read as it says
        lookup.lookUp(textView.text.toString(), offset, screen = captureGeneration, page = shownBlock?.pageMarkup() ?: PageMarkup(), onResult = ::showLookup)
    }

    /**
     * The next word in the panel's text after the one looked up, or the one before it, looked up
     * as a tap on it would be: the words as the dictionaries split the text, as for its furigana.
     * Past a box's last word, the next box's first ([stepBox]), and before its first, the last
     * word of the box before. At the screen's first or last word, it stays there.
     */
    private fun stepWord(next: Boolean) {
        if (!hasText || editing) return
        val text = textView.text.toString()
        val segments = parsed[text] ?: return lookup.parse(text) { segments ->
            parsed[text] = segments
            if (hasText && textView.text.toString() == text) stepWord(next)
        }
        val to = RustScreen.stepWord(segments, (steppedTo ?: lookedUp)?.takeIf { it.second <= text.length }, next)
        if (to == null) {
            if (!stepBox(next)) textView.performHapticFeedback(HapticFeedbackConstants.REJECT)
            return
        }
        lookUpAt(to.first, quiet = true)
        // Where it is shows at once, and stays for the next swipe if the word has no results (a particle)
        steppedTo = to.first to to.last + 1
        textView.requestFocus()
        Selection.setSelection(textView.text as Spannable, to.first, to.last + 1)
        highlightOnScreen(to.first, to.last + 1)
        // Zoomed in, the screen follows it, and so into the next box
        val lines = overlay.highlight?.lines.orEmpty()
        if (lines.isNotEmpty()) {
            val area = Rect().also { r -> lines.forEach { r.union(it.left.toInt(), it.top.toInt(), it.right.toInt(), it.bottom.toInt()) } }
            overlay.reveal(area, overlay.highlight!!.vertical) { liftScreen() }
        }
    }

    /**
     * The box after the one in the sheet in reading order ([RustScreen.order]), or the one before it,
     * in the sheet, its first word looked up (its last going back) as [stepWord] would, which
     * moves the screen to it zoomed in. A box with no words goes on to the one after it. Whether
     * there was one: not past the screen's last box, nor for all boxes' text, nor while joining.
     */
    private fun stepBox(next: Boolean): Boolean {
        val from = shownBlock ?: return false
        if (joining) return false
        val blocks = overlay.blocks
        val at = blocks.indexOfFirst { it === from }.takeIf { it >= 0 } ?: return false
        val to = blocks[RustScreen.order(blocks.map { it.bounds to it.isVertical() }, at, next) ?: return false]
        textView.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
        showBlock(to, null)
        // From its first word (or last), once the sheet has its text
        textView.post { if (shownBlock === to) stepWord(next) }
        return true
    }

    /**
     * A finger sliding over [block] at screen point ([x], [y]): the word under it looked up as a
     * tap there would, as it moves; while one lookup is under way, the character it's on when
     * that's back. They don't count as looked up ([slideEnded]): only the one it stops on does.
     */
    private fun slideOver(block: TextBlock, x: Int, y: Int) {
        // Joining takes taps only; over a translation there's no Japanese under the finger to look up
        if (joining) return
        if (translatedOver(block)) {
            if (block !== shownBlock) showBlock(block, null)
            return
        }
        // A new slide: a lookup the last one waited for may have been replaced (a word tapped in the results)
        if (slideAt == null) {
            slideLooking = false
            slideWanted = null
            slideCounts = false
            picked = null
            // Not the word shown again, from where it was tapped
            if (block === shownBlock) slideAt = lookedUp?.first
            setCompact(true)
        }
        val offset = CharacterLocator.characterAt(block, x, y)
        if (block !== shownBlock) {
            // A box without character positions opens in the panel, for a tap on the word there
            showBlock(block, null)
            slideAt = offset ?: return
            slideLooking = true
            textView.post { if (shownBlock === block) slideLookUp(offset) }
            return
        }
        if (offset == null || offset == slideAt) return
        slideAt = offset
        if (slideLooking) slideWanted = offset to textView.text.length else slideLookUp(offset)
    }

    /** [until]: the word found ends there at the latest, for the handles' selection ([dragHandle]) */
    private fun slideLookUp(offset: Int, until: Int = textView.text.length) {
        slideLooking = true
        lookup.lookUp(textView.text.toString(), offset, page = shownBlock?.pageMarkup() ?: PageMarkup(), until = until) { outcome ->
            slideLooking = false
            val before = lookedUp
            // Over punctuation or a gap in the text, the word it was on stays; lifted by now, it's shown in full.
            // What the handles chose shows, found or not
            if (outcome is LookupOutcome.Found || shownFound == null || picked != null) showLookup(outcome) else if (!compact) briefOutcome?.let(::showLookup)
            if (!compact) briefOutcome = null
            // Felt as the finger moves from word to word, as it hides them
            if (outcome is LookupOutcome.Found && lookedUp != before) overlay.performHapticFeedback(HapticFeedbackConstants.TEXT_HANDLE_MOVE)
            val wanted = slideWanted
            slideWanted = null
            when {
                wanted != null -> slideLookUp(wanted.first, wanted.second)
                slideCounts -> countShown()
            }
        }
    }

    /** The finger lifted: the word it stopped on counts as looked up, once its lookup is back */
    private fun slideEnded() {
        // A slide that looked nothing up (joining, or over a translation) has nothing to count
        if (!compact) return
        slideAt = null
        if (slideLooking) slideCounts = true else countShown()
        // The lookup under way shows in full when it's back
        setCompact(false, showBrief = !slideLooking)
    }

    /**
     * The panel in brief while a finger slides ([on]): only the word under it, the first meanings
     * of its first result ([ResultBrief]), which take less room over the page and less time than
     * the results, for each word it passes. Back to all of it, with the lookup shown in brief
     * shown in full if [showBrief].
     */
    private fun setCompact(on: Boolean, showBrief: Boolean = true) {
        if (compact == on) return
        compact = on
        placeSheet()
        if (on) {
            briefOutcome = null
            shownFound?.let(::showBrief)
        } else if (showBrief) {
            briefOutcome?.let(::showLookup)
            briefOutcome = null
        }
    }

    /**
     * The word looked up in short, in the sheet ([preview]): a line with its headword, its reading
     * and a dot in the colour of its mark with its rule's name, if it has one ([markOf]), and its
     * frequency rank (and that in kana), those two where they fit ([fitPreviewHead]); how it's conjugated, if
     * it is (食べさせられた « causative « passive « past); its first meanings, a line for each
     * language (English without a flag, German with 🇩🇪: [ResultBrief.meaningsOf]). 🔊 and Anki's
     * icon are its results' first one's.
     */
    private fun showBrief(found: LookupOutcome.Found) {
        val result = found.brief ?: return showPreviewMessage(getString(R.string.no_match_short))
        previewFound = found
        val term = found.term
        val mark = markOf(found)
        val kanjiColor = themeColor(android.R.attr.colorAccent) and 0x00FFFFFF or 0x99000000.toInt()
        fun head(named: Boolean, rank: Int?, kanaRank: Int?) = SpannableStringBuilder().apply {
            append(result.headword, RelativeSizeSpan(1.6f), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            // Its kanji with a card underlined, as the results' headword has them; tapped, the card opens
            if (term != null) result.headword.forEachIndexed { i, c ->
                if (c.toString() in found.cardKanji) setSpan(KanjiMark(c.toString(), kanjiColor, 1.5f * dp), i, i + 1, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            }
            if (result.reading.isNotEmpty()) append("  ").append(result.reading, ForegroundColorSpan(themeColor(android.R.attr.textColorSecondary)), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            mark?.let { (color, markName) ->
                append("  ").append("●", ForegroundColorSpan(color or 0xFF000000.toInt()), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                if (named) markName?.let { name -> append(" ").append(name, ForegroundColorSpan(themeColor(android.R.attr.textColorSecondary)), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE) }
            }
            if (rank != null || kanaRank != null) {
                val start = length
                append("  ").append(shortRanks(rank, kanaRank))
                setSpan(ForegroundColorSpan(themeColor(android.R.attr.textColorSecondary)), start, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                setSpan(RelativeSizeSpan(0.85f), start, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            }
        }
        // The rule's name goes first, the dot saying the mark; then the rank in kana, then the rank
        val (rank, kanaRank) = result.rank to result.kanaRank
        previewHeads = listOf(head(true, rank, kanaRank), head(false, rank, kanaRank), head(false, rank, null), head(false, null, null))
        fitPreviewHead()
        // The conjugation, and a line or two of each language's meanings
        brief.maxLines = 1 + 2 * result.meanings.size.coerceAtLeast(1)
        brief.text = SpannableStringBuilder().apply {
            term?.inflections?.takeIf { it.isNotEmpty() }?.let { names ->
                append(term.source + " « " + names.joinToString(" « "), RelativeSizeSpan(0.85f), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                setSpan(ForegroundColorSpan(themeColor(android.R.attr.textColorSecondary)), 0, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                append("\n")
            }
            // A line for each language, the others than English with their flags (🇩🇪)
            result.meanings.forEachIndexed { i, meaning ->
                if (i > 0) append("\n")
                meaning.label(flag = true)?.let { append(it).append(" ") }
                append(meaning.text)
            }
        }
        previewSpeaker.visibility = if (term != null) View.VISIBLE else View.GONE
        showPreviewAudio(previewAudio?.takeIf { it.first === found }?.second.orEmpty())
        // As Anki said, if it did for these results (the preview shown again, its marks found), else until it says
        previewAnki.visibility = View.GONE
        previewCard?.takeIf { it.first === found }?.second?.invoke()
    }

    /**
     * A kanji of the word in short that opens its card in the results ([previewKanjiAt]):
     * underlined in the accent colour, each kanji's line apart from its neighbour's
     */
    private class KanjiMark(val character: String, private val color: Int, private val thickness: Float) : ReplacementSpan() {
        override fun getSize(paint: Paint, text: CharSequence, start: Int, end: Int, fm: Paint.FontMetricsInt?): Int {
            fm?.let { paint.getFontMetricsInt(it) }
            return paint.measureText(text, start, end).roundToInt()
        }

        override fun draw(canvas: Canvas, text: CharSequence, start: Int, end: Int, x: Float, top: Int, y: Int, bottom: Int, paint: Paint) {
            canvas.drawText(text, start, end, x, y.toFloat(), paint)
            val width = paint.measureText(text, start, end)
            val ink = paint.color
            val style = paint.style
            paint.color = color
            paint.style = Paint.Style.FILL
            val line = y + paint.textSize * 0.12f
            val gap = width * 0.08f
            canvas.drawRect(x + gap, line, x + width - gap, line + thickness, paint)
            paint.color = ink
            paint.style = style
        }
    }

    /** The kanji of the word in short ([KanjiMark]) at [x], [y] in its line, if a finger there is on one */
    private fun previewKanjiAt(x: Float, y: Float): String? {
        val layout = previewHead.layout ?: return null
        val text = previewHead.text as? Spanned ?: return null
        val line = layout.getLineForVertical((y - previewHead.totalPaddingTop).toInt())
        val at = x - previewHead.totalPaddingLeft
        return text.getSpans(0, text.length, KanjiMark::class.java).firstOrNull { mark ->
            val start = text.getSpanStart(mark)
            if (layout.getLineForOffset(start) != line) return@firstOrNull false
            val a = layout.getPrimaryHorizontal(start)
            val b = layout.getPrimaryHorizontal(text.getSpanEnd(mark))
            at in minOf(a, b)..maxOf(a, b)
        }?.character
    }

    /**
     * The colour and name of the word's mark: its own rule's, as its Anki tag in the results has
     * it ([LookupOutcome.Found.rule]), else the looked-up mark on just its characters in the panel's
     * text. Not any mark there: that may be on a part of the word (大 in 大麦) or a longer one.
     */
    private fun markOf(found: LookupOutcome.Found): Pair<Int, String?>? =
        found.rule?.let { it.color to it.shortName }
            ?: textView.marks.firstOrNull { it.rule == MarkSettings.LOOKED_UP && it.start == found.start && it.end == found.end }
                ?.let { it.color to getString(R.string.preview_looked_up) }

    /**
     * The preview's line with as much as fits on it beside 🔊 and Anki's icon ([previewHeads]: the
     * mark's rule's name and the ranks, then the ranks, then the spelling's only, then none), rather than the line cut
     * short; all of it until it's laid out.
     */
    private fun fitPreviewHead() {
        val room = previewHead.width - previewHead.totalPaddingLeft - previewHead.totalPaddingRight
        previewHead.text = previewHeads.firstOrNull { room <= 0 || android.text.Layout.getDesiredWidth(it, previewHead.paint) <= room } ?: previewHeads.lastOrNull() ?: ""
    }

    /** A word's frequency rank in short and that in kana, as the results' rank tag has them: ▮480, ▮4.8k · 740㋕, ▮740㋕ */
    private fun shortRanks(rank: Int?, kanaRank: Int?): String =
        "▮" + listOfNotNull(rank?.let(::shortRank), kanaRank?.let { shortRank(it) + "㋕" }).joinToString(" · ")

    /** A frequency rank in short: 480, 4.8k, 12k */
    private fun shortRank(rank: Int): String = when {
        rank < 1000 -> rank.toString()
        rank < 10_000 -> String.format(java.util.Locale.ROOT, "%.1fk", rank / 1000.0).replace(".0k", "k")
        else -> "${rank / 1000}k"
    }

    /**
     * The tabs' icon, while the results show (the sheet pulled up) with more than one tab: the
     * tab chosen, as its flag or name, and how many results it has; 📚 and all of them for All.
     */
    private fun showTabsButton() {
        if (!::tabsButton.isInitialized) return
        val counts = resultTabs.toMap()
        val shown = resultTabs.isNotEmpty() && panelContent.visibility == View.VISIBLE && hasText && !editing && !joining
        tabsButton.visibility = if (shown) View.VISIBLE else View.GONE
        if (!shown) return
        val tab = selectedTab.takeIf { it in counts } ?: ""
        val count = counts[tab] ?: 0
        tabsButton.text = (if (tab.isEmpty()) "📚" else tabLabel(tab)) + " " + count
        tabsButton.contentDescription = getString(R.string.tabs_button, if (tab.isEmpty()) getString(R.string.tabs_all) else tab, count)
        tabsButton.tooltipText = tabsButton.contentDescription
    }

    /** A tab as its flag, for a language's (🇺🇸 for EN), else its name */
    private fun tabLabel(tab: String) = RustSetup.tabFlags(listOf(tab))[tab] ?: tab

    /** The results' tabs to choose from, each with how many results it has, the one chosen ticked */
    private fun showTabsMenu() {
        val menu = PopupMenu(this, tabsButton)
        val flags = RustSetup.tabFlags(resultTabs.map { it.first })
        for ((i, pair) in resultTabs.withIndex()) {
            val (tab, count) = pair
            val name = when {
                tab.isEmpty() -> "📚 " + getString(R.string.tabs_all)
                tab in flags -> flags.getValue(tab) + " " + tab
                else -> tab
            }
            menu.menu.add(0, i, i, "$name  $count").isChecked = tab == selectedTab
        }
        menu.menu.setGroupCheckable(0, true, true)
        menu.setOnMenuItemClickListener { item ->
            resultTabs.getOrNull(item.itemId)?.let { (tab, _) -> lookup.selectTab(tab) }
            true
        }
        menu.show()
    }

    /**
     * The preview's Anki button as the first result's card button is ([LookupSession.onCard]):
     * the word in Anki, the card with a ✓ in green, which opens its note, never ＋ Anki again or
     * Replace; not in it, ＋ and the outlined card, which adds it; while a card's added, or once it is, what that says.
     */
    private fun showPreviewAnki(label: String, enabled: Boolean, kind: String, inAnki: Boolean) {
        previewAnkiOpens = inAnki && kind != CARD_TEXT
        val icon = when {
            previewAnkiOpens -> R.drawable.ic_anki
            kind == CARD_ADD -> R.drawable.ic_anki_add
            else -> null
        }
        previewAnki.isEnabled = enabled || previewAnkiOpens
        previewAnki.alpha = if (previewAnki.isEnabled) 1f else 0.6f
        if (icon != null) {
            val drawable = getDrawable(icon)!!.mutate().apply {
                // In Anki: green, as the results' Open in Anki, apart from ＋'s accent
                setTint(if (previewAnkiOpens) android.graphics.Color.parseColor(IN_ANKI_COLOR) else themeColor(android.R.attr.colorAccent))
                val size = (26 * dp).toInt()
                setBounds(0, 0, size, size)
            }
            previewAnki.text = ""
            previewAnki.setCompoundDrawablesRelative(drawable, null, null, null)
            previewAnki.contentDescription = if (previewAnkiOpens) getString(R.string.anki_open) else label
            previewAnki.tooltipText = previewAnki.contentDescription
            val pad = (8 * dp).toInt()
            previewAnki.setPadding(pad, pad, pad, pad)
            previewAnki.background = themeDrawable(android.R.attr.selectableItemBackgroundBorderless)
        } else {
            previewAnki.text = label
            previewAnki.setCompoundDrawablesRelative(null, null, null, null)
            previewAnki.contentDescription = null
            previewAnki.tooltipText = null
            previewAnki.setPadding((12 * dp).toInt(), (6 * dp).toInt(), (12 * dp).toInt(), (6 * dp).toInt())
            previewAnki.background = GradientDrawable().apply {
                setStroke((1.5f * dp).toInt(), themeColor(android.R.attr.colorAccent))
                cornerRadius = 16 * dp
            }
        }
        previewAnki.visibility = if (previewSpeaker.visibility == View.VISIBLE) View.VISIBLE else View.GONE
    }

    /**
     * The preview's 🔊 as the results' ([DictionaryLookup.onAudio]): fainter while its recording
     * loads and when nothing can say the word, with a small ⚠ when it's text-to-speech for want of one
     */
    private fun showPreviewAudio(state: String) {
        previewSpeaker.text = SpannableStringBuilder("🔊").apply {
            if (state != "speech") return@apply
            val start = length
            append("⚠\uFE0E")
            for (span in listOf(RelativeSizeSpan(0.5f), SuperscriptSpan(), ForegroundColorSpan(Color.parseColor(WARNING_COLOR)))) {
                setSpan(span, start, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            }
        }
        previewSpeaker.contentDescription = getString(if (state == "speech") R.string.preview_audio_speech else R.string.preview_audio)
        previewSpeaker.tooltipText = previewSpeaker.contentDescription
        previewSpeaker.alpha = if (state == "loading" || state == "none") 0.4f else 1f
    }

    /** The preview with [text] instead of a word: nothing found, or looking it up */
    private fun showPreviewMessage(text: CharSequence) {
        previewHeads = listOf(text)
        previewHead.text = text
        brief.text = ""
        previewSpeaker.visibility = View.GONE
        previewAnki.visibility = View.GONE
    }

    private fun countShown() {
        slideCounts = false
        shownFound?.let { lookup.countLookedUp(it, captureGeneration) }
    }

    private fun showLookup(outcome: LookupOutcome) {
        shownFound = outcome as? LookupOutcome.Found
        // Until the new results say which tabs they have
        resultTabs = emptyList()
        showTabsButton()
        if (compact) briefOutcome = outcome
        when (outcome) {
            is LookupOutcome.Message -> {
                lookedUp = null
                showPreviewMessage(outcome.text)
                if (compact) return
                showResultsText(outcome.text)
            }
            is LookupOutcome.Found -> {
                lookedUp = outcome.start to outcome.end
                steppedTo = null
                // Select the matched word so Copy and Look up act on it. The selection only shows
                // while the text has focus, which it lacks when the tap was on a box.
                textView.requestFocus()
                val (start, end) = picked ?: (outcome.start to outcome.end)
                Selection.setSelection(textView.text as Spannable, start, end)
                highlightOnScreen(start, end)
                // The results and the translation once the finger is lifted, in the sheet pulled up or
                // not: its 🔊 and + Anki are theirs
                showBrief(outcome)
                if (compact) return
                showResults(resultsWebFrame)
                lookup.show(outcome)
            }
        }
        refreshTranslation()
    }

    /** What the translation strip translates: the panel's text (a box, boxes joined, or all boxes). Nothing while it shows the stats. */
    private fun translationSource(): String? =
        if (!hasText) null else textView.text.toString().trim().takeIf { it.isNotEmpty() }

    /** The text the box is in, for DeepL: all boxes' */
    private fun translationContext(): String? {
        if (!hasText) return null
        return allBoxesText().trim().takeIf { it != translationSource() }?.take(TRANSLATION_CONTEXT_MAX)
    }

    /** The translation strip for the panel's text now: hidden until Translate is tapped, unless translating is automatic */
    private fun refreshTranslation() = translation.refresh()

    /** The text of all boxes, a line each, the same line once where boxes repeat it; as corrected, if it was. */
    private fun allBoxesText(): String {
        editedAll?.let { return it }
        return boxTexts().joinToString("\n")
    }

    /** All boxes' texts, the same once where boxes one after the other repeat it */
    private fun boxTexts(): List<String> {
        val texts = mutableListOf<String>()
        for (block in overlay.blocks) if (texts.lastOrNull() != block.text) texts += block.text
        return texts
    }

    /** Where each box's text ends in [allBoxesText] as the boxes have it */
    private fun boxEnds(): List<Int> {
        var at = -1
        return boxTexts().map { text -> (at + 1 + text.length).also { at = it } }
    }

    private fun showResultsText(text: CharSequence) {
        resultsList.removeAllViews()
        resultsList.addView(TextView(this).apply {
            setTextIsSelectable(true)
            textSize = 16f
            this.text = text
        })
        showResults(resultsScroll)
        resultsScroll.scrollTo(0, 0)
    }

    /**
     * Under the panel's text: [results] (the results, or a message instead), or neither if null.
     * Not while boxes are being joined, which leaves the panel small, off the boxes to tap; they
     * show once that's done.
     */
    private fun showResults(results: View?) {
        resultsShown = results
        resultsWebFrame.visibility = if (results === resultsWebFrame && !joining) View.VISIBLE else View.GONE
        resultsScroll.visibility = if (results === resultsScroll && !joining) View.VISIBLE else View.GONE
    }

    /** Marks the matched characters in the box over the app too, where their positions are known. */
    private fun highlightOnScreen(start: Int, end: Int) {
        overlay.highlight = shownBlock?.let { OverlayView.Highlight(it.lineRects(start, end), it.isVertical()) }
        showHandles()
        placeSheet()
    }

    /** The app's name, e.g. for the card's {document-title}; the package name if it can't be read. */
    private fun appLabel(packageName: String?): String {
        if (packageName == null) return ""
        return runCatching { packageManager.getApplicationLabel(packageManager.getApplicationInfo(packageName, 0)).toString() }
            .getOrDefault(packageName)
    }

    /** Where the badge was dragged to for the app the overlay is over, if anywhere */
    private fun loadPlaces() {
        badgePlace = CaptureStore.sourcePackage?.let(places::badge)
    }

    /** The room the badge and the panel have: the screen, clear of the system bars */
    private fun room(): Rect {
        val margin = (8 * dp).toInt()
        val screen = windowManager.currentWindowMetrics.bounds
        val width = root.width.takeIf { it > 0 } ?: screen.width()
        val height = root.height.takeIf { it > 0 } ?: screen.height()
        return Rect(systemBars.left + margin, systemBars.top + margin, width - systemBars.right - margin, height - systemBars.bottom - margin)
    }

    /** The panel across the bottom of the screen, above the navigation bar, the badge where it goes; not while one is being dragged. */
    private fun place() {
        if (dragging) return
        panel.layoutParams = FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.TOP).apply {
            setMargins(systemBars.left, systemBars.top, systemBars.right, systemBars.bottom)
        }
        positionPanel()
        placeBadge()
    }

    /** How far down the panel goes: to the bottom; to the top while its text is corrected, above the keyboard */
    private fun panelY(): Float {
        if (editing) return (8 * dp)
        val height = root.height.takeIf { it > 0 } ?: windowManager.currentWindowMetrics.bounds.height()
        return maxOf(0, height - systemBars.bottom - systemBars.top - panel.height).toFloat()
    }

    private fun positionPanel() {
        if (dragging) return
        panel.animate().cancel()
        panel.translationY = panelY()
        placeSheet()
    }

    /**
     * [view] (the sheet's handle, its short preview) dragged, or the results pulled down at their top: the sheet follows the finger down,
     * and a little up; let go far enough, it's pulled up to all of it ([setSheetFull]), or slid
     * down a step, from all of it to the word in short, from that closed (back to the round
     * button, as Back is).
     */
    private fun sheetDraggable(view: View, onDown: (x: Float, y: Float) -> Unit = { _, _ -> }) {
        view.draggable(onStart = ::dragSheetStart, onDrag = { _, dy -> dragSheetTo(dy) }, onDrop = ::dragSheetEnd, onDown = onDown)
    }

    /** How far the sheet started from, and how far it's been dragged ([sheetDraggable], or the results pulled down at their top) */
    private var sheetDragFrom = 0f
    private var sheetDragged = 0f

    private fun dragSheetStart() {
        dragging = true
        panel.animate().cancel()
        sheetDragFrom = panel.translationY
        sheetDragged = 0f
    }

    private fun dragSheetTo(dy: Float) {
        sheetDragged = dy
        panel.translationY = sheetDragFrom + if (dy > 0) dy else dy / 4
    }

    private fun dragSheetEnd() {
        dragging = false
        val moved = sheetDragged
        val step = SHEET_STEP_DP * dp
        // Its height changes with what it shows, and it's placed for that once laid out ([positionPanel])
        when {
            moved < -step && hasText && !sheetFull -> setSheetFull(true)
            moved > step && sheetFull && hasText && !editing -> setSheetFull(false)
            moved > step -> return panel.animate().translationY(root.height.toFloat()).setDuration(150).withEndAction {
                if (hasText) showHint() else closeStats()
                positionPanel()
            }.start()
            else -> return panel.animate().translationY(panelY()).setDuration(150).withEndAction { placeSheet() }.start()
        }
        panel.post { if (!dragging) positionPanel() }
    }

    /** Pulled up ([on]): the box's text, its translation and all results, for this word and the next; else the word in short */
    private fun setSheetFull(on: Boolean) {
        if (!hasText) return
        sheetFull = on
        sheetFullBeforeAll = null
        placeSheet()
    }

    /**
     * The sheet as it is now: a box's icons, then its word in short, or pulled up (or while its
     * text is corrected, or the stats show) the box's text, its translation and the results; and
     * the frozen screen moved up so the box tapped shows above it ([liftScreen]).
     */
    private fun placeSheet() {
        if (!::preview.isInitialized) return
        val full = !hasText || editing || (sheetFull && !compact)
        panelContent.visibility = if (full) View.VISIBLE else View.GONE
        showTabsButton()
        preview.visibility = if (!full && hasText) View.VISIBLE else View.GONE
        actions.visibility = if (hasText && !editing) View.VISIBLE else View.GONE
        liftScreen()
    }

    /**
     * The frozen screen moved up just so far that the box tapped (its word, with its handles)
     * shows above the sheet, not further than puts it at the top; back down without a box. While
     * the sheet is open, a finger outside the boxes moves it further ([OverlayView.maxLift]).
     */
    private fun liftScreen() {
        val block = shownBlock
        val open = hasText && block != null && overlay.frozen != null && panel.visibility == View.VISIBLE && !editing && panel.height > 0
        overlay.maxLift = if (open) root.height * MAX_LIFT else 0f
        if (!open) return animateLift(0f)
        val lines = overlay.highlight?.lines.orEmpty()
        val area = if (lines.isEmpty()) Rect(block!!.bounds) else Rect().also { r -> lines.forEach { r.union(it.left.toInt(), it.top.toInt(), it.right.toInt(), it.bottom.toInt()) } }
        val at = IntArray(2).also(root::getLocationOnScreen)
        // Where it is on the screen as it is, not moved up
        val shown = overlay.shown(area).apply { offset(-at[0], -at[1] + overlay.lift.toInt()) }
        val gap = (12 * dp).toInt() + if (overlay.handles) (2 * OverlayView.HANDLE_KNOB * dp).toInt() else 0
        val sheetTop = panel.top + panelY()
        val most = (shown.top - room().top).toFloat().coerceAtLeast(0f)
        animateLift((shown.bottom + gap - sheetTop).coerceIn(0f, most))
    }

    private fun animateLift(to: Float) {
        val from = overlay.lift
        if (abs(to - from) < 1f) return
        liftAnimation?.cancel()
        liftAnimation = ValueAnimator.ofFloat(from, to).apply {
            duration = 200
            addUpdateListener { overlay.lift = it.animatedValue as Float }
            start()
        }
    }

    /** The badge's place in the room, in pixels: where it was dragged to for the app, else where it hides the least */
    private fun badgeXY(): Pair<Float, Float> {
        val room = room()
        val size = OverlayBadge.SIZE_DP * dp
        // Bottom right, where the thumb is, until it's dragged elsewhere
        val (fx, fy) = badgePlace ?: (1f to 1f)
        return room.left + fx * (room.width() - size) to room.top + fy * (room.height() - size)
    }

    private fun placeBadge() {
        if (dragging) return
        val (x, y) = badgeXY()
        badge.x = x
        badge.y = y
        placeTray()
    }

    private fun setBadgePlace(place: Pair<Float, Float>?) {
        badgePlace = place
        CaptureStore.sourcePackage?.let { places.setBadge(it, place) }
        val (x, y) = badgeXY()
        badge.animate().x(x).y(y).setDuration(150).setUpdateListener { placeTray() }.start()
    }

    /** The panel while a box's text (or the stats) shows; the badge while no box's does, with its icons beside it. */
    private fun showPanelOrBadge() {
        panel.visibility = if (hasText || statsShown) View.VISIBLE else View.GONE
        badge.visibility = if (hasText) View.GONE else View.VISIBLE
        val trayShown = !hasText
        if (trayShown && tray.visibility != View.VISIBLE) scrollTrayHome()
        tray.visibility = if (trayShown) View.VISIBLE else View.GONE
        // One shape with its tray, without a shadow over it
        badge.outlineProvider = if (tray.visibility == View.VISIBLE) null else ViewOutlineProvider.BACKGROUND
    }

    /**
     * No box shown: the round button, with its icons beside it, and the stats in the
     * panel if they're asked for; nothing else covers the screen.
     */
    private fun showHint() {
        setJoining(false)
        overlay.selected = null
        if (statsShown) setPanelText(statsText(), isText = false)
        else setPanelText("", isText = false)
        updateBadge()
        placeBadge()
        showTray()
    }

    /**
     * The round button's icons that apply here, in a row from it ([placeTray]): those that switch
     * something on shown on while it is. Holding one shows its name.
     */
    private fun showTray() {
        val screenshot = CaptureStore.screenshot != null
        // The most used next to the round button, the rest as the row scrolls on
        val shown = buildList {
            add(translateButton)
            add(wordsButton)
            if (marksAvailable) add(marksButton)
            add(furiganaButton)
            add(allButton)
            if (screenshot) add(readAreaButton)
            // Not on the lock screen ([locked]), nor Profile
            if (CaptureStore.replay == null && !locked()) add(saveButton)
            if (canCaptureAgain()) add(captureAgainButton)
            if (screenshot) add(ocrOnlyButton)
            add(statsButton)
            if (sourceApp() != null && !locked()) add(profileButton)
            if (CaptureStore.replay != null) add(compareButton)
        }
        showTranslateIcon()
        val marks = MarkSettings(this)
        showToggle(furiganaButton, marks.furiganaOnScreen, R.string.furigana_button, R.string.furigana_button)
        showToggle(wordsButton, marks.wordsOnScreen, R.string.words_button, R.string.words_button)
        showToggle(marksButton, marks.marksOnScreen(CaptureStore.sourcePackage), R.string.marks_button, R.string.marks_button)
        showToggle(ocrOnlyButton, ocrOnly(), R.string.ocr_only, R.string.ocr_only)
        showToggle(compareButton, comparing, R.string.compare, R.string.compare_off)
        showToggle(statsButton, statsShown, R.string.stats_button, R.string.stats_button)
        val saved = savedFile != null || pendingSave
        saveButton.setImageResource(if (savedFile != null) R.drawable.ic_saved else R.drawable.ic_saved_screens)
        showToggle(saveButton, saved, R.string.save_screen, R.string.save_screen_undo)
        if (shown != trayIcons) {
            trayIcons = shown
            trayLaidOut = null
        }
        showPanelOrBadge()
        placeTray()
    }

    /**
     * The tray with the round button at its end, its icons in a single row from it, left of it
     * or, with the round button on the left of the screen, right of it. Its icons are smaller
     * where they wouldn't fit.
     */
    private fun placeTray() {
        if (tray.visibility != View.VISIBLE) return
        val room = room()
        val size = badge.width.takeIf { it > 0 } ?: (OverlayBadge.SIZE_DP * dp).toInt()
        val left = badge.x - room.left
        val right = room.right - badge.x - size
        val side = if (left >= right) Gravity.LEFT else Gravity.RIGHT
        val space = maxOf(left, right)
        val icon = ((space - 4 * dp) / TRAY_VISIBLE).coerceIn(TRAY_ICON_MIN_DP * dp, TRAY_ICON_DP * dp).toInt()
        if (trayLaidOut != side to icon) {
            trayLaidOut = side to icon
            layOutTray(side, size, icon)
        }
        tray.measure(View.MeasureSpec.UNSPECIFIED, View.MeasureSpec.UNSPECIFIED)
        val x = if (side == Gravity.LEFT) badge.x + size - tray.measuredWidth else badge.x
        tray.x = x.coerceIn(room.left.toFloat(), maxOf(room.left, room.right - tray.measuredWidth).toFloat())
        tray.y = badge.y
    }

    /**
     * The tray's icons, [icon] pixels each, in a row from the round button ([size] pixels, under
     * its end) toward [side], the first nearest: [TRAY_VISIBLE] of them showing, whole, and the
     * rest as the row is scrolled, fading where it goes on. Scrolled as far from the round button
     * as it was, so an icon tapped that changes which icons there are stays where it was.
     */
    private fun layOutTray(side: Int, size: Int, icon: Int) {
        tray.removeAllViews()
        tray.orientation = LinearLayout.HORIZONTAL
        val away = side == Gravity.RIGHT
        val end = (size - icon) / 2 // the last icon as far from the tray's far end as from its sides
        tray.setPadding(if (away) 0 else end, 0, if (away) end else 0, 0)
        val row = LinearLayout(this).apply { gravity = Gravity.CENTER }
        for (view in if (away) trayIcons else trayIcons.reversed()) {
            (view.parent as? ViewGroup)?.removeView(view)
            row.addView(view, LinearLayout.LayoutParams(icon, icon))
        }
        val scroller = HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
            isHorizontalFadingEdgeEnabled = true
            overScrollMode = View.OVER_SCROLL_NEVER
            setFadingEdgeLength(icon / 2)
            addView(row)
        }
        val length = icon * minOf(TRAY_VISIBLE, trayIcons.size)
        val roundButton = View(this)
        // The tray as thick as the round button, which ends it
        val parts = listOf(roundButton to LinearLayout.LayoutParams(size, size), scroller to LinearLayout.LayoutParams(length, size))
        for ((view, params) in if (away) parts else parts.reversed()) tray.addView(view, params)
        trayScroll = scroller
        trayAway = away
        scrollTray(trayFromHome)
    }

    /** The tray's row scrolled back to the round button, the most used icons showing */
    private fun scrollTrayHome() {
        trayFromHome = 0
        scrollTray(0)
    }

    /** The tray's row scrolled [fromHome] pixels from the round button, once it's laid out; then how far it's scrolled is kept as it's scrolled */
    private fun scrollTray(fromHome: Int) {
        val scroller = trayScroll ?: return
        scroller.setOnScrollChangeListener(null)
        scroller.post {
            if (scroller !== trayScroll) return@post
            val most = maxOf(0, (scroller.getChildAt(0)?.width ?: 0) - scroller.width)
            fun toHome(x: Int) = if (trayAway) x else most - x
            scroller.scrollTo(toHome(fromHome.coerceIn(0, most)), 0)
            trayFromHome = toHome(scroller.scrollX)
            scroller.setOnScrollChangeListener { _, x, _, _, _ -> trayFromHome = toHome(x) }
        }
    }

    /** Furigana, tapped: over the screen's text or not, a box's text as it was ([showFuriganaMenu]); held, its menu */
    private fun toggleFurigana() {
        val settings = MarkSettings(this)
        settings.furiganaOnScreen = !settings.furiganaOnScreen
        refreshReadings()
        showTray()
    }

    /** Brackets, tapped: under the screen's words or not, a box's text as it was ([showWordsMenu]); held, its menu */
    private fun toggleWords() {
        val settings = MarkSettings(this)
        settings.wordsOnScreen = !settings.wordsOnScreen
        refreshReadings()
        showTray()
    }

    /**
     * Marks, tapped: off over the screen, a box's text and the round button's ring keeping them;
     * or on, as they were ([MarkSettings.onScreenWhenOn]), marking switched on (here too) if it
     * was off. Held, its menu.
     */
    private fun toggleMarks() {
        val settings = MarkSettings(this)
        val app = CaptureStore.sourcePackage
        if (settings.marksOnScreen(app)) {
            settings.onScreenWhenOn = settings.onScreen
            settings.onScreen = MarkSettings.ON_SCREEN_NONE
            overlay.marksOnScreen = MarkSettings.ON_SCREEN_NONE
            showTray()
            return
        }
        if (settings.onScreen == MarkSettings.ON_SCREEN_NONE) settings.onScreen = settings.onScreenWhenOn
        overlay.marksOnScreen = settings.onScreen
        if (settings.isOffFor(app)) {
            settings.enabled = true
            if (app != null) settings.setOffFor(app, false)
            refreshMarks()
        }
        showTray()
    }

    /** Whether the round button is in the bottom half: the stats and the Undo bar go to the other side, away from it and its icons */
    private fun badgeBelow(): Boolean {
        val size = OverlayBadge.SIZE_DP * dp
        return badge.y + size / 2 > room().exactCenterY()
    }

    /** Stats, on the round button: shown in the panel, or closed */
    private fun toggleStats() {
        statsShown = !statsShown
        showHint()
    }

    /**
     * What the round button sums up, in full: the boxes and where they're from, the characters
     * in them and how many are marked (with each rule's share), how the screen was read, a saved
     * screen's date and what changed since, the profile, boxes hidden, and Compare's counts.
     */
    private fun statsText(): CharSequence {
        val blocks = overlay.blocks
        val count = blocks.size
        val boxes = when {
            count == 0 && scanning -> getString(R.string.hint_none_scanning)
            count == 0 -> getString(R.string.hint_none)
            else -> {
                // Where they're from, those there are
                val from = listOf(
                    R.string.stats_from_app to blocks.count { !it.ocr },
                    R.string.stats_from_ocr to blocks.count { it.ocr && it.area == null },
                    R.string.stats_from_areas to blocks.count { it.area != null },
                ).filter { it.second > 0 }.joinToString(", ") { (label, n) -> getString(label, n) }
                listOfNotNull(
                    resources.getQuantityString(R.plurals.stats_boxes, count, count) + ": " + from,
                    getString(R.string.stats_scanning).takeIf { scanning },
                ).joinToString(" · ")
            }
        }
        val characters = blocks.sumOf { block -> block.text.count(Japanese::isJapanese) }
        val read = getString(
            when {
                CaptureStore.picture -> R.string.stats_read_picture
                ocrOnly() -> R.string.stats_read_ocr_only
                CaptureStore.screenshot == null -> R.string.stats_read_app
                CaptureStore.via == CaptureStore.VIA_ASSISTANT -> R.string.stats_read_assistant
                else -> R.string.stats_read_both
            },
        ) + (ocrMillis?.let { " · " + getString(R.string.stats_ocr_time, it / 1000.0) } ?: "")
        val replay = CaptureStore.replay?.let { replay ->
            val saved = replay.saved
            val appBoxes = blocks.count { !it.ocr }
            listOfNotNull(
                getString(R.string.replay_hint, saved.appLabel ?: "?", DateUtils.formatDateTime(this, saved.savedAt.toInstant().toEpochMilli(), DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_TIME)),
                when {
                    !replay.reread -> getString(R.string.replay_as_saved)
                    appBoxes != replay.savedBoxes -> getString(R.string.replay_changed, replay.savedBoxes, appBoxes)
                    else -> null
                },
            ).joinToString(" · ")
        }
        // With more than one profile, which one's settings the overlay uses here
        val profiles = Profiles(this)
        val profileName = profiles.list().takeIf { it.size > 1 }?.let { getString(R.string.profile_subtitle, profiles.get(profile.profile)?.name) }
        val hidden = fixes.removed.size.takeIf { it > 0 }?.let { resources.getQuantityString(R.plurals.stats_hidden, it, it) }
        val lines = listOfNotNull(
            boxes,
            resources.getQuantityString(R.plurals.stats_characters, characters, characters).takeIf { count > 0 },
        )
        val out = SpannableStringBuilder(withCoverage(lines.joinToString("\n")))
        for (line in listOfNotNull(read, replay, profileName, hidden, comparisonText())) out.append('\n').append(line)
        return out
    }

    /** The badge with the boxes now, how much of them is marked, and whether images are read or boxes translated */
    private fun updateBadge() {
        val count = overlay.blocks.size
        val stats = markStats?.takeIf { marksAvailable && it.total > 0 }
        badge.show(
            percent = stats?.let { percent(it.rules.sumOf { rule -> rule.chars }, it.total) },
            boxes = count,
            segments = stats?.let { s -> s.rules.map { OverlayBadge.Segment(it.color, it.chars.toFloat() / s.total) } }.orEmpty(),
            scanning = scanning || translatingTexts.isNotEmpty(),
            ocrOnly = ocrOnly(),
        )
        val text = badgeText(count)
        val kept = KeptButton.kept(this)
        badge.contentDescription = getString(if (kept) R.string.badge_actions_kept else R.string.badge_actions, text)
        rowBadge.show(
            percent = stats?.let { percent(it.rules.sumOf { rule -> rule.chars }, it.total) },
            boxes = count,
            segments = stats?.let { s -> s.rules.map { OverlayBadge.Segment(it.color, it.chars.toFloat() / s.total) } }.orEmpty(),
            scanning = scanning || translatingTexts.isNotEmpty(),
            ocrOnly = ocrOnly(),
        )
        rowBadge.contentDescription = getString(if (kept) R.string.row_badge_kept else R.string.row_badge, text)
        showTranslateIcon()
    }

    /** [button], which switches something on and off, shown [on] in a circle of the accent colour, saying what a tap does */
    private fun showToggle(button: ImageButton, on: Boolean, offLabel: Int, onLabel: Int) {
        button.contentDescription = getString(if (on) onLabel else offLabel)
        button.tooltipText = button.contentDescription
        button.background = if (on) {
            GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(themeColor(android.R.attr.colorAccent) and 0x00FFFFFF or 0x33000000)
            }
        } else themeDrawable(android.R.attr.selectableItemBackgroundBorderless)
    }

    /**
     * 文A as the screen's translation is: on while it's translated, with a hollow sparkle and a
     * ring filling as LFM2's translations come in ([screenLfm2]), a filled sparkle once they're all there.
     */
    private fun showTranslateIcon() {
        if (!::translateButton.isInitialized) return
        showToggle(translateButton, screenTranslating, R.string.translate_screen, R.string.translate_screen_off)
        val lfm2 = screenLfm2()
        translateIcon.sparkle = when {
            lfm2 == null -> TranslateIcon.Sparkle.NONE
            lfm2 < 1f -> TranslateIcon.Sparkle.HOLLOW
            else -> TranslateIcon.Sparkle.FILLED
        }
        if (lfm2 != null && lfm2 < 1f) {
            translateButton.background = LayerDrawable(arrayOf(translateButton.background, TranslateIcon.Ring(themeColor(android.R.attr.colorAccent), lfm2, 1.5f * dp)))
        }
    }

    /**
     * How far LFM2's translations have come on the translated screen, 0 to 1; null if it isn't
     * translated, or shows only the services'. With 文A held, of every box shown; tapped, of those
     * Firefox's models translated and LFM2 is translating in the background ([translateInBackground]),
     * which take their place as they come: the sentences, as labels stay Firefox's.
     */
    private fun screenLfm2(): Float? {
        if (!screenTranslating) return null
        val shown = overlay.blocks.map { it.text }.distinct().filter { translatedBoxes.shows(it) && it !in untranslated }
        val coming = if (screenSlowly) shown else synchronized(backgroundQueue) {
            shown.filter { text ->
                val source = ScreenTranslation.source(text)
                screenTranslatedBy[text].let { it == "lfm2" || it == "firefox" && source in backgroundAsked && source !in backgroundFailed }
            }
        }
        if (coming.isEmpty()) return null
        return coming.count { screenTranslatedBy[it] == "lfm2" }.toFloat() / coming.size
    }

    /** The hint in short, for TalkBack: the boxes found (or that there are none yet) and how much of their text is marked. */
    private fun badgeText(count: Int): String {
        val parts = mutableListOf(
            when {
                count > 0 -> resources.getQuantityString(R.plurals.chip_boxes, count, count) + if (scanning) "…" else ""
                scanning -> getString(R.string.hint_none_scanning)
                else -> getString(R.string.hint_none)
            },
        )
        val stats = markStats
        if (marksAvailable && stats != null && stats.total > 0) {
            parts += getString(R.string.chip_marked, percent(stats.rules.sumOf { it.chars }, stats.total))
        }
        if (screenTranslating) {
            parts += getString(
                when {
                    translatingTexts.isNotEmpty() -> if (screenSlowly) R.string.chip_translating_lfm2 else R.string.chip_translating
                    screenSlowly || screenLfm2() == 1f -> R.string.chip_translated_lfm2
                    else -> R.string.chip_translated
                },
            )
        } else if (translatingTexts.isNotEmpty()) parts += getString(if (screenTranslationsSlowly) R.string.chip_translating_lfm2 else R.string.chip_translating)
        return parts.joinToString(" · ")
    }

    /**
     * The hint plus how much of the screen's Japanese text is marked, in characters, as AnkiMark's
     * popup shows it for a page: in total with its number of different words (notes), then a line
     * per rule with its colour, name, words and share, and the words marked as looked up often.
     */
    private fun withCoverage(hint: String): CharSequence {
        val stats = markStats
        val out = SpannableStringBuilder(hint)
        fun swatch(color: Int) {
            val start = out.length
            out.append("■")
            out.setSpan(ForegroundColorSpan(color), start, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            out.append(" ")
        }
        if (marksAvailable) {
            out.append('\n')
            when {
                stats == null -> out.append(getString(R.string.marks_off_here))
                stats.total == 0 -> out.append(getString(R.string.marks_none))
                else -> {
                    val known = stats.rules.sumOf { it.chars }
                    out.append(getString(R.string.marks_coverage, percent(known, stats.total), stats.unique))
                    for (rule in stats.rules) {
                        out.append('\n')
                        swatch(rule.color)
                        val words = resources.getQuantityString(R.plurals.marks_rule_words, rule.words, rule.words)
                        out.append(getString(R.string.marks_rule_share, rule.name, words, percent(rule.chars, stats.total)))
                    }
                }
            }
        }
        // The words you keep looking up that aren't in Anki, whether Anki is set up or not
        stats?.lookedUp?.let { lookedUp ->
            out.append('\n')
            swatch(lookedUp.color)
            out.append(getString(R.string.marks_looked_up_short, lookedUp.words))
        }
        return out
    }

    private fun percent(part: Int, total: Int): String {
        val p = part * 100.0 / total
        return if (p > 0 && p < 1) "<1%" else "${Math.round(p)}%"
    }

    /**
     * Per enabled rule that marks any: its name, colour, the Japanese characters it marks and its different words (notes);
     * [lookedUp]: the words marked as looked up often (not in Anki), if any.
     */
    private class MarkStats(val total: Int, val unique: Int, val rules: List<RuleStats>, val lookedUp: LookedUpStats?)

    private class RuleStats(val name: String, val color: Int, val chars: Int, val words: Int)

    /** The words marked as looked up often enough ([MarkSettings.lookedUpMin]) */
    private class LookedUpStats(val color: Int, val words: Int)

    /**
     * Finds the words from Anki in every box (off the main thread: the word list may need
     * reading first), then marks them on screen and in the panel.
     */
    private fun refreshMarks() {
        refreshReadings()
        refreshScreenTranslation()
        val generation = ++markGeneration
        val blocks = overlay.blocks
        val app = CaptureStore.sourcePackage
        marker.execute {
            val settings = MarkSettings(this)
            val available = KnownWords.syncInfo(this) != null
            val found = if (settings.isOffFor(app)) null else KnownWords.find(this, blocks.map { it.text })
            val rules = settings.rules.filter { it.enabled }
            val colors = settings.markColors
            val marks = mutableListOf<OverlayView.Mark>()
            var stats: MarkStats? = null
            if (found != null) {
                val chars = HashMap<String, Int>()
                val notes = HashMap<String, MutableSet<Long>>()
                val lookedUp = HashSet<String>()
                for ((block, matches) in blocks.zip(found)) {
                    val vertical = block.isVertical()
                    var before: RectF? = null
                    for (m in matches) {
                        val rule = m.ruleId
                        if (rule == MarkSettings.LOOKED_UP) {
                            lookedUp += m.word
                        } else {
                            chars[rule] = (chars[rule] ?: 0) + block.text.substring(m.start, m.end).count(Japanese::isJapanese)
                            notes.getOrPut(rule) { HashSet() } += m.noteId
                        }
                        val lines = block.lineRects(m.start, m.end)
                        val first = lines.firstOrNull()
                        // Overlapping, the marks' gap wouldn't show
                        if (first != null) before?.let { last ->
                            TextLines.border(last.boxF(), first.boxF(), vertical)?.let { border ->
                                if (vertical) last.bottom = border else last.right = border
                                if (vertical) first.top = border else first.left = border
                            }
                        }
                        before = lines.lastOrNull()
                        if (lines.isNotEmpty()) marks += OverlayView.Mark(lines, colors[rule] ?: continue, block, vertical)
                    }
                }
                stats = MarkStats(
                    total = blocks.sumOf { block -> block.text.count(Japanese::isJapanese) },
                    unique = notes.values.flatten().toSet().size,
                    rules = rules.filter { (chars[it.id] ?: 0) > 0 }.map { RuleStats(it.name, it.argb, chars.getValue(it.id), notes.getValue(it.id).size) },
                    lookedUp = lookedUp.takeIf { it.isNotEmpty() }?.let { LookedUpStats(colors.getValue(MarkSettings.LOOKED_UP), it.size) },
                )
            }
            val style = MarkStyle.of(settings)
            val onScreen = settings.onScreen
            runOnUiThread {
                if (generation != markGeneration || isDestroyed) return@runOnUiThread
                marksAvailable = available
                markStats = stats
                overlay.markStyle = style
                overlay.marksOnScreen = onScreen
                overlay.marks = marks
                if (hasText) markPanel() else showHint()
            }
        }
    }

    /**
     * The overlay's furigana and words bracketed one by one, as Furigana and Brackets say
     * ([MarkSettings.furiganaOnScreen], [MarkSettings.wordsOnScreen]): each box with character positions
     * split into words, one box after the other so a tap's lookup needn't wait for all, then
     * the readings over their kanji, but those of the words you have in Anki (if only for the
     * others) and where the page has its own (a web page's <ruby>).
     */
    private fun refreshReadings() {
        val generation = ++readingGeneration
        val settings = MarkSettings(this)
        val mode = settings.furigana
        val furigana = settings.furiganaOnScreen
        val split = settings.wordsOnScreen
        if (!furigana && !split) {
            overlay.readings = emptyList()
            overlay.words = emptyList()
            return
        }
        val blocks = overlay.blocks.filter { it.characters != null && it.hasJapanese() }
        val app = CaptureStore.sourcePackage
        fun show() = marker.execute {
            val allReadings = !furigana || mode != MarkSettings.FURIGANA_UNKNOWN || settings.isOffFor(app)
            val found = if (allReadings) null else KnownWords.find(this, blocks.map { it.text })
            val readings = mutableListOf<OverlayView.Reading>()
            val words = mutableListOf<OverlayView.Word>()
            for ((i, block) in blocks.withIndex()) {
                val segments = parsed[block.text] ?: continue
                val known = found?.get(i).orEmpty().filter { it.ruleId != MarkSettings.LOOKED_UP }.map { it.start until it.end }
                val screen = RustScreen.words(segments, known, block.textRubies())
                val vertical = block.isVertical()
                if (furigana) {
                    for (ruby in screen.rubies) block.lineRects(ruby.start, ruby.end).takeIf { it.isNotEmpty() }?.let { readings += OverlayView.Reading(it, ruby.reading, vertical) }
                }
                if (split) for (word in screen.words) block.lineRects(word.first, word.last + 1).takeIf { it.isNotEmpty() }?.let { words += OverlayView.Word(it, vertical) }
            }
            runOnUiThread {
                if (generation != readingGeneration || isDestroyed) return@runOnUiThread
                overlay.readings = readings
                overlay.words = words
            }
        }
        val texts = blocks.map { it.text }.distinct().filter { it !in parsed }
        fun parseFrom(i: Int) {
            if (generation != readingGeneration || isDestroyed) return
            if (i == texts.size) return show()
            lookup.parse(texts[i]) { words ->
                parsed[texts[i]] = words
                parseFrom(i + 1)
            }
        }
        // The readings there are already, while the rest are found
        if (texts.isNotEmpty() && texts.size < blocks.size) show()
        parseFrom(0)
    }

    /** Furigana and words in the panel's text as Furigana and Brackets say for it ([MarkSettings.furiganaInText], [MarkSettings.wordsInText]), the page's own readings too */
    private fun panelReadings() {
        val text = textView.text.toString()
        val settings = MarkSettings(this)
        val mode = settings.furigana
        val furigana = settings.furiganaInText
        val split = settings.wordsInText
        textView.furigana = hasText && furigana
        textView.splitWords = hasText && split
        if (!hasText || text != panelReadingsFor) {
            textView.rubies = emptyList()
            textView.words = emptyList()
            panelReadingsFor = null
        }
        if (!hasText || (!furigana && !split)) return
        val given = shownBlock?.textRubies().orEmpty()
        val app = CaptureStore.sourcePackage
        lookup.parse(text) { segments ->
            marker.execute {
                val allReadings = !furigana || mode != MarkSettings.FURIGANA_UNKNOWN || settings.isOffFor(app)
                val found = if (allReadings) null else KnownWords.find(this, listOf(text))?.single()
                val known = found.orEmpty().filter { it.ruleId != MarkSettings.LOOKED_UP }.map { it.start until it.end }
                val screen = RustScreen.words(segments, known, given)
                runOnUiThread {
                    if (isDestroyed || !hasText || textView.text.toString() != text) return@runOnUiThread
                    // The page's own readings, which the panel doesn't show otherwise
                    textView.rubies = if (!furigana) emptyList()
                    else (given + screen.rubies).map { MarkedTextView.Ruby(it.start, it.end, it.reading) }
                    textView.words = if (split) screen.words else emptyList()
                    panelReadingsFor = text
                }
            }
        }
    }

    /** Furigana held: which ([MarkSettings.FURIGANA_MODES]), and whether a box's text has them, each applied right away */
    private fun showFuriganaMenu() {
        val settings = MarkSettings(this)
        val content = menuContent()
        val labels = mapOf(
            MarkSettings.FURIGANA_UNKNOWN to R.string.furigana_unknown,
            MarkSettings.FURIGANA_ALL to R.string.furigana_all,
        )
        val group = RadioGroup(this)
        for ((mode, label) in labels) {
            group.addView(RadioButton(this).apply {
                id = View.generateViewId()
                setText(label)
                isChecked = settings.furigana == mode
                setOnCheckedChangeListener { _, on ->
                    if (!on) return@setOnCheckedChangeListener
                    settings.furigana = mode
                    refreshReadings()
                    panelReadings()
                }
            })
        }
        content.addView(group)
        content.addView(CheckBox(this).apply {
            setText(R.string.furigana_on_screen)
            isChecked = settings.furiganaOnScreen
            setOnCheckedChangeListener { _, on ->
                settings.furiganaOnScreen = on
                refreshReadings()
                showTray()
            }
        })
        content.addView(CheckBox(this).apply {
            setText(R.string.in_box_text)
            isChecked = settings.furiganaInText
            setOnCheckedChangeListener { _, on ->
                settings.furiganaInText = on
                panelReadings()
            }
        })
        AlertDialog.Builder(this)
            .setTitle(R.string.furigana_button)
            .setView(content)
            .setPositiveButton(R.string.done, null)
            .show()
    }

    /** Brackets held: whether the screen's words and a box's text's are bracketed one by one, each applied right away */
    private fun showWordsMenu() {
        val settings = MarkSettings(this)
        val content = menuContent()
        content.addView(CheckBox(this).apply {
            setText(R.string.words_on_screen)
            isChecked = settings.wordsOnScreen
            setOnCheckedChangeListener { _, on ->
                settings.wordsOnScreen = on
                refreshReadings()
                showTray()
            }
        })
        content.addView(CheckBox(this).apply {
            setText(R.string.in_box_text)
            isChecked = settings.wordsInText
            setOnCheckedChangeListener { _, on ->
                settings.wordsInText = on
                panelReadings()
            }
        })
        AlertDialog.Builder(this)
            .setTitle(R.string.words_button)
            .setView(content)
            .setPositiveButton(R.string.done, null)
            .show()
    }

    /** A round button icon's menu's column of switches */
    private fun menuContent() = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        val pad = (20 * dp).toInt()
        setPadding(pad, (8 * dp).toInt(), pad, 0)
    }

    /** Marks the words from Anki in the panel's text too, which also covers boxes without character positions. */
    private fun markPanel() {
        val text = textView.text.toString()
        // Kept while they're found again for the same text, so they don't flash
        if (!hasText || text != panelMarksFor) {
            textView.marks = emptyList()
            panelMarksFor = null
        }
        if (!hasText) return
        val app = CaptureStore.sourcePackage
        marker.execute {
            val marks = KnownWords.marksIn(this, text, app)
            val style = MarkStyle.of(MarkSettings(this))
            runOnUiThread {
                if (isDestroyed || !hasText || textView.text.toString() != text) return@runOnUiThread
                textView.markStyle = style
                textView.marks = marks
                panelMarksFor = text
                // The word in short with its mark, now that it's known
                shownFound?.let(::showBrief)
            }
        }
    }

    /** The app the screen is from goes first in the lists of apps to pick from; a saved screen's isn't opened over it. */
    private fun rememberApp() {
        val app = CaptureStore.sourcePackage ?: return
        if (CaptureStore.replay == null && app != packageName) RecentApps(this).add(app)
    }

    /** Whether the phone is locked under the overlay ([locked]), saying [why] it's not done then */
    private fun refusedLocked(why: Int): Boolean {
        if (!locked()) return false
        Toast.makeText(this, why, Toast.LENGTH_SHORT).show()
        return true
    }

    /** The app the screen is from, unless it's Hiroi's own or unknown */
    private fun sourceApp(): String? = CaptureStore.sourcePackage?.takeIf { it != packageName }

    /**
     * Which profile the app the screen is from uses, as the Profiles page's Apps… but from here:
     * picking one lists the app in it, and a new one starts as a copy of the profile in use. The
     * overlay then opens again with the profile's settings.
     */
    private fun showProfileMenu() {
        if (refusedLocked(R.string.profile_locked)) return
        val app = sourceApp() ?: return
        val label = CaptureStore.replay?.saved?.appLabel ?: appLabel(app)
        val profiles = Profiles(this)
        val all = profiles.list()
        // The default one says so, unless its name does ("Default")
        val names = all.map {
            if (it.id == profiles.default && !it.name.contains(Profiles.DEFAULT_NAME, ignoreCase = true)) getString(R.string.profile_default_name, it.name) else it.name
        } + getString(R.string.profile_new)
        AlertDialog.Builder(this)
            .setTitle(getString(R.string.profile_for_app, label))
            .setSingleChoiceItems(names.toTypedArray(), all.indexOfFirst { it.id == profile.profile }) { dialog, which ->
                dialog.dismiss()
                val chosen = all.getOrNull(which) ?: return@setSingleChoiceItems askNewProfile(app, label)
                profiles.setApps(chosen.id, chosen.apps + app)
                if (chosen.id != profile.profile) recreate()
            }
            .setNeutralButton(R.string.profile_open_settings) { _, _ ->
                profiles.edited = profile.profile
                startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK))
                finish()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /** Adds a profile for [app], named after it ([label]) and a copy of the one in use, and opens the overlay again with it. */
    private fun askNewProfile(app: String, label: String) {
        val from = Profiles(this).get(profile.profile) ?: return
        val input = EditText(this).apply {
            setText(label)
            setSelection(text.length)
            setHint(R.string.profile_name_hint)
            isSingleLine = true
        }
        AlertDialog.Builder(this)
            .setTitle(R.string.profile_add_title)
            .setMessage(getString(R.string.profile_copy_of, from.name))
            .setView(FrameLayout(this).apply {
                val pad = (20 * dp).toInt()
                setPadding(pad, 0, pad, 0)
                addView(input)
            })
            .setPositiveButton(android.R.string.ok) { _, _ ->
                val name = input.text.toString().trim().ifEmpty { return@setPositiveButton }
                val created = Profiles.copy(this, from.id, name)
                Profiles(this).setApps(created.id, setOf(app))
                recreate()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /**
     * Switches for the marks, like AnkiMark's popup: everywhere, and for the app the text came
     * from; then which boxes over the screen show theirs ([MarkSettings.onScreen]), if any.
     */
    private fun showMarksMenu() {
        val settings = MarkSettings(this)
        val app = CaptureStore.sourcePackage
        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            val pad = (20 * dp).toInt()
            setPadding(pad, (8 * dp).toInt(), pad, 0)
        }
        content.addView(CheckBox(this).apply {
            setText(R.string.marks_on)
            isChecked = settings.enabled
            setOnCheckedChangeListener { _, on ->
                settings.enabled = on
                refreshMarks()
                showTray()
            }
        })
        if (app != null) content.addView(CheckBox(this).apply {
            text = getString(R.string.marks_on_in, appLabel(app))
            isChecked = app !in settings.excludedApps
            setOnCheckedChangeListener { _, on ->
                settings.setOffFor(app, !on)
                refreshMarks()
                showTray()
            }
        })
        content.addView(TextView(this).apply {
            setText(R.string.marks_on_screen)
            setPadding(0, (12 * dp).toInt(), 0, 0)
        })
        val labels = mapOf(
            MarkSettings.ON_SCREEN_ALL to R.string.marks_on_screen_all,
            MarkSettings.ON_SCREEN_NOT_OCR to R.string.marks_on_screen_not_ocr,
            MarkSettings.ON_SCREEN_TAPPED to R.string.marks_on_screen_tapped,
            MarkSettings.ON_SCREEN_NONE to R.string.marks_on_screen_none,
        )
        val group = RadioGroup(this)
        for ((mode, label) in labels) {
            group.addView(RadioButton(this).apply {
                id = View.generateViewId()
                setText(label)
                isChecked = settings.onScreen == mode
                setOnCheckedChangeListener { _, on ->
                    if (!on) return@setOnCheckedChangeListener
                    settings.onScreen = mode
                    this@LookupActivity.overlay.marksOnScreen = mode
                    showTray()
                }
            })
        }
        content.addView(group)
        AlertDialog.Builder(this)
            .setTitle(R.string.marks_button)
            .setView(content)
            .apply { if (!locked()) setNeutralButton(R.string.marks_sync) { _, _ -> syncMarks() } }
            .setNegativeButton(R.string.marks_settings) { _, _ -> startActivity(Intent(this, MarksActivity::class.java).putExtra(MarksActivity.EXTRA_PROFILE, profile.profile).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
            .setPositiveButton(R.string.done, null)
            .show()
    }

    private fun syncMarks() {
        if (refusedLocked(R.string.anki_locked)) return
        Toast.makeText(this, R.string.marks_syncing, Toast.LENGTH_SHORT).show()
        KnownWords.sync(this) { result ->
            val message = result.fold(
                { getString(R.string.marks_synced, it.words, it.notes) },
                { getString(R.string.marks_sync_failed, it.message ?: it.javaClass.simpleName) },
            )
            Toast.makeText(this, message, Toast.LENGTH_LONG).show()
            if (!isDestroyed) refreshMarks()
        }
    }

    private fun showBlock(block: TextBlock, x: Int, y: Int) {
        if (joining) {
            if (block !== shownBlock) joinBlock(block)
            return
        }
        // Its translation over it: the English under the finger isn't the text's, so nothing's looked up
        if (translatedOver(block)) return showBlock(block, null)
        // A box without character positions may cover a picture (Instagram describes whole posts):
        // while its text is being read, look up what's under the tap when that's done.
        if (scanning && block.characters == null) pendingTap = x to y
        // Look the tapped word up right away when the app reported where its characters are.
        val offset = CharacterLocator.characterAt(block, x, y)
        Log.d(TAG, "Tapped character $offset in a box")
        // The word in short tapped again: all of it, rather than looking it up again
        val word = picked ?: lookedUp
        if (block === shownBlock && offset != null && word != null && offset >= word.first && offset < word.second && hasText && !sheetFull && !editing) {
            setSheetFull(true)
            return
        }
        showBlock(block, offset)
    }

    /** [block] in the panel, and the word at [offset] in its text looked up */
    private fun showBlock(block: TextBlock, offset: Int?) {
        translateInBackground(first = block.text)
        overlay.selected = block
        setPanelText(block.text, isText = true)
        shownBlock = block
        showBoxActions()
        showBoxTranslation()
        // After the TextView has its text, which the selection needs.
        if (offset != null) textView.post { lookUpAt(offset) }
    }

    /** Whether [block] shows its translation over it (Translate, or held), now or once it's back */
    private fun translatedOver(block: TextBlock) =
        translatedBoxes.shows(block.text) && block.text !in untranslated && (block.text in screenTranslations || block.text in translatingTexts)

    /**
     * The panel's box shows its translation over it: the panel shows it too, the one drawn on the
     * box (no service asked again), once it's back. 文A in the row hides it, as it does any.
     */
    private fun showBoxTranslation() {
        val block = shownBlock ?: return
        if (!translatedBoxes.shows(block.text) || textView.text.toString() != block.text) return
        val translated = screenTranslations[block.text] ?: return
        translationSource()?.let { translation.showTranslation(it, translated) }
    }

    /**
     * The text selected in the app, if there's any in a box: that box, and the word the selection
     * starts with looked up, as a tap on it would. Whether there was.
     */
    private fun showSelection(): Boolean {
        val block = overlay.blocks.firstOrNull { !it.ocr && it.selection != null } ?: return false
        val offset = block.selection!!.first - block.textOffset
        if (offset !in block.text.indices) return false
        showBlock(block, offset)
        return true
    }

    /**
     * The field being typed in, if it has Japanese text: its box, and the word the cursor is in
     * looked up ([FieldCursor]), once the text around it is split into words. Whether there was one.
     */
    private fun showCursorWord(): Boolean {
        val block = overlay.blocks.firstOrNull { !it.ocr && it.cursor != null && it.hasJapanese() } ?: return false
        val at = FieldCursor.character(block.text, block.cursor!! - block.textOffset) ?: return false
        showBlock(block, null)
        // The words around it are enough in a long text
        val from = maxOf(0, at - CURSOR_CONTEXT)
        val to = minOf(block.text.length, at + CURSOR_CONTEXT)
        lookup.parse(block.text.substring(from, to)) { segments ->
            // Unless another box was tapped meanwhile
            if (isDestroyed || shownBlock !== block) return@parse
            lookUpAt(from + FieldCursor.wordStart(RustScreen.words(segments).words, at - from))
        }
        return true
    }

    /** All, among the round button's icons: all boxes' text in the sheet, pulled up, one after the other, each box's end marked */
    private fun showAll() {
        setJoining(false)
        overlay.selected = null
        val text = allBoxesText()
        if (text.isEmpty()) return
        setPanelText(text, isText = true)
        // Where each box ends, but in the text as corrected by hand, whose lines needn't be the boxes'
        if (editedAll == null) textView.boxEnds = boxEnds()
        // Pulled up, the text being what's asked for; the next box as the sheet was
        val before = sheetFull
        setSheetFull(true)
        sheetFullBeforeAll = before
        // Slid down before a word is tapped: no word's preview, the last one's gone
        showPreviewMessage(getString(R.string.preview_all))
        panelSource = R.string.scope_all
        refreshTranslation()
    }

    /**
     * The sheet's icons for what it shows: Join for a box (not all boxes' text) with another
     * box to join, only it (as Done) while joining; Translate on while the box shows its translation.
     */
    private fun showBoxActions() {
        joinButton.visibility = if (shownBlock != null && (joining || overlay.blocks.size > 1)) View.VISIBLE else View.GONE
        boxActions.forEach { it.visibility = if (joining) View.GONE else View.VISIBLE }
        // For a box: Read again where there's a picture to read
        if (shownBlock == null || areaPicture() == null) readAgainButton.visibility = View.GONE
        if (shownBlock == null) hideButton.visibility = View.GONE
        val translated = shownBlock?.let(::translatedOver) ?: translation.shown.isNullOrEmpty().not()
        showToggle(translateBoxButton, translated, R.string.translate_box, R.string.translate_box_off)
        placeSheet()
    }

    /** What the bar's Copy copies: what's selected (the highlight's handles dragged, Select all), else the word looked up, else the panel's text */
    private fun barText(): String {
        val text = textView.text.toString()
        val (start, end) = (picked ?: lookedUp)?.takeIf { it.second <= text.length } ?: return text.trim()
        return text.substring(start, end)
    }

    /**
     * Read aloud, in the bar: what's marked (the highlight's handles dragged, Select all, or
     * selected in the panel) said with text-to-speech, else all of the box, not the word looked up
     * as Copy takes; tapped while it's said, it stops.
     */
    private fun toggleSpeech() {
        if (speaking != null) return lookup.stopAudio()
        val text = textView.text.toString()
        val marked = selectedText().ifEmpty { picked?.takeIf { it.second <= text.length }?.let { text.substring(it.first, it.second) }.orEmpty() }
        val said = marked.ifBlank { text }
        if (said.isBlank()) return
        lookup.speak(said) {
            speaking = null
            showToggle(speakButton, false, R.string.speak_box, R.string.speak_stop)
        }
        speaking = text
        showToggle(speakButton, true, R.string.speak_box, R.string.speak_stop)
    }

    /** Select all, in the bar: all of the box's text selected, on the screen and in the panel, for Copy and Share; the results stay */
    private fun selectAll() {
        val text = textView.text.toString()
        if (text.isEmpty()) return
        picked = 0 to text.length
        textView.requestFocus()
        Selection.setSelection(textView.text as Spannable, 0, text.length)
        highlightOnScreen(0, text.length)
    }

    /**
     * Translate, in the bar: the box's translation drawn over it, or its text again, as holding
     * it does ([holdBlock]); the panel shows it too. All boxes' text is translated in the panel.
     */
    private fun translateShown() {
        val block = shownBlock ?: return translation.toggle().also { showBoxActions() }
        holdBlock(block)
        showBoxActions()
    }

    /** The highlight's handles, where a finger can choose what's looked up and selected: in a box that says where its characters are */
    private fun showHandles() {
        overlay.handles = shownBlock?.characters != null && textView.text.toString() == shownBlock?.text &&
            overlay.highlight?.lines?.isNotEmpty() == true && !joining && !editing
    }

    /**
     * A handle of the highlight dragged to screen point ([x], [y]): what's selected starts (or
     * ends) between the characters nearest it, a character at least, and the word there is looked
     * up, as long as it is at most, so a shorter one than the longest (日本 in 日本語) or one
     * starting elsewhere can be chosen. Shown in brief as a slide's words are, in full once it's
     * let go ([handleLetGo]).
     */
    private fun dragHandle(start: Boolean, x: Int, y: Int) {
        val block = shownBlock ?: return
        val text = textView.text.toString()
        if (text != block.text) return
        val boundary = CharacterLocator.boundaryAt(block, x, y) ?: return
        val (from, to) = picked ?: lookedUp ?: return
        val range = if (start) minOf(boundary, to - 1) to to else from to maxOf(boundary, from + 1)
        if (!handleDragging) {
            handleDragging = true
            slideLooking = false
            slideWanted = null
            slideCounts = false
            setCompact(true)
            placeSheet()
        }
        if (range == picked) return
        picked = range
        textView.requestFocus()
        Selection.setSelection(textView.text as Spannable, range.first, range.second)
        highlightOnScreen(range.first, range.second)
        overlay.performHapticFeedback(HapticFeedbackConstants.TEXT_HANDLE_MOVE)
        if (slideLooking) slideWanted = range else slideLookUp(range.first, range.second)
    }

    /** The handle let go: the word it chose counts as looked up, shown in full, as a slide's ([slideEnded]) */
    private fun handleLetGo() {
        if (!handleDragging) return
        handleDragging = false
        slideEnded()
        placeSheet()
    }

    /**
     * Join, in a box's row ([on]): a tap on another box joins it onto the end of this one
     * ([joinBlock]), and the next onto that, until Join (a tick meanwhile) is tapped again, Back,
     * or the panel shows something else. The other boxes are outlined with a +, and the panel has
     * only the text and the translation meanwhile, not the results, to cover fewer of them.
     */
    private fun setJoining(on: Boolean) {
        if (joining == on || (on && shownBlock == null)) return
        joining = on
        overlay.joining = on
        joinButton.setImageResource(if (on) R.drawable.ic_done else R.drawable.ic_join)
        showToggle(joinButton, on, R.string.join_boxes, R.string.join_done)
        joinHint.visibility = if (on) View.VISIBLE else View.GONE
        showResults(resultsShown)
        showBoxActions()
        showHandles()
    }

    /**
     * A box tapped while joining: joined onto the end of the box the panel shows, as one box
     * ([joinedWith]), which the panel then shows, with the word looked up in it again, so its
     * sentence can go on into the box joined; translated if either was. Boxes stay joined until
     * the screen is read again.
     */
    private fun joinBlock(block: TextBlock) {
        val shown = overlay.selected?.takeIf { it === shownBlock }
        if (shown == null || shown === block) return showBlock(block, null)
        val word = lookedUp?.first?.takeIf { textView.text.toString() == shown.text }
        val joined = shown.joinedWith(block)
        translatedBoxes.madeFrom(joined.text, listOf(shown.text, block.text))
        overlay.join(shown, block, joined)
        editedAll = null
        showBlock(joined, word)
        refreshMarks()
    }

    /**
     * A box held: its translation drawn over it, or its text again ([TranslatedBoxes]), the other
     * way from the rest of the screen; translated by LFM2 where it can, else by the services.
     * Translated, the panel shows its translation too, if it's the panel's box. Tried again if no
     * service could translate it before. A picture's description opens in the panel for it.
     */
    private fun holdBlock(block: TextBlock) {
        translatedBoxes.hold(block.text)
        untranslated -= block.text
        screenTranslationTold = false
        refreshScreenTranslation()
        // A picture's description has its translation only there
        if (block.description && block !== shownBlock && translatedBoxes.shows(block.text)) showBlock(block, null)
        if (block === shownBlock) showBoxTranslation()
        updateBadge()
    }

    /**
     * The panel's text as a field to correct it in (OCR read a character wrong, or the text has
     * a typo), the cursor after the looked-up word, the keyboard up: a tap puts the cursor there,
     * looking nothing up. The pencil becomes a tick, which puts it in the box ([applyEdit]), as Back
     * and the round button do; there's no cancelling. The panel goes to the top, above the
     * keyboard, with only the text, the round button and the tick while it's corrected.
     */
    private fun startEdit() {
        if (!hasText || editing) return
        setJoining(false)
        editing = true
        val text = textView.text.toString()
        editor.setText(text)
        editor.setSelection(lookedUp?.second?.takeIf { it <= text.length } ?: text.length)
        hiddenForEdit = listOf(textView, translation.view, resultsScroll, resultsWebFrame).filter { it.visibility == View.VISIBLE }
        hiddenForEdit.forEach { it.visibility = View.GONE }
        editor.visibility = View.VISIBLE
        buttons.visibility = View.VISIBLE
        showAlternatives()
        showHandles()
        placeSheet()
        positionPanel()
        editor.requestFocus()
        editor.post { getSystemService(InputMethodManager::class.java).showSoftInput(editor, InputMethodManager.SHOW_IMPLICIT) }
    }

    /**
     * While an OCR box's text is corrected: what OCR thought each character beside the cursor
     * might be instead ([TextLook.alternatives]), the character and then those, each a tap putting it
     * in the character's place (未 for 末), and what OCR read, to put it back. Only while the text
     * is as long as it was read, so its characters are still where OCR read them.
     */
    private fun showAlternatives() {
        alternatives.removeAllViews()
        val block = shownBlock ?: return
        val look = block.look ?: return
        val text = editor.text
        if (!editing || text.length != block.text.length) return
        val cursor = editor.selectionStart.coerceIn(0, text.length)
        for (i in listOf(cursor - 1, cursor).filter { it in text.indices }) {
            // What OCR read too, so a character put in its place can be put back
            val others = (listOf(block.text[i].toString()) + look.alternatives.getOrNull(block.textOffset + i).orEmpty()).filter { it != text[i].toString() }.distinct()
            if (look.alternatives.getOrNull(block.textOffset + i).isNullOrEmpty()) continue
            if (others.isEmpty()) continue
            alternatives.addView(TextView(this).apply {
                this.text = getString(R.string.alternatives_of, text[i].toString())
                textSize = 15f
                setTextColor(themeColor(android.R.attr.textColorSecondary))
                setPadding((8 * dp).toInt(), 0, (4 * dp).toInt(), 0)
            })
            for (other in others) alternatives.addView(TextView(this).apply {
                this.text = other
                textSize = 20f
                setTextColor(themeColor(android.R.attr.colorAccent))
                val padX = (12 * dp).toInt()
                val padY = (4 * dp).toInt()
                setPadding(padX, padY, padX, padY)
                background = GradientDrawable().apply {
                    setStroke((1 * dp).toInt(), themeColor(android.R.attr.colorAccent))
                    cornerRadius = 14 * dp
                }
                contentDescription = getString(R.string.alternative_put, other, text[i].toString())
                setOnClickListener {
                    editor.text.replace(i, i + 1, other)
                    editor.setSelection((i + other.length).coerceAtMost(editor.text.length))
                    showAlternatives()
                }
            }, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { marginEnd = (6 * dp).toInt() })
        }
    }

    /** Out of correcting the text, as it was before */
    private fun endEdit() {
        if (!editing) return
        editing = false
        getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(editor.windowToken, 0)
        editor.clearFocus()
        editor.visibility = View.GONE
        buttons.visibility = View.GONE
        hiddenForEdit.forEach { it.visibility = View.VISIBLE }
        hiddenForEdit = emptyList()
        showHandles()
        positionPanel()
        placeSheet()
    }

    /**
     * The text as corrected: the box's, as one with it ([editedTo]), which the panel then shows,
     * with the word looked up again where it is now. All boxes' text is only corrected for
     * translating and sharing it; the boxes stay as they are.
     */
    private fun applyEdit() {
        val text = editor.text.toString()
        val before = textView.text.toString()
        endEdit()
        if (text.isBlank() || text == before) return
        val block = shownBlock ?: return showAllEdited(text)
        showCorrected(block, block.editedTo(text))
    }

    /** [new] in [old]'s place, in the panel, with the word looked up in [old] looked up again where it is in it */
    private fun showCorrected(old: TextBlock, new: TextBlock) {
        val word = lookedUp?.first?.takeIf { textView.text.toString() == old.text }
        translatedBoxes.madeFrom(new.text, listOf(old.text))
        overlay.replace(old, new)
        editedAll = null
        showBlock(new, word?.let { RustScreen.edit(old.text, new.text, offsets = listOf(it)).offsets.first() }?.takeIf { it < new.text.length })
        refreshMarks()
    }

    private fun showAllEdited(text: String?) {
        editedAll = text
        showAll()
    }

    /**
     * A replayed screen's boxes corrected by hand when it was saved: corrected again, where one
     * is shown as it was read then (its text, the app's or OCR's, where it was).
     */
    private fun correctAsSaved() {
        val saved = CaptureStore.replay?.savedBlocks.orEmpty().filter { it.original != null }
        for (corrected in saved) {
            val read = corrected.original!!
            val block = overlay.blocks.firstOrNull { !it.byHand() && it.text == read.text && it.ocr == read.ocr && Rect.intersects(it.bounds, read.bounds) } ?: continue
            overlay.replace(block, block.editedTo(corrected.text))
        }
    }

    /** The screen's picture for OCR to read an area of, if it has one as big as the screen (not one from before the phone turned) */
    private fun areaPicture(): Bitmap? {
        val picture = CaptureStore.screenshot ?: return null
        val screen = windowManager.currentWindowMetrics.bounds
        return picture.takeIf { it.width == screen.width() && it.height == screen.height() }
    }

    /** Read an area, on the round button: the next drag marks an area for OCR to read, with the screen free for it */
    private fun startReadingArea() {
        if (areaPicture() == null) return Toast.makeText(this, R.string.read_area_no_picture, Toast.LENGTH_LONG).show()
        overlay.markingArea = true
        closeStats()
        Toast.makeText(this, R.string.read_area_drag, Toast.LENGTH_SHORT).show()
    }

    /**
     * [area] of the screen (marked by hand, or a box to read again) read by OCR on its own
     * ([ScreenOcr.readArea]), from the picture made bigger, so small text the whole screen's
     * reading missed is found: the boxes found take the place of those whose middle is in it
     * ([BoxFixes]), and the first is shown with its first word looked up. Nothing found leaves
     * the boxes as they are.
     */
    private fun readArea(area: Rect) {
        val picture = areaPicture() ?: return Toast.makeText(this, R.string.read_area_no_picture, Toast.LENGTH_LONG).show()
        val detail = CaptureStore.pictureDetail
        val generation = captureGeneration
        val app = applicationContext
        Toast.makeText(this, R.string.read_area_reading, Toast.LENGTH_SHORT).show()
        areaReader.execute {
            val started = SystemClock.elapsedRealtime()
            val blocks = runCatching { ScreenOcr.readArea(app, picture, detail, area) }.onFailure { Log.e(TAG, "Reading the area failed", it) }.getOrDefault(emptyList())
            Log.d(TAG, "Area read in ${SystemClock.elapsedRealtime() - started} ms: ${blocks.size} boxes")
            runOnUiThread {
                if (generation != captureGeneration || isDestroyed) return@runOnUiThread
                if (blocks.isEmpty()) return@runOnUiThread Toast.makeText(this, R.string.read_area_nothing, Toast.LENGTH_SHORT).show()
                fixes.areas += BoxFixes.Area(Rect(area), blocks)
                showFixed()
                showBlock(blocks.first(), 0)
            }
        }
    }

    /** Read again, in a box's row: the area it covers read by OCR on its own ([readArea]) */
    private fun readAgain() {
        val block = shownBlock ?: return
        endEdit()
        setJoining(false)
        val area = Rect(block.bounds)
        block.captured().forEach { area.union(it.bounds) }
        readArea(area)
    }

    /** Hide, in a box's row: it's left out (the boxes it was joined from, or corrected from, as read) until Hiroi opens again */
    private fun notText() {
        val block = shownBlock ?: return
        endEdit()
        fixes.removed += block.sources()
        showFixed()
        showHint()
        Toast.makeText(this, R.string.not_text_done, Toast.LENGTH_SHORT).show()
    }

    /** The boxes read with the screen, as fixed by hand ([fixes]) */
    private fun showFixed() {
        overlay.showBlocks(fixes.applied(readBlocks))
        translateInBackground()
        editedAll = null
        refreshMarks()
        if (comparing) showComparison()
    }

    /**
     * What the Share menu offers: the looked-up word, its sentence, the panel's text (a box or
     * all), the selection; and which it starts with (the selection, else the word).
     */
    private fun shareScopes(): Pair<List<ShareMenu.Scope>, Int> {
        val text = textView.text.toString()
        val word = lookedUp?.takeIf { it.second <= text.length }
        val selection = selectedText()
        val sentence = word?.let { (s, e) -> lookup.sentence(text, s, e)?.let { (a, b) -> text.substring(a, b).trim() } }.orEmpty()
        val scopes = listOf(
            ShareMenu.Scope(getString(R.string.scope_word), word?.let { text.substring(it.first, it.second) }.orEmpty()),
            ShareMenu.Scope(getString(R.string.scope_sentence), sentence),
            ShareMenu.Scope(getString(panelSource), text.trim()),
            ShareMenu.Scope(getString(R.string.scope_selection), selection),
            // As the panel shows it, else translated once chosen
            ShareMenu.Scope(getString(R.string.scope_translation), translation.shown.orEmpty()) { translation.translation(it) },
        )
        val chosen = when {
            selection.isNotEmpty() -> 3
            word != null && word.first < word.second -> 0
            else -> 2
        }
        return scopes to chosen
    }

    private fun showShareMenu() {
        val (scopes, chosen) = shareScopes()
        ShareMenu.show(this, scopes, chosen)
    }

    /** [avoid]: the box the text is from, which the panel keeps off even when it was dragged somewhere for the app */
    private fun setPanelText(text: CharSequence, isText: Boolean) {
        if (editing) endEdit()
        // Another box's, or the sheet closed; a word of the same box tapped leaves it to go on
        if (speaking != null && speaking != text.toString()) lookup.stopAudio()
        hasText = isText
        lookup.cancel()
        shownBlock = null
        lookedUp = null
        shownFound = null
        steppedTo = null
        picked = null
        // The lookup a slide waited for is cancelled
        slideAt = null
        slideWanted = null
        slideLooking = false
        slideCounts = false
        panelSource = R.string.scope_box
        overlay.highlight = null
        overlay.handles = false
        showResults(null)
        textView.textSize = if (isText) 22f else 16f
        // The stats aren't selectable, so a tap on them reaches the panel, which closes them.
        textView.setTextIsSelectable(isText)
        textView.text = text
        textView.boxEnds = emptyList()
        // The tabs as the next results have them
        resultTabs = emptyList()
        sheetFullBeforeAll?.let { sheetFull = it }
        sheetFullBeforeAll = null
        // A box's text closes the stats
        if (isText) statsShown = false
        showBoxActions()
        markPanel()
        // After the word tapped is looked up, which is posted next: its lookup needn't wait for these
        textView.post { textView.post { panelReadings() } }
        refreshTranslation()
        showPanelOrBadge()
        scroll.scrollTo(0, 0)
        positionPanel()
    }

    /**
     * Outside every box: remembered while images are still being scanned, else back to the
     * overview, or the stats and the round button's icons closed. It doesn't close the overlay,
     * which was too easily done by mistake: Back from the overview does, or the round button.
     */
    private fun onEmptyTap(x: Int, y: Int) {
        when {
            scanning -> {
                pendingTap = x to y
                if (!hasText && statsShown) closeStats()
            }
            hasText -> showHint()
            statsShown -> closeStats()
        }
    }

    /**
     * The round button held, in the corner or in a box's row: the overlay closes, and the round
     * button stays on the screen to open it again with a tap ([KeptButton]); or, if it was staying,
     * it no longer does. Only the accessibility service can show it.
     */
    private fun holdRoundButton() {
        val keep = !KeptButton.kept(this)
        if (keep && HiroiAccessibilityService.instance == null) {
            Toast.makeText(this, R.string.kept_button_needs_service, Toast.LENGTH_LONG).show()
        } else {
            KeptButton.keep(this, keep)
        }
        finish()
    }

    /** This overlay on the screen or not ([open]), told to the round button kept there while it's closed */
    private fun setOpen(on: Boolean) {
        if (on) opened = WeakReference(this)
        // Another one opened meanwhile, before this one was gone
        else if (opened?.get() !== this) return
        else opened = null
        HiroiAccessibilityService.instance?.overlayChanged()
    }

    /** Whether the app below can be read again: not a saved screen's or a picture's, and only with the accessibility service */
    private fun canCaptureAgain() = !CaptureStore.notLive && HiroiAccessibilityService.instance != null

    /**
     * The screen read again as the app shows it now, on the round button: the overlay closes and
     * opens again on it, as after a scroll ([HiroiAccessibilityService.captureAgainAndShow]).
     */
    private fun captureAgain() {
        val service = HiroiAccessibilityService.instance ?: return
        keepTranslating = screenTranslating
        keepSlowly = screenSlowly
        keepHeld = translatedBoxes.heldTexts.toSet()
        service.captureAgainAndShow()
        finish()
        @Suppress("DEPRECATION")
        overridePendingTransition(0, 0)
    }

    /**
     * A finger dragged to the edge of the screen, or two swiped over it: the overlay closes, the accessibility service presses ←
     * or → in the app below (a manga reader turns the page) or scrolls it a page, and opens the
     * overlay again on the screen as it is then. A saved screen has no app below.
     */
    private fun moveApp(move: AppMove) {
        val service = HiroiAccessibilityService.instance
        when {
            CaptureStore.replay != null -> Toast.makeText(this, R.string.move_saved_screen, Toast.LENGTH_SHORT).show()
            CaptureStore.picture -> Toast.makeText(this, R.string.move_picture, Toast.LENGTH_SHORT).show()
            move.isArrow && Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU -> Toast.makeText(this, R.string.arrow_needs_android, Toast.LENGTH_LONG).show()
            service == null -> Toast.makeText(this, R.string.move_needs_service, Toast.LENGTH_LONG).show()
            else -> {
                // The screen it leads to is translated too
                keepTranslating = screenTranslating
                keepSlowly = screenSlowly
                keepHeld = translatedBoxes.heldTexts.toSet()
                service.moveAndShow(move)
                finish()
                @Suppress("DEPRECATION")
                overridePendingTransition(0, 0)
            }
        }
    }

    /**
     * The screen frozen (or the picture), with the picture's bigger copy to zoom into, dimmed if
     * that's on, and its boxes as the setting says, hidden ones flashed so it shows where they are
     */
    private fun showScreen() {
        val prefs = profilePreferences(PREFS)
        overlay.dim = if (prefs.getBoolean(KEY_DIM, false)) OverlayView.DIM else 0
        overlay.boxStyle = OverlayView.BoxStyle.of(prefs.getString(KEY_BOXES, null))
        overlay.frozen = frozenScreen()
        overlay.overApp = !CaptureStore.notLive
        overlay.detail = CaptureStore.pictureDetail.takeIf { overlay.frozen != null }
        overlay.flashBoxes()
    }

    /**
     * The screenshot taken when Hiroi was triggered, to show while the overlay is open (unless
     * that's turned off). Not one of a different screen size (the phone turned since), nor a black
     * one: apps that forbid screenshots give that, and there the live screen is better.
     */
    private fun frozenScreen(): Bitmap? {
        // A saved screen or a picture is always shown: there's no app below
        if (!CaptureStore.notLive && !profilePreferences(PREFS).getBoolean(KEY_FREEZE, true)) return null
        val picture = CaptureStore.screenshot ?: return null
        val screen = windowManager.currentWindowMetrics.bounds
        if (picture.width != screen.width() || picture.height != screen.height()) return null
        return picture.takeUnless { ScreenOcr.isBlack(it) }
    }

    /**
     * Reads the screenshot in the background as soon as the overlay opens, on its own thread so
     * lookups don't wait. Japanese lines from images are added as dashed boxes when it's done, and
     * the app's boxes OCR doesn't find on screen go (see [ScreenOcr.scan]): only for the
     * accessibility service, whose views say where their characters are if they draw them (the
     * assistant's never do), and not for a saved screen shown as it was saved.
     */
    private fun startScan(keepFixes: Boolean = false) {
        scanning = false
        pendingTap = null
        if (!keepFixes) {
            pendingSave = false
            pendingShare = false
        }
        comparing = false
        showComparison()
        // The app's boxes at once, OCR's as they come
        translateInBackground()
        val generation = ++captureGeneration
        editedAll = null
        // As read, without the app's text with OCR only; with what was fixed by hand when it was saved, if it was
        val ocrOnly = ocrOnly()
        readBlocks = if (ocrOnly) emptyList() else overlay.blocks
        if (!keepFixes) fixes = CaptureStore.replay?.let { BoxFixes.fromSaved(it.savedBlocks, it.savedRemoved) } ?: BoxFixes()
        if (!fixes.isEmpty() || ocrOnly) overlay.showBlocks(fixes.applied(readBlocks))
        val screenshot = CaptureStore.screenshot ?: return run {
            overlay.sweep = null
            correctAsSaved()
            keepRecent()
        }
        scanning = true
        val appText = readBlocks
        val ignored = CaptureStore.ignored
        val check = !ocrOnly && CaptureStore.via == CaptureStore.VIA_ACCESSIBILITY && CaptureStore.replay?.reread != false
        // Read already, before OCR only was switched
        val read = ocrRead?.takeIf { ocrReadOf === screenshot }
        // Read meanwhile: a light sweeping over the pictures, then the lines found glowing
        overlay.sweep = if (read == null) sweepAreas(screenshot) else null
        val onFound = { lines: List<Rect> ->
            runOnUiThread {
                if (generation == captureGeneration && !isDestroyed && scanning) {
                    // Not the app's own text, which has its boxes already; its description of a picture isn't the text in it
                    overlay.found = lines.filter { line ->
                        ignored.none { it.contains(line.centerX(), line.centerY()) } &&
                            appText.none { !it.ocr && !it.description && it.bounds.contains(line.centerX(), line.centerY()) }
                    }
                }
            }
        }
        scanner.execute {
            val started = SystemClock.elapsedRealtime()
            val scan = runCatching { ScreenOcr.scan(this, screenshot, appText, ignored, check, read, onFound) }.onFailure { Log.e(TAG, "OCR failed", it) }
                .getOrDefault(ScreenOcr.Scan(appText, emptyList()))
            val took = SystemClock.elapsedRealtime() - started
            Log.d(TAG, "OCR took $took ms: ${scan.newLines.size} new lines, ${scan.appText.size} app boxes of ${appText.size} (left out: not on screen; more: split into paragraphs)")
            runOnUiThread {
                if (generation != captureGeneration || isDestroyed) return@runOnUiThread
                if (read == null && scan.lines != null) {
                    ocrRead = scan.lines
                    ocrReadOf = screenshot
                    ocrMillis = took
                }
                scanDone(scan)
            }
        }
    }

    /** Where OCR's sweep goes while it reads ([OverlayView.sweep]): over the pictures the app said it shows, else all of the screen */
    private fun sweepAreas(screenshot: Bitmap): List<Rect> =
        CaptureStore.source.pictures.map { Rect(it.left, it.top, it.right, it.bottom) }
            .filter { it.width() >= MIN_SWEEP_DP * dp && it.height() >= MIN_SWEEP_DP * dp }
            .ifEmpty { listOf(Rect(0, 0, screenshot.width, screenshot.height)) }

    private fun scanDone(scan: ScreenOcr.Scan) {
        scanning = false
        overlay.sweep = null
        val changed = scan.newLines.isNotEmpty() || scan.appText != readBlocks
        readBlocks = scan.appText + scan.newLines
        overlay.showBlocks(fixes.applied(readBlocks))
        translateInBackground()
        // Where the boxes OCR found are, if they're hidden
        if (scan.newLines.isNotEmpty()) overlay.flashBoxes()
        correctAsSaved()
        if (changed) editedAll = null
        if (changed) refreshMarks()
        if (pendingSave) {
            pendingSave = false
            if (!refusedLocked(R.string.save_screen_locked)) saveNow()
        }
        if (pendingShare) {
            pendingShare = false
            if (!refusedLocked(R.string.save_screen_locked)) shareNow()
        }
        keepRecent()
        if (comparing) showComparison()
        val tap = pendingTap
        pendingTap = null
        val hit = tap?.let { (x, y) -> overlay.blockAt(x, y) }?.takeIf { it.ocr }
        when {
            hit != null -> showBlock(hit, tap.first, tap.second) // tapped an image while it was being read
            !hasText -> showHint() // new count, no more "looking"
        }
    }

    /**
     * Saves the screen as captured (Hiroi's Saved screens), once OCR has read it all. Tapped
     * again once it's saved (or while it waits for OCR), the saved screen is removed again, as
     * Undo does.
     */
    private fun saveScreen() {
        if (refusedLocked(R.string.save_screen_locked)) return showTray()
        when {
            savedFile != null -> unsave()
            pendingSave -> pendingSave = false
            scanning -> {
                pendingSave = true
                Toast.makeText(this, R.string.save_screen_waiting, Toast.LENGTH_SHORT).show()
            }
            else -> saveNow()
        }
        showTray()
    }

    /**
     * The screen sent to an app from the share sheet, as the file Save would save (as Saved
     * screens exports one), once OCR has read it all; not kept among the saved screens. Saved
     * already, the saved file.
     */
    private fun shareScreen() {
        if (refusedLocked(R.string.save_screen_locked)) return
        val saved = savedFile
        when {
            saved != null -> send { app -> FileTransfer.sendFile(app, saved.name).also { saved.copyTo(it, overwrite = true) } }
            scanning -> {
                pendingShare = true
                Toast.makeText(this, R.string.share_screen_waiting, Toast.LENGTH_SHORT).show()
            }
            else -> shareNow()
        }
    }

    private fun shareNow() {
        val snapshot = snapshot()
        send { app -> SavedScreens(app).write(snapshot) { name -> FileTransfer.sendFile(app, name) } }
    }

    /** The file [write] writes (in the background) sent to an app, if the screen is still shown */
    private fun send(write: (Context) -> File) {
        val app = applicationContext
        val screen = screenNumber
        saver.execute {
            val sent = runCatching { write(app) }.onFailure { Log.e(TAG, "Sending the screen failed", it) }
            runOnUiThread {
                sent.fold(
                    { if (screen == screenNumber && !isDestroyed) FileTransfer.send(this, it) },
                    { error -> Toast.makeText(app, app.getString(R.string.save_screen_send_failed, error.message ?: error.javaClass.simpleName), Toast.LENGTH_SHORT).show() },
                )
            }
        }
    }

    /**
     * The screen Save saved removed from the saved screens again. A picture isn't then saved by
     * itself either (savePicture), as it was before Save.
     */
    private fun unsave() {
        val file = savedFile ?: return
        savedFile = null
        undoBar.removeCallbacks(hideUndo)
        undoBar.visibility = View.GONE
        savedPicture?.takeIf { it.file == file }?.picture?.get()?.let { savedPicture = SavedPicture(it, null) }
        saver.execute { SavedScreens(applicationContext).delete(listOf(file)) }
        Toast.makeText(this, R.string.save_screen_removed, Toast.LENGTH_SHORT).show()
        if (!hasText) showTray()
    }

    /** A bar at the bottom for a few seconds after Save, with Undo ([unsave]) */
    private fun buildUndoBar(): LinearLayout {
        undoText = TextView(this).apply {
            setTextColor(Color.WHITE)
            textSize = 15f
        }
        val undo = Button(this, null, android.R.attr.borderlessButtonStyle).apply {
            setText(R.string.undo)
            setTextColor(UNDO_COLOR)
            setOnClickListener { unsave() }
        }
        return LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            val pad = (16 * dp).toInt()
            setPadding(pad, (4 * dp).toInt(), (4 * dp).toInt(), (4 * dp).toInt())
            background = GradientDrawable().apply {
                setColor(0xF0303036.toInt())
                cornerRadius = 8 * dp
            }
            elevation = 12 * dp
            isClickable = true
            addView(undoText, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            addView(undo)
            visibility = View.GONE
        }
    }

    private fun showUndo(message: String) {
        undoText.text = message
        val margin = (12 * dp).toInt()
        val atTop = badgeBelow()
        undoBar.layoutParams = FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, if (atTop) Gravity.TOP else Gravity.BOTTOM).apply {
            if (atTop) setMargins(systemBars.left + margin, systemBars.top + margin, systemBars.right + margin, 0)
            else setMargins(systemBars.left + margin, 0, systemBars.right + margin, systemBars.bottom + margin)
        }
        undoBar.visibility = View.VISIBLE
        undoBar.removeCallbacks(hideUndo)
        undoBar.postDelayed(hideUndo, UNDO_MS)
    }

    /** Whether the screen is read with OCR only, leaving the app's own text out: as chosen for it, else as set for the app */
    private fun ocrOnly(): Boolean =
        CaptureStore.screenshot != null && (ocrOnlyHere ?: (sourceApp()?.let { it in ocrOnlyApps() } ?: false))

    /** The apps whose screens are read with OCR only */
    private fun ocrOnlyApps(): Set<String> = getSharedPreferences(PREFS, MODE_PRIVATE).getStringSet(KEY_OCR_ONLY_APPS, null).orEmpty()

    /**
     * OCR only, on the round button: this screen read with OCR only, or with the app's text again,
     * at once (what OCR read is read again without it, [rescan]), and the app's screens from then on.
     */
    private fun toggleOcrOnly() {
        val on = !ocrOnly()
        ocrOnlyHere = on
        sourceApp()?.let { app ->
            val apps = ocrOnlyApps().toMutableSet()
            if (on) apps += app else apps -= app
            getSharedPreferences(PREFS, MODE_PRIVATE).edit().putStringSet(KEY_OCR_ONLY_APPS, apps).apply()
        }
        rescan()
    }

    /**
     * OCR only held: this screen read with OCR only, or with the app's text too, at once
     * ([rescan]), and whether the app's screens always are, each on its own.
     */
    private fun showOcrOnlyMenu() {
        val app = sourceApp()
        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            val pad = (20 * dp).toInt()
            setPadding(pad, (8 * dp).toInt(), pad, 0)
        }
        val here = CheckBox(this).apply {
            setText(R.string.ocr_only_here)
            isChecked = ocrOnly()
        }
        content.addView(here)
        val always = app?.let {
            CheckBox(this).apply {
                text = getString(R.string.ocr_only_app, CaptureStore.replay?.saved?.appLabel ?: appLabel(it))
                isChecked = it in ocrOnlyApps()
            }
        }
        always?.let(content::addView)
        content.addView(TextView(this).apply {
            setText(R.string.ocr_only_note)
            setPadding(0, (8 * dp).toInt(), 0, 0)
        })
        here.setOnCheckedChangeListener { _, on ->
            ocrOnlyHere = on
            rescan()
        }
        always?.setOnCheckedChangeListener { _, on ->
            val apps = ocrOnlyApps().toMutableSet()
            if (on) apps += app else apps -= app
            getSharedPreferences(PREFS, MODE_PRIVATE).edit().putStringSet(KEY_OCR_ONLY_APPS, apps).apply()
            if (here.isChecked != on) here.isChecked = on else rescan()
        }
        AlertDialog.Builder(this)
            .setTitle(R.string.ocr_only)
            .setView(content)
            .setPositiveButton(R.string.done, null)
            .show()
    }

    /**
     * The screen read again, after OCR only was switched: from the boxes as captured, the app's
     * left out with OCR only, and what OCR read, which isn't read again. Boxes hidden and areas
     * read stay; joined and corrected ones are as captured again.
     */
    private fun rescan() {
        if (editing) endEdit()
        overlay.blocks = CaptureStore.blocks
        startScan(keepFixes = true)
        refreshMarks()
        showHint()
    }

    private fun saveNow() {
        val snapshot = snapshot()
        val app = applicationContext
        val screen = screenNumber
        val picture = CaptureStore.screenshot?.takeIf { CaptureStore.picture }
        // Not saved by itself as well (savePicture)
        if (picture != null && savedPicture?.picture?.get() !== picture) savedPicture = SavedPicture(picture, null)
        saver.execute {
            // A picture saved already (by itself, or with Save before): saved again in its place
            val previous = picture?.let { p -> savedPicture?.takeIf { it.picture.get() === p }?.file }
            val saved = runCatching {
                SavedScreens(app).save(snapshot).also { saved ->
                    if (picture == null) return@also
                    previous?.delete()
                    savedPicture = SavedPicture(picture, saved.file)
                }
            }.onFailure { Log.e(TAG, "Saving the screen failed", it) }
            runOnUiThread {
                saved.fold(
                    {
                        val message = app.resources.getQuantityString(R.plurals.save_screen_saved, it.boxes, it.boxes)
                        // Saved for a screen shown since: it stays saved, with nothing to undo here
                        if (screen != screenNumber || isDestroyed) return@runOnUiThread Toast.makeText(app, message, Toast.LENGTH_SHORT).show()
                        savedFile = it.file
                        showUndo(message)
                        if (!hasText) showTray()
                    },
                    { error -> Toast.makeText(app, app.getString(R.string.save_screen_failed, error.message ?: error.javaClass.simpleName), Toast.LENGTH_SHORT).show() },
                )
            }
        }
    }

    /**
     * Keeps the screen among the recent ones, if that's on (Saved screens): once per capture, when
     * OCR is done, not a replayed one.
     */
    private fun keepRecent() {
        if (CaptureStore.picture) return savePicture()
        if (CaptureStore.notLive || lastKept === CaptureStore.blocks) return
        if (!getSharedPreferences(PREFS, MODE_PRIVATE).getBoolean(SavedScreens.KEEP_RECENT, false)) return
        lastKept = CaptureStore.blocks
        val snapshot = snapshot()
        val app = applicationContext
        saver.execute { runCatching { SavedScreens(app, recent = true).save(snapshot) }.onFailure { Log.w(TAG, "Keeping the screen failed", it) } }
    }

    /**
     * Saves a picture opened in Hiroi (picked, shared or photographed) among the saved screens, if
     * that's on: once, when OCR is done, if it found text. Save saves it again in its place.
     */
    private fun savePicture() {
        val picture = CaptureStore.screenshot ?: return
        if (savedPicture?.picture?.get() === picture || overlay.blocks.isEmpty()) return
        if (!getSharedPreferences(PREFS, MODE_PRIVATE).getBoolean(SavedScreens.SAVE_PICTURES, true)) return
        savedPicture = SavedPicture(picture, null)
        val snapshot = snapshot()
        val app = applicationContext
        saver.execute {
            runCatching { SavedScreens(app).save(snapshot) }
                .onSuccess { saved -> if (savedPicture?.picture?.get() === picture) savedPicture = SavedPicture(picture, saved.file) }
                .onFailure { Log.w(TAG, "Saving the picture failed", it) }
        }
    }

    /** The screen as captured, with the boxes OCR found so far, to save */
    private fun snapshot(): Snapshot {
        val screen = windowManager.currentWindowMetrics.bounds
        val picture = CaptureStore.screenshot
        return Snapshot(
            // As captured, not as joined by hand
            blocks = overlay.blocks.flatMap { it.captured() },
            screenshot = picture,
            width = picture?.width ?: screen.width(),
            height = picture?.height ?: screen.height(),
            source = CaptureStore.source,
            ignored = CaptureStore.ignored,
            sourcePackage = CaptureStore.sourcePackage,
            appLabel = CaptureStore.pictureLabel ?: CaptureStore.sourcePackage?.let(::appLabel),
            assistUrl = CaptureStore.assistUrl,
            via = CaptureStore.via,
            ocrDone = !scanning,
            tree = CaptureStore.tree,
            // A photo's pixels take several megabytes saved losslessly, a screen's few
            lossy = CaptureStore.picture,
            removed = fixes.removed.toList(),
        )
    }

    /**
     * Translate, on the round button: every box's text translated and drawn over it, as Google
     * Lens does ([refreshScreenTranslation]), or the screen as it is again, whichever boxes were
     * held. Held ([slowly]), by LFM2, better and slower, also over the services' translations;
     * held again, the screen as it is. Boxes no service could translate are tried again.
     */
    private fun toggleScreenTranslation(slowly: Boolean = false) {
        if (slowly && !(screenTranslating && screenSlowly)) {
            Lfm2Translation.unavailable(this)?.let { return Toast.makeText(this, it, Toast.LENGTH_LONG).show() }
        }
        val on = if (slowly) !(screenTranslating && screenSlowly) else !screenTranslating
        // On, off or another way: no box held any more, and translated, it shows
        translatedBoxes.clear()
        screenTranslating = on
        if (on) screenSlowly = slowly
        // What was being translated isn't, LFM2's especially: it would keep the processor busy for a while
        screenGeneration++
        translatingTexts.clear()
        untranslated.clear()
        screenTranslationTold = false
        refreshScreenTranslation()
        showHint()
        showTranslateIcon()
    }

    /**
     * Every box's text that's a sentence (not a label) translated by LFM2 in the background into
     * the first language ([TranslationSettings.target]), up to four at once, as the overlay opens
     * and as OCR adds boxes, unless that's turned off ([TranslationSettings.background]) or LFM2
     * can't run here: [first]'s text (the box tapped) before the others waiting, which go from the
     * top of the screen down. LFM2 takes the next one as it has room ([Lfm2Translation]); a box
     * tapped meanwhile goes first, these standing still until it's done. Firefox's models then give
     * way to its translations ([Translations.cachedLfm2]), and those on the screen are replaced as
     * they come ([backgroundTranslated]).
     */
    private fun translateInBackground(first: String? = null) {
        val settings = TranslationSettings(this)
        if (!settings.background || Lfm2Translation.unavailable(this) != null) return
        // Into the first language as it's set now (the overlay may stay open while it's changed)
        val feed = backgroundFeed?.takeIf { it.target == settings.target } ?: backgroundFeedInto(settings.target)
        // Sentences, not labels: LFM2 translates a button's word worse than Firefox's models (保存: "Preservation")
        // Pictures' descriptions after the text on the screen
        val texts = overlay.blocks.sortedWith(compareBy({ it.description }, { it.bounds.top }, { it.bounds.left })).map { ScreenTranslation.source(it.text) }
            .filter { text -> text.any(Japanese::isJapanese) && (text.length >= BACKGROUND_MIN_LENGTH || text.any { it in SENTENCE_MARKS }) }.distinct()
        val waiting: Boolean
        synchronized(backgroundQueue) {
            for (text in texts) if (backgroundAsked.add(text)) backgroundQueue += text
            // From the top down, those the screen doesn't show any more last
            val place = texts.withIndex().associate { (i, text) -> text to i }
            backgroundQueue.sortBy { place[it] ?: Int.MAX_VALUE }
            first?.let(ScreenTranslation::source)?.takeIf { backgroundQueue.remove(it) }?.let { backgroundQueue.add(0, it) }
            waiting = backgroundQueue.isNotEmpty()
        }
        if (waiting) Lfm2Translation.background(this, feed)
    }

    /** What LFM2 translates in the background into [target]: this screen's boxes, asked for again in that language */
    private fun backgroundFeedInto(target: String): Lfm2Translation.Background {
        synchronized(backgroundQueue) {
            backgroundQueue.clear()
            backgroundAsked.clear()
            backgroundFailed.clear()
        }
        return Translations(this).inBackground(
            next = { synchronized(backgroundQueue) { backgroundQueue.removeFirstOrNull() }?.takeUnless { isDestroyed } },
            done = { text, translated ->
                translated.onSuccess { runOnUiThread { if (!isDestroyed) backgroundTranslated(text, it) } }.onFailure {
                    Log.w(TAG, "LFM2 couldn't translate a box in the background", it)
                    synchronized(backgroundQueue) { backgroundFailed += text }
                    runOnUiThread { if (!isDestroyed) showTranslateIcon() }
                }
            },
            target = target,
        ).also { backgroundFeed = it }
    }

    /**
     * LFM2's translation of a box's [text] back from the background: drawn over the boxes with
     * that text instead of Firefox's, if the screen shows theirs, and in the panel if it shows that box.
     */
    private fun backgroundTranslated(text: String, lfm2: String) {
        val boxes = overlay.blocks.map { it.text }.filter { ScreenTranslation.source(it) == text }
        var changed = false
        // Not instead of a service's, such as DeepL's
        for (box in boxes) if (screenTranslatedBy[box] == "firefox") {
            screenTranslations[box] = lfm2
            screenTranslatedBy[box] = "lfm2"
            changed = true
        }
        if (changed && translatedBoxes.any()) showScreenTranslations()
        if (changed) updateBadge()
        translation.translatedByLfm2(text, lfm2)
        shownBlock?.takeIf { it.text in boxes && translatedOver(it) }?.let { showBoxTranslation() }
    }

    /**
     * While the screen is translated, or boxes are held for their translation ([TranslatedBoxes]):
     * those boxes' texts not translated yet sent to the translation services, in their order (a
     * few at a time), or to LFM2 (文A held, or boxes held where it can), each drawn over its box
     * as soon as it's back. Translations are kept while the overlay is open, for boxes read
     * again, joined, corrected or held again.
     */
    private fun refreshScreenTranslation() {
        if (!translatedBoxes.any()) {
            overlay.translations = null
            overlay.pending = emptySet()
            return
        }
        // LFM2 for the screen only when asked for (文A held), as it takes about a second a box;
        // for boxes held, a few, whenever it can
        val slowly = if (screenTranslating) screenSlowly else Lfm2Translation.unavailable(this) == null
        if (screenTranslationsSlowly != slowly) {
            screenGeneration++
            screenTranslations.clear()
            screenTranslatedBy.clear()
            translatingTexts.clear()
            screenTranslationsSlowly = slowly
        }
        val inPlace = TranslationSettings(this).services.filter { it.inPlace }
        val services = if (slowly) listOf(TranslationService("lfm2")) else inPlace.filter { it.type != "lfm2" }
        if (services.isEmpty()) {
            translatedBoxes.clear()
            overlay.translations = null
            Toast.makeText(this, if (inPlace.isEmpty()) R.string.translation_no_services else R.string.translation_lfm2_not_screen, Toast.LENGTH_LONG).show()
            return
        }
        readableScreen()
        showScreenTranslations()
        val all = overlay.blocks.map { it.text }.distinct()
        val texts = all.filter { translatedBoxes.shows(it) && it !in screenTranslations && it !in translatingTexts && it !in untranslated }
        // DeepL: several boxes in one request, with the screen's text around them, which it doesn't count
        val deepl = services.first().type == "deepl"
        val context = if (deepl) all.joinToString("\n") { ScreenTranslation.source(it) }.take(TRANSLATION_CONTEXT_MAX) else null
        val generation = screenGeneration
        for (chunk in texts.chunked(if (deepl) DEEPL_BOXES_AT_ONCE else 1)) {
            translatingTexts += chunk
            screenTranslator.execute {
                if (generation != screenGeneration) return@execute
                val sources = chunk.associateWith { ScreenTranslation.source(it) }
                val results = runCatching {
                    Translations(this).translateAll(sources.values.toList(), services, context = context, screen = !slowly) { downloading ->
                        runOnUiThread { tellOnce(downloading) }
                    }
                }
                runOnUiThread {
                    if (isDestroyed || generation != screenGeneration) return@runOnUiThread
                    for ((text, source) in sources) screenTranslated(text, results.fold({ it.getValue(source) }, { Result.failure(it) }))
                }
            }
        }
        showPending()
        if (texts.isNotEmpty()) updateBadge()
    }

    /** The translations back for the boxes that show theirs, over them */
    private fun showScreenTranslations() {
        val shown = screenTranslations.filterKeys(translatedBoxes::shows)
        if (overlay.translations != shown) overlay.translations = shown
    }

    /** Boxes held for their translation, blanked until it's back */
    private fun showPending() {
        overlay.pending = translatingTexts.filter { it in translatedBoxes.heldTexts && translatedBoxes.shows(it) }.toSet()
    }

    /** A box's text translated, or not by any service: drawn over the boxes with that text, or left as it is */
    private fun screenTranslated(text: String, result: Result<Translations.Translated>) {
        translatingTexts -= text
        result.fold(
            {
                screenTranslations[text] = it.text
                screenTranslatedBy[text] = it.service.type
            },
            { error ->
                Log.w(TAG, "Couldn't translate a box", error)
                untranslated += text
                tellOnce(getString(R.string.translate_screen_failed, error.message ?: error.javaClass.simpleName))
            },
        )
        if (translatedBoxes.any()) showScreenTranslations()
        showPending()
        if (shownBlock?.text == text) showBoxTranslation()
        updateBadge()
    }

    /** [message] as a toast, the first time this Translate has something to say */
    private fun tellOnce(message: String) {
        if (isDestroyed || screenTranslationTold) return
        screenTranslationTold = true
        Toast.makeText(this, message, Toast.LENGTH_LONG).show()
    }

    /**
     * The frozen screen with pixels that can be read (Android's screenshot is a hardware bitmap),
     * for the colours of the app's text under its translation: copied once a screen, off the main
     * thread, before the translations it's for.
     */
    private fun readableScreen() {
        val frozen = overlay.frozen
        if (frozen === translationScreenOf) return
        translationScreenOf = frozen
        overlay.translationScreen = null
        if (frozen == null) return
        screenTranslator.execute {
            val copy = runCatching { if (frozen.config == Bitmap.Config.HARDWARE) frozen.copy(Bitmap.Config.ARGB_8888, false) else frozen }.getOrNull()
            runOnUiThread { if (!isDestroyed && overlay.frozen === frozen) overlay.translationScreen = copy }
        }
    }

    private fun toggleCompare() {
        comparing = !comparing
        // Its counts and the boxes' texts are in the stats
        if (comparing) statsShown = true
        showComparison()
        showHint()
    }

    /** A replayed screen's boxes and those saved with it, the app's and OCR's (null while OCR isn't done, or wasn't when it was saved) */
    private fun comparisons(): Pair<RustScreen.Comparison, RustScreen.Comparison?>? {
        val replay = CaptureStore.replay ?: return null
        // As read with the screen, not from areas by hand
        val now = overlay.blocks.flatMap { it.captured() }.filterNot { it.fromArea() }
        val saved = replay.savedBlocks.filterNot { it.fromArea() }
        val app = RustScreen.compare(saved.filterNot { it.ocr }, now.filterNot { it.ocr })
        val ocr = if (scanning || !replay.savedOcrDone) null else RustScreen.compare(saved.filter { it.ocr }, now.filter { it.ocr })
        return app to ocr
    }

    /** Outlines what differs from when the replayed screen was saved, while comparing */
    private fun showComparison() {
        val replay = CaptureStore.replay
        if (!comparing || replay == null) {
            overlay.gone = emptyList()
            overlay.flagged = emptyMap()
            return
        }
        // The overlay's boxes themselves, which the comparison hands back
        val now = overlay.blocks.flatMap { it.captured() }.filterNot { it.fromArea() }
        // OCR's boxes once OCR is done, and was when the screen was saved (the app's and OCR's never match each other)
        val ocrDone = !scanning && replay.savedOcrDone
        val comparison = RustScreen.compare(replay.savedBlocks.filterNot { it.fromArea() }.filter { !it.ocr || ocrDone }, now.filter { !it.ocr || ocrDone })
        overlay.gone = comparison.gone.map { Rect(it.bounds) }
        overlay.flagged = comparison.added.associateWith { OverlayView.ADDED } +
            comparison.changed.map { (_, block) -> block }.associateWith { OverlayView.CHANGED }
    }

    /** What differs from when the replayed screen was saved, for the hint, while comparing */
    private fun comparisonText(): String? {
        if (!comparing) return null
        val (app, ocr) = comparisons() ?: return null
        val replay = CaptureStore.replay!!
        fun line(text: String) = text.replace('\n', ' ').let { if (it.length > 40) it.take(39) + "…" else it }
        fun describe(name: Int, comparison: RustScreen.Comparison) = buildList {
            add(getString(R.string.compare_counts, getString(name), comparison.same.size, comparison.changed.size, comparison.gone.size, comparison.added.size))
            comparison.changed.take(MAX_LISTED).forEach { (saved, now) -> add("~ ${line(saved.text)} → ${line(now.text)}") }
            comparison.gone.take(MAX_LISTED).forEach { add("− ${line(it.text)}") }
            comparison.added.take(MAX_LISTED).forEach { add("+ ${line(it.text)}") }
        }
        val ocrLines = when {
            ocr != null -> describe(R.string.compare_ocr, ocr)
            !replay.savedOcrDone -> listOf(getString(R.string.compare_ocr_unsaved))
            else -> listOf(getString(R.string.compare_ocr_pending))
        }
        return (listOf(getString(R.string.compare_legend)) + describe(R.string.compare_app, app) + ocrLines).joinToString("\n")
    }

    /**
     * What the user selected in the panel, for {popup-selection-text} and Share: empty while the
     * selection is the looked-up word, which a lookup selects itself (as in Yomitan, where it's
     * only what the user selected in the popup).
     */
    private fun selectedText(): String {
        val text = textView.text
        val start = minOf(textView.selectionStart, textView.selectionEnd)
        val end = maxOf(textView.selectionStart, textView.selectionEnd)
        val word = lookedUp?.takeIf { it.second <= text.length }
        return if (start >= 0 && start < end && (start to end) != word) text.subSequence(start, end).toString() else ""
    }

    private fun themeDrawable(attr: Int) = obtainStyledAttributes(intArrayOf(attr)).let { attrs ->
        try {
            attrs.getDrawable(0)
        } finally {
            attrs.recycle()
        }
    }

    private fun themeColor(attr: Int): Int {
        val attrs = obtainStyledAttributes(intArrayOf(attr))
        try {
            return attrs.getColor(0, Color.WHITE)
        } finally {
            attrs.recycle()
        }
    }

    companion object {
        /** How many characters on either side of the cursor are split into words to find the one it's in */
        private const val CURSOR_CONTEXT = 40

        private const val TAG = "HiroiLookup"
        const val PREFS = "hiroi"

        /** Show the screen as it was when Hiroi was triggered, not the live one */
        const val KEY_FREEZE = "freeze_screen"

        /** Dim the screen behind the boxes, so they stand out */
        const val KEY_DIM = "dim_screen"

        /** How the boxes show on the screen ([OverlayView.BoxStyle]) */
        const val KEY_BOXES = "box_style"

        /** Pause the video or music playing while the overlay is open ([MediaPause]) */
        const val KEY_PAUSE_MEDIA = "pause_media"

        /** The apps whose screens OCR only reads, the app's own text left out */
        private const val KEY_OCR_ONLY_APPS = "ocr_only_apps"

        /** The round button in a box's row, smaller than on its own */
        private const val ROW_BADGE_DP = 40

        /** The round button's icons: their size, and how many to a row */
        private const val TRAY_ICON_DP = 48
        /** A box's text is translated by LFM2 in the background if it's this long, or has one of these */
        private const val BACKGROUND_MIN_LENGTH = 12
        private const val SENTENCE_MARKS = "。、！？!?…"

        /** How many of the round button's icons show at once, the rest as their row is scrolled */
        private const val TRAY_VISIBLE = 3
        private const val TRAY_ICON_MIN_DP = 32

        /** How long Undo shows after Save, and its colour on the dark bar */
        private const val UNDO_MS = 5000L
        private const val UNDO_COLOR = 0xFFA9C4FF.toInt()

        /** How many boxes' texts Translate sends to the services at once */
        private const val SCREEN_TRANSLATIONS_AT_ONCE = 3

        /** How many boxes' texts go to DeepL in one request: the first are back soon, with few requests */
        private const val DEEPL_BOXES_AT_ONCE = 10

        /** At most this much of the text around what's translated goes to DeepL with it */
        private const val TRANSLATION_CONTEXT_MAX = 4000

        /** Translate was on when the app below was scrolled, so the overlay opening again translates the screen too */
        @Volatile
        private var keepTranslating = false

        /** And by LFM2 (文A held) */
        @Volatile
        private var keepSlowly = false
        /** The boxes held for their translation, or back to their text, then ([TranslatedBoxes]): held again on the screen read */
        @Volatile
        private var keepHeld: Set<String> = emptySet()

        /** A swipe sideways over the panel's text to the next word or the one before: at least this far (dp), within this long (ms) */
        private const val SWIPE_DP = 48
        private const val SWIPE_MS = 500

        /** The panel let go this far (dp) past the top or bottom edge goes away */
        /** Pictures smaller than this (dp) either way get no sweep while OCR reads */
        private const val MIN_SWEEP_DP = 48

        /** How far (dp) the sheet is dragged to pull it up or slide it down a step */
        private const val SHEET_STEP_DP = 48

        /** How long the round button takes to fade out and back for a peek at the screen as it is */
        private const val PEEK_FADE_MS = 120L

        /** How far up, of the screen's height, a finger can move the frozen screen while the sheet is open */
        private const val MAX_LIFT = 0.7f

        /** How many boxes of each kind of difference the comparison lists by their text */
        private const val MAX_LISTED = 10

        /** The characters of a rule's name in the hint's line of marks, … included */

        /** The capture last kept among the recent screens, so it's kept once */
        @Volatile
        private var lastKept: Any? = null

        /** The picture saved last and its file (null while it's being saved), which saving it again replaces */
        private class SavedPicture(picture: Bitmap, val file: File?) {
            val picture = WeakReference(picture)
        }

        @Volatile
        private var savedPicture: SavedPicture? = null

        /** Whether the overlay is open showing the screen frozen as it was, which a new trigger keeps. */
        fun keepsFrozen(context: Context) = showing && CaptureStore.screenshot != null &&
            (CaptureStore.notLive || context.profilePreferences(PREFS).getBoolean(KEY_FREEZE, true))

        /** The overlay in front of everything, resumed: the assistant triggered again closes it ([closeInFront]) */
        private var inFront: WeakReference<LookupActivity>? = null

        /**
         * Closes the overlay if it's in front, as tapping the round button does: the power button
         * held again leaves Hiroi.
         */
        fun closeInFront(): Boolean {
            val shown = inFront?.get()?.takeUnless { it.isFinishing } ?: return false
            shown.finish()
            return true
        }

        /** The overlay on the screen, until it starts closing */
        private var opened: WeakReference<LookupActivity>? = null

        /** Whether the overlay is on the screen and not closing, unlike [showing], which goes on until it's gone */
        val open get() = opened?.get() != null

        /** True while the overlay is on screen; captures then skip Hiroi's own windows. */
        @Volatile
        var showing = false
            private set

        fun intent(context: Context): Intent =
            Intent(context, LookupActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

        /** The overlay on a picture ([CaptureStore.showPicture]): OCR reads it, and with [translate] each box is translated over it */
        fun showPicture(context: Context, translate: Boolean) {
            keepTranslating = translate
            keepSlowly = false
            context.startActivity(intent(context))
        }
    }
}
