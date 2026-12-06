package io.github.kvth.hiroi.ocr

import android.content.Context
import io.github.kvth.hiroi.LookupActivity
import io.github.kvth.hiroi.settings.profilePreferences

/**
 * Which OCR reads the screenshot (Setup → OCR): PaddleOCR's open models, the default, or Google ML
 * Kit's recognizer, which Hiroi had before. [key] is how it's kept (the profile's settings, and a
 * saved screen's capture.json).
 */
enum class OcrEngine(val key: String) {
    PADDLE("paddle"),
    MLKIT("mlkit");

    companion object {
        const val KEY = "ocr_engine"

        fun of(key: String?) = entries.firstOrNull { it.key == key }

        /** The one chosen in the current profile */
        fun chosen(context: Context) = of(context.profilePreferences(LookupActivity.PREFS).getString(KEY, null)) ?: PADDLE

        fun choose(context: Context, engine: OcrEngine) = context.profilePreferences(LookupActivity.PREFS).edit().putString(KEY, engine.key).apply()
    }
}
