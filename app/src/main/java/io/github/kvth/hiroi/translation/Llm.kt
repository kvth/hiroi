package io.github.kvth.hiroi.translation

/**
 * llama.cpp, which runs LFM2 (app/src/main/cpp, hiroi_llm): a handle to a loaded model, freed by
 * hand. Texts go as UTF-8 bytes. Not thread-safe; [Lfm2Translation] calls it from one thread, and
 * only on a processor it's built for ([Lfm2Translation.supported]), as loading it elsewhere would
 * crash.
 */
internal object Llm {
    init {
        System.loadLibrary("hiroi_llm")
    }

    /** The model at [offset] in the file [fd] is open on (the APK), run with [threads] threads and room for [atOnce] texts at once. Throws RuntimeException. */
    external fun load(fd: Int, offset: Long, threads: Int, atOnce: Int): Long

    /** The model's answer to [system] and [text], at most [maxTokens] tokens. Throws RuntimeException. */
    external fun generate(model: Long, system: ByteArray, text: ByteArray, maxTokens: Int): ByteArray

    /**
     * The model's answers to [system] and each text [feed] gives, as [generate]'s, up to [load]'s
     * atOnce at a time; while someone waits for any of them, the others stand still. Returns once
     * the feed has none and every text is done. Throws RuntimeException.
     */
    external fun generateEach(model: Long, system: ByteArray, maxTokens: Int, feed: Feed)

    /** Texts for [generateEach], and their answers; called on its thread */
    interface Feed {
        /** The next text, asked whenever there's room for one, with [onlyWaited] one that someone waits for; null for none now */
        fun next(onlyWaited: Boolean): ByteArray?

        /** Whether someone waits for the text at [index] now, asked before every step */
        fun waited(index: Int): Boolean

        /** The [answer] so far of the text at [index], one that's waited for */
        fun grown(index: Int, answer: ByteArray)

        /** The text at [index] (numbered in the order [next] gave them) is done: its [answer], or why it has none; false stops them all */
        fun done(index: Int, answer: ByteArray?, error: String?): Boolean
    }
}
