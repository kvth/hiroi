package io.github.kvth.hiroi.translation

/**
 * Liquid AI's LFM2-350M-ENJP-MT, a small language model made to translate between Japanese and
 * English, which Hiroi runs on the phone (Llm in the app) for single sentences: it translates
 * casual speech, slang and names better than Firefox's models, in a second or two. In the APK
 * unless it's built without (-Phiroi.lfm2=false); the build downloads it from Hugging Face (LFM
 * Open License v1.0).
 */
object Lfm2Model {
    /** Where the APK has it, stored uncompressed */
    const val ASSET = "lfm2/model.gguf"

    /** At most this many tokens of translation: a long sentence's, with room to spare */
    const val MAX_TOKENS = 512

    /** A step of a translation: by LFM2 or by Firefox's models, [from] → [to] */
    data class Step(val lfm2: Boolean, val from: String, val to: String)

    /**
     * How [source] → [target] goes: LFM2 between Japanese and English, and Firefox's models
     * between English and another language (Japanese → English → German, German → English →
     * Japanese); none where neither side is Japanese.
     */
    fun steps(source: String, target: String): List<Step>? = when {
        source == target -> null
        source == JAPANESE && target == ENGLISH -> listOf(Step(true, JAPANESE, ENGLISH))
        source == ENGLISH && target == JAPANESE -> listOf(Step(true, ENGLISH, JAPANESE))
        source == JAPANESE -> listOf(Step(true, JAPANESE, ENGLISH), Step(false, ENGLISH, target))
        target == JAPANESE -> listOf(Step(false, source, ENGLISH), Step(true, ENGLISH, JAPANESE))
        else -> null
    }

    /** What LFM2 has to be told to translate into [target]; it translates nothing without it. */
    fun systemPrompt(target: String) = if (target == JAPANESE) "Translate to Japanese." else "Translate to English."

    /**
     * The model's answer as the translation: it sometimes starts a line with "- " as subtitles
     * do, which isn't in the text.
     */
    fun clean(answer: String): String = answer.trim().removePrefix("- ").trim()

    private const val JAPANESE = TargetLanguage.JAPANESE
    private const val ENGLISH = "en"
}
