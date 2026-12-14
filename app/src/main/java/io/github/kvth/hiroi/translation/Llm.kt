package io.github.kvth.hiroi.translation

/**
 * llama.cpp, which runs LFM2 (app/src/main/cpp, hiroi_llm): a handle to a loaded model, freed by
 * hand. Texts go as UTF-8 bytes. Not thread-safe; [Lfm2Translation] calls it one at a time, and
 * only on a processor it's built for ([Lfm2Translation.supported]), as loading it elsewhere would
 * crash.
 */
internal object Llm {
    init {
        System.loadLibrary("hiroi_llm")
    }

    /** The model at [offset] in the file [fd] is open on (the APK), run with [threads] threads. Throws RuntimeException. */
    external fun load(fd: Int, offset: Long, threads: Int): Long

    /** The model's answer to [system] and [text], at most [maxTokens] tokens. Throws RuntimeException. */
    external fun generate(model: Long, system: ByteArray, text: ByteArray, maxTokens: Int): ByteArray
}
