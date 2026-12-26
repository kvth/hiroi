package io.github.kvth.hiroi

/**
 * Hiroi's Rust core (rust/crates/hiroi-android, libhiroi_android.so in the APK), its native
 * methods. Each throws a RuntimeException if the Rust fails or panics (no panic gets past it).
 * Called through the classes that wrap them: [io.github.kvth.hiroi.ocr.RustOcr], [RustCore],
 * [DictionaryLookup], [io.github.kvth.hiroi.dictionary.RustDictionaries],
 * [io.github.kvth.hiroi.stats.RustHistory], [io.github.kvth.hiroi.anki.FieldPreview] and [RustScreen].
 */
internal object HiroiNative {
    init {
        System.loadLibrary("hiroi_android")
    }

    /** Told where OCR found the lines, before it reads them: left, top, right, bottom of each */
    fun interface OcrFound {
        fun found(boxes: IntArray)
    }

    /**
     * What the Rust asks of Kotlin, from any thread: [call] with a method's name and its
     * arguments as text (JSON where there are several), answering as text (JSON where there's
     * more than one thing) or null. What it throws goes back to the Rust as an error.
     */
    fun interface Bridge {
        fun call(method: String, args: String): String?
    }

    /** A [Bridge] that bytes go across too: [bytes] answers with them, [send] gets them */
    interface BytesBridge : Bridge {
        fun bytes(method: String, args: String): ByteArray?

        fun send(method: String, args: String, data: ByteArray): String?
    }

    /** An OCR engine with these models (det.onnx's and rec.onnx's bytes, characters.txt's text): its handle */
    @JvmStatic external fun ocrLoad(detector: ByteArray, recognizer: ByteArray, characters: String): Long

    @JvmStatic external fun ocrClose(handle: Long)

    /** What runs OCR's models in this build: "ONNX Runtime" or "tract" */
    @JvmStatic external fun ocrEngine(): String

    /** Gets the detector ready for pictures [width] by [height]; takes a while */
    @JvmStatic external fun ocrWarmUp(handle: Long, width: Int, height: Int)

    /** The lines in the picture ([pixels] ARGB, row by row), as RustOcr reads them: an int[] and a String */
    @JvmStatic external fun ocrRead(handle: Long, pixels: IntArray, width: Int, height: Int, onFound: OcrFound?): Array<Any>

    /** The lines in that area of the picture, read from it alone, as [ocrRead]'s, drawn [scale] times as big at [dx], [dy] */
    @JvmStatic external fun ocrReadArea(handle: Long, pixels: IntArray, width: Int, height: Int, left: Int, top: Int, right: Int, bottom: Int, scale: Float, dx: Float, dy: Float): Array<Any>

    /**
     * What's written by hand ([points]: each stroke's x, y, x, y… one after another, [counts] the
     * points of each, in a box [width] × [height]) read by the recognizer as a picture of one
     * character: its likeliest characters, one a line
     */
    @JvmStatic external fun ocrReadCharacter(handle: Long, points: FloatArray, counts: IntArray, width: Float, height: Float): String

    /** The parts the sessions share (dictionaries, history, comments…) over the app's [files] folder, [app] answering what they ask of the app ([RustCore]); once */
    @JvmStatic external fun init(app: Bridge, files: String)

    /** Imports the Yomitan dictionary in file [zip], [progress] told "progress" `[text, done, total]`; the dictionary as JSON. Blocks. */
    @JvmStatic external fun dictionaryImport(zip: String, progress: Bridge?): String

    /** Dictionary [id] replaced by its update in [zip], as [dictionaryImport] */
    @JvmStatic external fun dictionaryReplace(id: Long, zip: String, progress: Bridge?): String

    /** Does [kind] to the dictionaries (list, switches, order, delete, details, profiles: dictionaries.rs's run); its answer or null */
    @JvmStatic external fun dictionaryRun(kind: String, args: String): String?

    /** Writes ("export") a collection to [stream] ("write"), or reads one ("import") from it ("read" n), [stream] told "progress"; how many, or `{added, skipped}`. Blocks. */
    @JvmStatic external fun dictionaryCollection(kind: String, stream: BytesBridge): String

    /** Does [kind] to the lookup history or the comments on words (stores.rs's run); its answer or null */
    @JvmStatic external fun storeRun(kind: String, args: String): String?

