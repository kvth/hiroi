package io.github.kvth.hiroi.translation

import android.app.Activity
import android.app.AlertDialog
import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.util.Log
import android.widget.Toast
import io.github.kvth.hiroi.R

/**
 * Translates with the services set up, in their order, until one has a translation: Japanese,
 * or into Japanese on the Translate page.
 * Translations are kept for a while, so tapping a sentence again (or a card made from it) asks
 * no service again. Blocks; call it off the main thread.
 */
class Translations(context: Context) {
    private val appContext = context
    private val settings = TranslationSettings(context)

    class Translated(val text: String, val service: TranslationService)

    /**
     * [text] from [source] in [target] by the first of [services] that has a translation ("app"
     * doesn't count); DeepL also gets the [context] it's in. [onText] gets LFM2's translation so
     * far as it grows, on another thread. [onDownload] is called with what's said before
     * Firefox's models are downloaded. Throws [TranslationException] with each
     * service's reason when none has one.
     */
    fun translate(
        text: String,
        services: List<TranslationService> = settings.services,
        target: String = settings.target,
        source: String = TargetLanguage.JAPANESE,
        context: String? = null,
        onText: ((String) -> Unit)? = null,
        onDownload: (String) -> Unit = {},
    ): Translated = translateAll(listOf(text), services, target, source, context, onText = onText?.let { { _, soFar -> it(soFar) } }, onDownload = onDownload).getValue(text).getOrThrow()

    /**
     * Each of [texts] by the first of [services] that has a translation for it: DeepL translates
     * those it's given in one request, Firefox's models in one go, LFM2 up to four at once, the
     * other services one at a time. LFM2 translates single sentences, so not for the whole
     * [screen] (文A), where it would take seconds a box. A text no service could translate has a
     * [TranslationException] with each one's reason.
     */
    fun translateAll(
        texts: List<String>,
        services: List<TranslationService> = settings.services,
        target: String = settings.target,
        source: String = TargetLanguage.JAPANESE,
        context: String? = null,
        screen: Boolean = false,
        onText: ((String, String) -> Unit)? = null,
        onDownload: (String) -> Unit = {},
    ): Map<String, Result<Translated>> {
        val formality = settings.formality
        val done = HashMap<String, Translated>()
        val errors = HashMap<String, MutableList<String>>()
        var left = texts.distinct()
        for (service in services.filter { it.inPlace && !(screen && it.type == "lfm2") }) {
            if (left.isEmpty()) break
            // DeepL's translation may differ with the text around it and the formality asked for
            val extra = if (service.type == "deepl") listOf(context.orEmpty(), formality) else emptyList()
            fun key(text: String) = (listOf(service.type, service.url, source, target, text) + extra).joinToString("\u0000")
            // Translated by LFM2 already (in the background, or held): that, better, rather than
            // Firefox's, even one kept from before (a line of the panel's, LFM2's still coming then)
            if (service.type == "firefox" && settings.background) for (text in left) cachedLfm2(text, target, source)?.let { done[text] = Translated(it, LFM2) }
            val asked = left.filterTo(mutableListOf()) { text -> text !in done && synchronized(cache) { cache[key(text)] }?.let { done[text] = Translated(it, service) } == null }
            fun failed(text: String, e: Throwable) {
                errors.getOrPut(text) { mutableListOf() } += "${TranslationServices.label(appContext, service, withDetail = false)}: ${e.message ?: e.javaClass.simpleName}"
            }
            fun translated(text: String, translation: String) {
                if (translation.isEmpty()) return failed(text, TranslationException("Empty translation"))
                synchronized(cache) { cache[key(text)] = translation }
                done[text] = Translated(translation, service)
            }
            if (service.type == "lfm2") {
                val translations = if (asked.isEmpty()) emptyMap() else try {
                    Lfm2Translation.translateAll(appContext, asked, target, source, onText)
                } catch (e: Exception) {
                    Log.w(TAG, "lfm2 couldn't translate", e)
                    asked.forEach { failed(it, e) }
                    emptyMap()
                }
                for ((text, translation) in translations) translation.fold({ translated(text, it) }, { failed(text, it) })
            } else if (service.type == "deepl" || service.type == "firefox") {
                try {
                    val translations = if (service.type == "deepl") {
                        RustTranslation.translateAll(appContext, service, asked, target, source, context, formality)
                    } else if (asked.isEmpty()) {
                        emptyList()
                    } else {
                        if (!OnDeviceTranslation.isReady(appContext, target, source)) onDownload(appContext.getString(R.string.translation_downloading))
                        OnDeviceTranslation.translateAll(appContext, asked, target, source = source)
                    }
                    translations.forEachIndexed { i, translation -> translated(asked[i], translation) }
                } catch (e: Exception) {
                    Log.w(TAG, "${service.type} couldn't translate", e)
                    asked.forEach { failed(it, e) }
                }
            } else {
                for (text in asked) {
                    try {
                        translated(text, RustTranslation.translate(appContext, service, text, target, source))
                    } catch (e: Exception) {
                        Log.w(TAG, "${service.type} couldn't translate", e)
                        failed(text, e)
                    }
                }
            }
            left = left.filter { it !in done }
        }
        return texts.associateWith { text ->
            done[text]?.let { Result.success(it) }
                ?: Result.failure(TranslationException(errors[text]?.joinToString("\n") ?: appContext.getString(R.string.translation_no_services)))
        }
    }

