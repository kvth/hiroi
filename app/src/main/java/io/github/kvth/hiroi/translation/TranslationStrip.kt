package io.github.kvth.hiroi.translation

import android.app.Activity
import android.app.AlertDialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.graphics.Color
import android.os.Handler
import android.os.Looper
import android.view.View
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import io.github.kvth.hiroi.R
import io.github.kvth.hiroi.TranslateActivity
import java.util.concurrent.Executors

/**
 * A line under the text being read that translates it: "文A Translate" until tapped (or right
 * away, with automatic translation), then the translation. What it translates comes from
 * [source] at that moment (null hides the strip), and DeepL gets the text it's in from
 * [context]. Long-press: other services, the Translate page, a translation app, copying the
 * translation. LFM2's translation shows as it grows. [translateSlowly] translates with LFM2, and
 * [translation] hands the translation on (the overlay's Share). A long translation scrolls within a
 * few lines. Without [offer], the strip shows only once something asks for the translation
 * ([toggle], or automatic translation), not the line offering it: the overlay's panel has a button
 * for it. Under it, a line for each of the other
 * languages chosen ([TranslationSettings.moreTargets]), "文A Deutsch" until tapped, then the
 * translation into it; the first language's line is the one LFM2's and the overlay's translations
 * show in.
 */