    /** Fields filled for a test word ([io.github.kvth.hiroi.anki.FieldPreview]), with the profile's [settings] and [anki] stores, [templates] answering "templates"; JSON. Blocks. */
    @JvmStatic external fun fieldPreview(args: String, settings: Bridge, anki: Bridge, templates: Bridge): String

    /** Does [kind] with the screen's boxes and views ([RustScreen]: read, boxes, scan, compare, order, words, edit…); its JSON */
    @JvmStatic external fun screenRun(kind: String, args: String): String

    /** What [kind] makes of [pixels] (textColors: JSON; inpaint: the pixels, an IntArray) */
    @JvmStatic external fun screenPixels(kind: String, args: String, pixels: IntArray, width: Int, height: Int): Any

    /** A saved screen's file written with [image] ("write"), or its entries read ("entries"); JSON */
    @JvmStatic external fun savedScreen(kind: String, args: String, image: ByteArray?): String

    /** Whether the file [stream] reads ("read" n) is a saved screen */
    @JvmStatic external fun savedScreenIn(stream: BytesBridge): Boolean

    /** Does [kind] with profile [profile]'s words from Anki ([io.github.kvth.hiroi.marks.KnownWords]: syncInfo, inAnki, find, copy, remove); its JSON or null */
    @JvmStatic external fun marksRun(kind: String, profile: Int, marks: Bridge, anki: Bridge, args: String): String?

    /** Asks profile [profile]'s Anki ([kotlin]: "anki.<method>", "fieldScript") what [kind] needs (sync, checkRules, testNotes); its JSON. Blocks. */
    @JvmStatic external fun marksAsk(kind: String, profile: Int, marks: Bridge, anki: Bridge, kotlin: Bridge, args: String): String

    /** The kanji page's HTML or scripts ([kind]: pages, commonWords, update, radicalNames), coloured by profile [profile]'s deck; JSON */
    @JvmStatic external fun kanjiPage(kind: String, profile: Int, marks: Bridge, anki: Bridge, kanji: Bridge, args: String): String

    /** What [kind] works out for translating (pairs, lfm2Steps, lfm2, lfm2Clean, direction); its JSON */
    @JvmStatic external fun translationRun(kind: String, args: String): String

    /** What [kind] asks over the network (translate, translateAll, deeplUsage, firefoxModels); its JSON. Blocks. */
    @JvmStatic external fun translationAsk(kind: String, args: String): String

    /** What the app's pages ask of the core besides lookups ([RustSetup]'s [kind]: markers, catalog, search, changelog…); its JSON */
    @JvmStatic external fun setupRun(kind: String, args: String): String

    /** What [kind] asks of Anki or the network ([kotlin]: "anki.<method>", "progress"): duplicates, stylesApply, updateCheck, examplesBuild; its JSON. Blocks. */
    @JvmStatic external fun setupAsk(kind: String, args: String, kotlin: Bridge): String

    /** A lookup session ([DictionaryLookup]'s): its handle */
    @JvmStatic external fun sessionOpen(host: Bridge, settings: Bridge, anki: Bridge, audio: Bridge, marks: Bridge, profile: Int, colors: String, briefs: Boolean): Long

    /** Starts a lookup, a parse or words with a kanji ([kind]), [callback] told what comes of it on the main thread */
    @JvmStatic external fun sessionAsk(session: Long, kind: String, args: String, callback: Bridge)

    /** Does [kind] at once (show, handle, back, scope…); its answer or null */
    @JvmStatic external fun sessionRun(session: Long, kind: String, args: String): String?

    /** Tells [listener] of tiles tapped, tabs or card buttons ([kind]); null to stop */
    @JvmStatic external fun sessionListen(session: Long, kind: String, listener: Bridge?)

    @JvmStatic external fun sessionClose(session: Long)

    /** On the main thread, what the Rust sent there as [id]: [run] false if the window is gone (for some, closing) */
    @JvmStatic external fun runMain(id: Long, run: Boolean)

    /** What the card's dialog [id] asks while it's open ([kind]: translate [arg], decks, notes); [callback] told "done" `{value}` or `{error}` on the main thread */
    @JvmStatic external fun editingAsk(id: Long, kind: String, arg: String, callback: Bridge)

    /** The user's answer to what waited as [id] (a choice's index, a text, a card dialog's JSON); null if cancelled */
    @JvmStatic external fun answer(id: Long, value: String?)
}
