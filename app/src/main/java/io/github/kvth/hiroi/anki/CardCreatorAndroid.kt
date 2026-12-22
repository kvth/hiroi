package io.github.kvth.hiroi.anki

import android.content.Context
import android.graphics.Bitmap
import io.github.kvth.hiroi.audio.AudioSettings
import io.github.kvth.hiroi.audio.wordAudio
import io.github.kvth.hiroi.dictionary.DictionaryDb
import io.github.kvth.hiroi.dictionary.DictionarySettings
import io.github.kvth.hiroi.dictionary.get
import java.io.ByteArrayOutputStream
import java.io.File

// Making cards on the phone: Yomitan's templates run in a WebView ([AnkiTemplates]), screenshots are Bitmaps.

/** The card creator with the user's settings */
fun CardCreator(context: Context, settings: AnkiSettings, clipboard: () -> String? = { null }) =
    CardCreator(
        settings.cardFormat, settings.client(), YomitanRenderer(context, settings), settings.wordAudio, clipboard,
        DictionaryDb.get(context)::findMedia, AudioSettings(context).sources, AudioSettings(context).wordAudio(context),
        screenshotFormat = settings.screenshotFormat, screenshotQuality = settings.screenshotQuality,
        styles = NoteTypeStyles(context).takeIf { settings.dedupStyles },
        updateNoteType = settings.updateNoteTypeCss,
    )

fun NoteTypeStyles(context: Context) = NoteTypeStyles(File(context.filesDir, "note-type-styles.json"))

fun Bitmap.asScreenshot() = Screenshot { format, quality ->
    val (compressFormat, level) = when (format) {
        "jpeg" -> Bitmap.CompressFormat.JPEG to quality
        "webp" -> Bitmap.CompressFormat.WEBP_LOSSY to quality
        "webp-lossless" -> Bitmap.CompressFormat.WEBP_LOSSLESS to LOSSLESS_EFFORT
        else -> Bitmap.CompressFormat.PNG to 100
    }
    ByteArrayOutputStream().also { compress(compressFormat, level, it) }.toByteArray()
}

/** Lossless WebP's effort, as for saved screens: lower is faster and a bit bigger */
private const val LOSSLESS_EFFORT = 30

/** Renders with Yomitan's note builder in the phone's WebView ([AnkiTemplates]) */
fun YomitanRenderer(
    context: Context,
    settings: AnkiSettings,
    format: CardFormat = settings.cardFormat,
    templates: String? = settings.fieldTemplates,
) = YomitanRenderer(DictionaryDb.get(context), { DictionarySettings(context) }, settings, format, templates) { method, args -> AnkiTemplates.call(context, method, args) }
