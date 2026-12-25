package io.github.kvth.hiroi.translation

import android.content.Context
import android.os.Build
import io.github.kvth.hiroi.BuildConfig
import io.github.kvth.hiroi.R
import java.io.File

/**
 * Translation on the phone with LFM2 ([Lfm2Model]), run by llama.cpp ([Llm]): better than Firefox's
 * models with casual speech, slang and names, but a second or two a sentence, so for single
 * sentences only. The model is in the APK, read from it as it is, unless the APK is built without
 * it (-Phiroi.lfm2=false). Everything here blocks; call it off the main thread.
 */
object Lfm2Translation {
    /** The model loaded, kept for the next sentence: loading it takes a moment. */
    private var loaded = 0L

    /**
     * Whether this phone's processor runs Hiroi's llama.cpp: on phones an ARMv8.2 one with dot
     * products and half floats (2018's Cortex-A55/A75 on), on the emulator one with AVX and F16C.
     */
    val supported: Boolean by lazy {
        val features = runCatching { File("/proc/cpuinfo").readLines() }.getOrDefault(emptyList())
            .filter { it.startsWith("Features") || it.startsWith("flags") }
            .flatMap { it.substringAfter(':').trim().split(' ') }
            .toSet()
        when (Build.SUPPORTED_ABIS.firstOrNull()) {
            "arm64-v8a" -> features.containsAll(listOf("asimddp", "fphp", "asimdhp"))
            "x86_64" -> features.containsAll(listOf("avx", "f16c"))
            else -> false
        }
    }

    /** Whether this APK has LFM2 in it. */
    val inApk get() = BuildConfig.LFM2

    /** Why LFM2 can't translate here, to tell when it's asked for: not in this APK, or the processor too old; null if it can. */
    fun unavailable(context: Context): String? = when {
        !inApk -> context.getString(R.string.translation_lfm2_not_in_apk)
        !supported -> context.getString(R.string.translation_lfm2_unsupported)
        else -> null
    }

    /**
     * [text] from [source] in [target]: by LFM2 between Japanese and English, and on with
     * Firefox's models into or from another language.
     */
    fun translate(context: Context, text: String, target: String, source: String = TargetLanguage.JAPANESE): String {
        if (!inApk) throw TranslationException("LFM2 isn't in this build of Hiroi")
        if (!supported) throw TranslationException("This phone's processor is too old for LFM2")
        val steps = RustTranslation.lfm2Steps(source, target) ?: throw TranslationException("LFM2 only translates from or into Japanese")
        var current = text
        for (step in steps) {
            current = if (step.lfm2) generate(context, current, step.to) else OnDeviceTranslation.translate(context, current, step.to, source = step.from)
        }
        return current
    }

    @Synchronized
    private fun generate(context: Context, text: String, target: String): String = try {
        val lfm2 = RustTranslation.lfm2(target)
        if (loaded == 0L) {
            context.applicationContext.assets.openFd(lfm2.asset).use { model ->
                loaded = Llm.load(model.parcelFileDescriptor.fd, model.startOffset, Runtime.getRuntime().availableProcessors().coerceIn(1, 4))
            }
        }
        RustTranslation.lfm2Clean(String(Llm.generate(loaded, lfm2.prompt.toByteArray(), text.toByteArray(), lfm2.maxTokens)))
    } catch (e: RuntimeException) {
        throw TranslationException(e.message ?: e.javaClass.simpleName, e)
    } catch (e: java.io.IOException) {
        throw TranslationException(e.message ?: e.javaClass.simpleName, e)
    }
}