class TranslationStrip(
    private val activity: Activity,
    private val context: () -> String? = { null },
    private val offer: Boolean = true,
    private val source: () -> String?,
) {
    private val dp = activity.resources.displayMetrics.density
    private val worker = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())
    private val primary = themeColor(android.R.attr.textColorPrimary)
    private val secondary = themeColor(android.R.attr.textColorSecondary)
    private var generation = 0

    /** The text the strip shows a translation (or its progress) for; null while it offers one. */
    private var shownFor: String? = null
    private var translation: String? = null
    private var translatedBy: String? = null // the service type of [translation]
    private var busy = false // translating what it's shown for

    /** Waiting for the translation of what it shows ([translation]): told when it's there, or there's none */
    private val waiting = mutableListOf<(Result<String>) -> Unit>()

    /** The translation shown of what it's for now, if there's one */
    val shown: String? get() = translation?.takeIf { shownFor != null && shownFor == source() }
    private val autoTranslate = Runnable { source()?.let { translate(it, auto = true) } }

    private val textView = TextView(activity).apply {
        textSize = 16f
        setPadding(0, (6 * dp).toInt(), 0, (6 * dp).toInt())
        setOnClickListener { translate() }
        setOnLongClickListener { menu(); true }
    }

    private val maxHeight = (activity.resources.displayMetrics.heightPixels * MAX_HEIGHT_OF_SCREEN).toInt()

    private val lines = LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
        addView(textView)
    }

    /** The other languages' lines, as many as are chosen when the text changes */
    private val more = mutableListOf<More>()

    val view: View = object : ScrollView(activity) {
        override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) = super.onMeasure(
            widthMeasureSpec,
            MeasureSpec.makeMeasureSpec(maxHeight, MeasureSpec.AT_MOST),
        )
    }.apply {
        addView(lines)
        visibility = View.GONE
    }

    /** A line translating into [target] when tapped: what it shows the translation of, or null while it offers one */
    private inner class More(val target: String) {
        private val name = TargetLanguage.of(target).name
        private var shownFor: String? = null
        private var translation: String? = null
        private var generation = 0

        val view = TextView(activity).apply {
            textSize = 16f
            setPadding(0, (6 * dp).toInt(), 0, (6 * dp).toInt())
            setOnClickListener { translate() }
            setOnLongClickListener {
                translation?.let { copy(it) }
                translation != null
            }
        }

        /** Offering again, unless it's for [text] */
        fun forText(text: String) {
            if (shownFor != null && shownFor != text) reset()
        }

        fun reset() {
            generation++
            shownFor = null
            translation = null
            show(activity.getString(R.string.translation_offer_in, name), secondary)
        }

        fun translate() {
            val text = source() ?: return
            if (text == shownFor) return
            val services = TranslationSettings(activity).services.filter { it.inPlace }
            if (services.isEmpty()) return show(activity.getString(R.string.translation_no_services), secondary)
            val generation = ++generation
            val around = context()
            shownFor = text
            translation = null
            show(activity.getString(R.string.translation_translating), secondary)
            worker.execute {
                val result = runCatching {
                    Translations(activity).translate(text, services, target = target, context = around, onText = { soFar ->
                        activity.runOnUiThread {
                            if (generation == this.generation) show(activity.getString(R.string.translation_in, name, soFar), secondary)
                        }
                    })
                }
                activity.runOnUiThread {
                    if (generation != this.generation || activity.isDestroyed) return@runOnUiThread
                    result.fold(
                        { translated ->
                            translation = translated.text
                            show(activity.getString(R.string.translation_in, name, translated.text), primary)
                            view.contentDescription = activity.getString(R.string.translation_by, translated.text, TranslationServices.label(activity, translated.service, withDetail = false))
                        },
                        { error ->
                            // Tapping again tries again.
                            shownFor = null
                            show(activity.getString(R.string.translation_failed, error.message ?: error.javaClass.simpleName), secondary)
                        },
                    )
                }
            }
        }

        private fun show(text: String, color: Int) {
            view.text = text
            view.setTextColor(color)
            view.contentDescription = null
        }
    }

    /** The other languages' lines for the languages chosen now, those for another text than [text] offering their translation again */
    private fun prepareMore(text: String) {
        val targets = TranslationSettings(activity).moreTargets
        if (more.map { it.target } != targets) {
            for (line in more) lines.removeView(line.view)
            more.clear()
            for (target in targets) more += More(target).also { lines.addView(it.view) }
            more.forEach { it.reset() }
        }
        more.forEach { it.forText(text) }
    }

    /** "文A Translate", or with other languages' lines under it, "文A" and the first language */
    private fun offerText() = if (more.isEmpty()) {
        activity.getString(R.string.translation_offer)
    } else {
        activity.getString(R.string.translation_offer_in, TargetLanguage.of(TranslationSettings(activity).target).name)
    }

    /**
     * The text to translate may have changed: offers to translate it, or translates it after a
     * moment with automatic translation (a lookup that follows a tap may change it again). A
     * translation of the same text stays.
     */
    fun refresh() {
        main.removeCallbacks(autoTranslate)
        val text = source()
        if (text.isNullOrBlank()) {
            generation++
            shownFor = null
            busy = false
            told(null)
            view.visibility = View.GONE
            return
        }
        if (text == shownFor) return
        generation++
        shownFor = null
        translation = null
        busy = false
        told(null)
        prepareMore(text)
        if (offer) {
            view.visibility = View.VISIBLE
            show(offerText(), secondary)
        } else {
            view.visibility = View.GONE
        }
        if (TranslationSettings(activity).auto) main.postDelayed(autoTranslate, AUTO_DELAY_MS)
    }

    /** The translation shown, as [translate] does, or hidden again if it shows (without [offer]) */
    fun toggle() {
        val text = source() ?: return
        if (!offer && view.visibility == View.VISIBLE && text == shownFor) {
            main.removeCallbacks(autoTranslate)
            generation++
            shownFor = null
            translation = null
            busy = false
            told(null)
            view.visibility = View.GONE
            return
        }
        translate()
    }

    /**
     * LFM2 translated [text] meanwhile, in the background ([lfm2]): shown instead of the translation
     * of it Firefox's models made, if that's shown; not instead of a service's, such as DeepL's.
     */
    fun translatedByLfm2(text: String, lfm2: String) {
        val shown = shownFor ?: return
        if (busy || translation == null || translatedBy != "firefox" || ScreenTranslation.source(shown) != text) return
        translation = lfm2
        translatedBy = "lfm2"
        show(lfm2, primary)
        textView.contentDescription = activity.getString(R.string.translation_by, lfm2, TranslationServices.label(activity, TranslationService("lfm2"), withDetail = false))
    }

    /** Translates what it's for now with LFM2, better and slower, whatever the services' order; or says why it can't. */
    fun translateSlowly() {
        val text = source() ?: return
        Lfm2Translation.unavailable(activity)?.let { return Toast.makeText(activity, it, Toast.LENGTH_LONG).show() }
        translate(text, auto = false, services = listOf(TranslationService("lfm2")))
    }

    /**
     * [onTranslation] gets the translation of what it's for now, as shown: translated (and shown)
     * first if it isn't yet, by the services that show one; a failure if none has one.
     */
    fun translation(onTranslation: (Result<String>) -> Unit) {
        val text = source() ?: return onTranslation(Result.failure(TranslationException(activity.getString(R.string.translation_no_services))))
        shown?.let { return onTranslation(Result.success(it)) }
        if (text != shownFor || !busy) {
            if (!translate(text, auto = false, services = TranslationSettings(activity).services.filter { it.inPlace })) {
                return onTranslation(Result.failure(TranslationException(activity.getString(R.string.translation_no_services))))
            }
        }
        waiting += onTranslation
    }

    /** Those [waiting] told the translation, or that there's none (null: what it was for isn't shown any more) */
    private fun told(translated: String?, error: Throwable? = null) {
        if (waiting.isEmpty()) return
        val result = translated?.let { Result.success(it) }
            ?: Result.failure(error ?: TranslationException(activity.getString(R.string.translation_no_services)))
        val told = waiting.toList()
        waiting.clear()
        told.forEach { it(result) }
    }

    /** [translated] as [text]'s translation, one already in hand (the overlay's, drawn over the box): no service is asked. */
    fun showTranslation(text: String, translated: String) {
        main.removeCallbacks(autoTranslate)
        prepareMore(text)
        generation++
        busy = false
        shownFor = text
        translation = translated
        view.visibility = View.VISIBLE
        show(translated, primary)
        told(translated)
    }

    /** Translates what it's for now, as a tap on it does, unless that's translated already, or being translated. */
    fun translate() {
        source()?.let { text -> if (text != shownFor || translation == null && !busy) translate(text, auto = false) }
    }

    /**
     * Translates [text] with the services in their order; a tap may send it to the app first in the
     * list. False if nothing is translated here.
     */
    private fun translate(text: String, auto: Boolean, services: List<TranslationService>? = null): Boolean {
        main.removeCallbacks(autoTranslate)
        val settings = TranslationSettings(activity)
        val list = services ?: settings.services
        if (!auto && list.firstOrNull()?.type == "app") {
            Translations.sendToApp(activity, text)
            return false
        }
        if (list.none { it.inPlace }) {
            if (!auto) {
                view.visibility = View.VISIBLE
                show(activity.getString(R.string.translation_no_services), secondary)
            }
            return false
        }
        val generation = ++generation
        val around = context()
        prepareMore(text)
        view.visibility = View.VISIBLE
        shownFor = text
        translation = null
        busy = true
        show(activity.getString(R.string.translation_translating), secondary)
        worker.execute {
            val result = runCatching {
                Translations(activity).translate(text, list, context = around, onText = { soFar ->
                    activity.runOnUiThread { if (generation == this.generation) grow(soFar) }
                }) { downloading ->
                    activity.runOnUiThread { if (generation == this.generation) show(downloading, secondary) }
                }
            }
            activity.runOnUiThread {
                if (generation != this.generation || activity.isDestroyed) return@runOnUiThread
                busy = false
                result.fold(
                    { translated ->
                        translation = translated.text
                        translatedBy = translated.service.type
                        show(translated.text, primary)
                        textView.contentDescription = activity.getString(R.string.translation_by, translated.text, TranslationServices.label(activity, translated.service, withDetail = false))
                        told(translated.text)
                    },
                    { error ->
                        // Tapping again tries again.
                        translation = null
                        show(activity.getString(R.string.translation_failed, error.message ?: error.javaClass.simpleName), secondary)
                        told(null, error)
                    },
                )
            }
        }
        return true
    }

    /** Other services, the Translate page, a translation app, copying the translation */
    fun menu() {
        val text = source() ?: return
        val services = TranslationSettings(activity).services.filter { it.inPlace }.distinct()
        val items = mutableListOf<Pair<String, () -> Unit>>()
        for (service in services) {
            items += activity.getString(R.string.translation_with, TranslationServices.label(activity, service, withDetail = false)) to {
                translate(text, auto = false, services = listOf(service))
            }
        }
        items += activity.getString(R.string.translation_open_page) to {
            activity.startActivity(TranslateActivity.intent(activity, text).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
        items += activity.getString(R.string.translation_send_to_app) to { Translations.sendToApp(activity, text, choose = true) }
        translation?.let { translated -> items += activity.getString(R.string.translation_copy) to { copy(translated) } }
        AlertDialog.Builder(activity)
            .setItems(items.map { it.first }.toTypedArray()) { _, which -> items[which].second() }
            .show()
    }

    private fun copy(text: String) {
        activity.getSystemService(ClipboardManager::class.java)
            .setPrimaryClip(ClipData.newPlainText(activity.getString(R.string.app_name), text))
    }

    private fun show(text: String, color: Int) {
        textView.text = text
        textView.setTextColor(color)
        textView.contentDescription = null
        view.scrollTo(0, 0)
    }

    /** The translation so far, its scroll as it is: it may be read already */
    private fun grow(soFar: String) {
        textView.text = soFar
    }

    fun close() {
        main.removeCallbacks(autoTranslate)
        worker.shutdownNow()
    }

    private fun themeColor(attr: Int): Int {
        val attrs = activity.obtainStyledAttributes(intArrayOf(attr))
        try {
            return attrs.getColor(0, Color.GRAY)
        } finally {
            attrs.recycle()
        }
    }

    private companion object {
        const val AUTO_DELAY_MS = 600L
        const val MAX_HEIGHT_OF_SCREEN = 0.15f
    }
}