    /**
     * The texts [next] gives (null for none now) translated by LFM2 from Japanese into [target]
     * whenever no one waits for a translation of it ([Lfm2Translation.background]), each one's
     * translation, or why it has none, given to [done] on a thread of LFM2's; those translated
     * before at once. Kept as the others are, so Firefox's models give way to them ([cachedLfm2]).
     * The [Lfm2Translation.Background] to pass to [Lfm2Translation.background] when [next] has new
     * texts, and to stop it with.
     */
    fun inBackground(next: () -> String?, done: (String, Result<String>) -> Unit, target: String = settings.target): Lfm2Translation.Background =
        Lfm2Translation.Background(
            target,
            next = {
                generateSequence(next).firstOrNull { text ->
                    val cached = synchronized(cache) { cache[lfm2Key(text, target, TargetLanguage.JAPANESE)] }
                    cached?.let { done(text, Result.success(it)) }
                    cached == null
                }
            },
            done = { text, result ->
                val translation = result.mapCatching { it.ifEmpty { throw TranslationException("Empty translation") } }
                translation.onSuccess { synchronized(cache) { cache[lfm2Key(text, target, TargetLanguage.JAPANESE)] = it } }
                done(text, translation)
            },
        )

    companion object {
        private const val TAG = "HiroiTranslation"
        private val LFM2 = TranslationService("lfm2")

        /** Where LFM2's translation of [text] is kept, as [translateAll] keeps it */
        private fun lfm2Key(text: String, target: String, source: String) = listOf(LFM2.type, LFM2.url, source, target, text).joinToString("\u0000")

        /**
         * LFM2's translation of [text], if it has made one: of the text as one piece
         * ([ScreenTranslation.source]), as the screen's boxes are translated, so a box's text with
         * its lines apart (the panel's) finds the same.
         */
        fun cachedLfm2(text: String, target: String, source: String = TargetLanguage.JAPANESE): String? {
            val keys = listOf(text, ScreenTranslation.source(text)).distinct().map { lfm2Key(it, target, source) }
            return synchronized(cache) { keys.firstNotNullOfOrNull { cache[it] } }
        }
        private const val CACHE_SIZE = 200

        /** Translations by service, language and text, the least recently used dropped first */
        private val cache = object : LinkedHashMap<String, String>(64, 0.75f, true) {
            override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, String>?) = size > CACHE_SIZE
        }

        /**
         * Sends [text] to the translation app chosen before, or asks which one when [choose] is
         * set or none is (apps that take Android's "translate" intent or translate selected text).
         */
        fun sendToApp(activity: Activity, text: String, choose: Boolean = false) {
            val settings = TranslationSettings(activity)
            val saved = settings.app
            if (!choose && saved != null) {
                try {
                    activity.startActivity(intent(saved.first, text).setComponent(saved.second))
                    return
                } catch (e: ActivityNotFoundException) {
                    settings.app = null
                }
            }
            val apps = LinkedHashMap<ComponentName, Pair<String, CharSequence>>()
            for (action in listOf(Intent.ACTION_TRANSLATE, Intent.ACTION_PROCESS_TEXT)) {
                for (info in query(activity, intent(action, text))) {
                    val component = ComponentName(info.activityInfo.packageName, info.activityInfo.name)
                    if (component.packageName == activity.packageName || component in apps) continue
                    val label = info.loadLabel(activity.packageManager).toString()
                    val app = info.activityInfo.applicationInfo.loadLabel(activity.packageManager).toString()
                    apps[component] = action to if (label == app) app else "$label · $app"
                }
            }
            if (apps.isEmpty()) {
                Toast.makeText(activity, R.string.translation_no_app, Toast.LENGTH_LONG).show()
                return
            }
            val entries = apps.entries.toList()
            AlertDialog.Builder(activity)
                .setTitle(R.string.translation_choose_app)
                .setItems(entries.map { it.value.second }.toTypedArray()) { _, which ->
                    val (component, choice) = entries[which]
                    settings.app = choice.first to component
                    activity.startActivity(intent(choice.first, text).setComponent(component))
                }
                .show()
        }

        private fun intent(action: String, text: String): Intent = when (action) {
            Intent.ACTION_TRANSLATE -> Intent(action).putExtra(Intent.EXTRA_TEXT, text)
            else -> Intent(action).setType("text/plain")
                .putExtra(Intent.EXTRA_PROCESS_TEXT, text)
                .putExtra(Intent.EXTRA_PROCESS_TEXT_READONLY, true)
        }

        private fun query(activity: Activity, intent: Intent) = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            activity.packageManager.queryIntentActivities(intent, PackageManager.ResolveInfoFlags.of(0))
        } else {
            @Suppress("DEPRECATION")
            activity.packageManager.queryIntentActivities(intent, 0)
        }
    }
}
