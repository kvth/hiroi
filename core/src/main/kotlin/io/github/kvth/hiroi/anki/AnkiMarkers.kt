package io.github.kvth.hiroi.anki

import io.github.kvth.hiroi.dictionary.DictionaryInfo

/** The markers card formats' fields can use: Yomitan's templates', the dictionaries' and Hiroi's own */
object AnkiMarkers {
    /**
     * Inline templates ({{#*inline "name"}}) defined in [templates]: each is a marker, as in
     * Yomitan. Some are only helpers of other templates, but can still be used.
     */
    fun inlineMarkers(templates: String): List<String> =
        Regex("\\{\\{~?#\\*inline\\s+\"([^\"]+)\"").findAll(templates).map { it.groupValues[1] }.distinct().toList()

    /** Yomitan's per-dictionary markers (anki-template-util.js, getDynamicFieldMarkers). */
    fun dynamicMarkers(dictionaries: List<DictionaryInfo>): List<String> = dictionaries.flatMap { info ->
        listOfNotNull(
            "single-glossary-${kebabCase(info.title)}".takeIf { info.terms > 0 },
            "single-frequency-number-${kebabCase(info.title)}".takeIf { info.frequencies > 0 },
        )
    }

    /** {sentence-translation}: Hiroi's own marker (Yomitan has none for it), the sentence translated. */
    const val SENTENCE_TRANSLATION = "{sentence-translation}"

    /** The markers made of the card's sentence, empty on a card without one */
    val SENTENCE_MARKERS = setOf(
        "sentence", "sentence-furigana", "sentence-furigana-plain", "sentence-translation",
        "cloze-prefix", "cloze-body", "cloze-body-kana", "cloze-suffix",
    )

    /** {screenshot-region}: the screenshot cut to the box tapped or the region dragged out; {screenshot} is the whole screen */
    const val SCREENSHOT_REGION = "{screenshot-region}"

    /** {screenshot-picture}: the picture the text is on (the manga page, a panel), cut out of the screenshot */
    const val SCREENSHOT_PICTURE = "{screenshot-picture}"

    /**
     * Hiroi's own markers, besides Yomitan's ([hiroiMarkers] fills them): the sentence translated;
     * each kanji of the word with its meanings, with its readings, with its parts, and with all
     * of these as the results show them (every kanji dictionary's, and the kanji built with it),
     * and drawn: its strokes in order, and its tree of parts; the
     * inflections with what each means; the conjugation table of a verb or adjective; the text the word was looked up in (the box, boxes joined,
     * all of them, or what was searched), and that text before and after the word; the rank from
     * the frequency dictionary results are sorted by; the screenshot of just the box or region,
     * and of just the picture the text is on, and where the box or region is in each of the two; where a video was; a link to the section of
     * the page the word is in, and to where the link it's in goes, each also as just the address; when the card was made; the
     * version of Hiroi that made it; the comment on the word; the hint written for the card; a link that opens the word in Hiroi; the
     * meanings in short, a line for each language, as HTML and as text; and example sentences ([EXAMPLE_MARKERS]).
     */
    val HIROI_MARKERS by lazy {
        listOf(
            "sentence-translation", "kanji-meanings", "kanji-readings", "kanji-parts", "kanji-glossary", "kanji-strokes", "kanji-tree", "conjugation-description", "conjugations", "text-block",
            "text-block-prefix", "text-block-suffix", "frequency-sort-rank", "screenshot-region", "screenshot-picture", "screenshot-box", "screenshot-picture-box", "playback-time",
            "section-url", "section-url-plain", "link-url", "link-url-plain", "local-time", "hiroi-version", "comment", "hint", "word-link",
            "glossary-summary", "glossary-summary-plain",
        ) + EXAMPLE_MARKERS + EXAMPLE_LIST_MARKERS
    }

    /**
     * Several examples in one field, each in a box with its picture, sentence, furigana, audio,
     * translation and source: Tatoeba's, Immersion Kit's, and each source's in their order
     * ({example-sentences}), as many of each as the settings say.
     */
    val EXAMPLE_LIST_MARKERS = listOf("${ExampleSentences.TATOEBA}-sentences", "${ExampleSentences.IMMERSION_KIT}-sentences", "example-sentences")

    /**
     * An example sentence with the word, its furigana, translation, audio, image (Immersion Kit's
     * screenshot) and where it's from: Tatoeba's ({tatoeba-sentence}…), Immersion Kit's
     * ({immersion-kit-sentence}…), and the first the sources have ({example-sentence}…).
     */
    val EXAMPLE_MARKERS: List<String> by lazy {
        val parts = listOf("", "-furigana", "-translation", "-audio", "-image", "-source")
        listOf(ExampleSentences.TATOEBA, ExampleSentences.IMMERSION_KIT, "example").flatMap { source ->
            parts.filterNot { source == ExampleSentences.TATOEBA && it == "-image" }.map { "$source-sentence$it" }
        }
    }

    /** An example sentence marker's source ("tatoeba", "immersion-kit" or "example") and part ("sentence", "audio"…); null for others */
    fun exampleMarker(marker: String): Pair<String, String>? {
        if (marker !in EXAMPLE_MARKERS) return null
        val (source, part) = marker.split("-sentence", limit = 2)
        return source to (part.removePrefix("-").ifEmpty { "sentence" })
    }

    /** Markers [format]'s fields use that neither [templates] nor the dictionaries define: they'd come out as {name-render-error}. */
    fun unknownMarkers(format: CardFormat, templates: String, dictionaries: List<DictionaryInfo>): List<String> {
        val known = inlineMarkers(templates).toSet() + dynamicMarkers(dictionaries) + HIROI_MARKERS + MarkedGlossary.MARKERS
        return format.fields.values.flatMap { MARKER.findAll(it).map { m -> m.groupValues[1] } }.filter { it !in known }.distinct()
    }

    /** Yomitan's marker pattern (anki-util.js): {name} with letters, digits, - and _. */
    val MARKER = Regex("\\{([\\p{L}\\p{N}_-]+)\\}")

    fun kebabCase(name: String): String = name
        .replace(Regex("[\\s_　]"), "-")
        .replace(Regex("[^\\p{L}\\p{N}-]"), "")
        .replace(Regex("--+"), "-")
        .trim('-')
        .lowercase()
}
