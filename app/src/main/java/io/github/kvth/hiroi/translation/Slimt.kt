package io.github.kvth.hiroi.translation

/**
 * slimt, which runs Firefox's translation models (app/src/main/cpp): handles to its service and
 * models, which are freed by hand. Texts go as UTF-8 bytes. Not thread-safe; [OnDeviceTranslation]
 * calls it one at a time.
 */
internal object Slimt {
    init {
        System.loadLibrary("hiroi_translation")
    }

    external fun newService(): Long

    external fun freeService(service: Long)

    /** A model from its files; [targetVocabulary] only for models with a vocabulary for each language. Throws RuntimeException. */
    external fun newModel(model: String, vocabulary: String, targetVocabulary: String?, shortlist: String): Long

    external fun freeModel(model: Long)

    /** Each of [texts] by [model], and then by [pivot] unless it's 0 (Japanese → English → German) */
    external fun translate(service: Long, model: Long, pivot: Long, texts: Array<ByteArray>): Array<ByteArray>
}
