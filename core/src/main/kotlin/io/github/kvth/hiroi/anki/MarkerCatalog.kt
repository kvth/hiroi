package io.github.kvth.hiroi.anki

/**
 * What the markers are, for picking one for a field: the group each is in, a line saying what it
 * fills in, and the ones a field's name suggests.
 */
object MarkerCatalog {

    /** The groups the marker menu lists markers in, in its order */
    enum class Group { WORD, MEANING, KANJI, PRONUNCIATION, FREQUENCY, SENTENCE, PICTURES, EXAMPLES, OTHER, OWN }

    /** The group of [marker]; markers it doesn't know are the user's own */
    fun group(marker: String): Group = when {
        marker.startsWith("single-glossary-") -> Group.MEANING
        marker.startsWith("single-frequency-number-") -> Group.FREQUENCY
        AnkiMarkers.exampleMarker(marker) != null || marker in AnkiMarkers.EXAMPLE_LIST_MARKERS -> Group.EXAMPLES
        else -> KNOWN[marker]?.first ?: Group.OWN
    }

    /** What [marker] fills in, in a line; null for the user's own */
    fun description(marker: String): String? = when {
        marker.startsWith("single-glossary-") -> "The meanings from this dictionary only"
        marker.startsWith("single-frequency-number-") -> "The word's rank in this frequency dictionary"
        else -> AnkiMarkers.exampleMarker(marker)?.let { (source, part) -> exampleDescription(source, part) } ?: KNOWN[marker]?.second
    }

    /**
     * The markers a field named [fieldName] is likely for, the likeliest first, as
     * [CardFormat.guessTemplates] guesses one; [available] are those that can be used (the ones
     * of each dictionary among them).
     */
    fun suggestions(fieldName: String, available: List<String>): List<String> {
        val n = fieldName.lowercase().replace(Regex("[^a-z]"), "")
        fun has(vararg words: String) = words.any { it in n }
        val dictionaryGlossaries = available.filter { it.startsWith("single-glossary-") }
        val dictionaryFrequencies = available.filter { it.startsWith("single-frequency-number-") }
        val guessed = CardFormat.guessTemplates(listOf(fieldName)).values.first().removeSurrounding("{", "}").takeIf { it.isNotEmpty() }
        val more = when {
            has("example") && has("sentences") -> listOf("example-sentences", "tatoeba-sentences", "immersion-kit-sentences")
            has("sentence") && has("audio") -> listOf("example-sentence-audio")
            has("sentence") && has("furigana") -> listOf("sentence-furigana", "sentence-furigana-plain")
            has("sentence") && has("translation", "english", "meaning") -> listOf("sentence-translation", "example-sentence-translation")
            has("sentence") -> listOf("sentence", "sentence-furigana", "cloze-body", "text-block", "sentence-translation")
            has("audio") -> listOf("audio")
            has("furigana") -> listOf("furigana-plain", "furigana")
            has("reading", "kana") -> listOf("reading", "furigana-plain")
            has("pitch") -> listOf("pitch-accent-positions", "pitch-accent-graphs", "pitch-accent-categories", "pitch-accent-graphs-jj")
            has("freq") -> listOf("frequency-harmonic-rank", "frequency-sort-rank", "frequencies", "frequency-average-rank") + dictionaryFrequencies
            has("box", "coord") -> listOf("screenshot-box", "screenshot-picture-box")
            has("picture", "image", "screenshot", "photo") -> listOf("screenshot", "screenshot-region", "screenshot-picture", "screenshot-box", "screenshot-picture-box")
            has("stroke") -> listOf("kanji-strokes")
            has("decompos", "tree", "component") -> listOf("kanji-tree", "kanji-parts")
            has("kanji") -> listOf("kanji-glossary", "kanji-meanings", "kanji-readings", "kanji-parts", "kanji-strokes", "kanji-tree")
            has("marked", "selection", "selected", "chosen", "picked") -> listOf("marked-glossary", "marked-glossary-brief", "marked-glossary-no-dictionary", "popup-selection-text")
            has("summary", "short") -> listOf("glossary-summary", "glossary-summary-plain")
            has("glossary", "meaning", "definition") || n == "back" ->
                listOf("glossary", "glossary-brief", "glossary-first", "glossary-no-dictionary", "glossary-summary") + dictionaryGlossaries
            has("hint") -> listOf("hint", "comment")
            has("comment", "note", "memo", "personal", "mnemonic") -> listOf("comment", "hint")
            has("section") -> listOf("section-url", "section-url-plain")
            has("link", "hiroi") -> listOf("word-link", "link-url", "section-url")
            has("misc", "info", "source", "document", "title") -> listOf("document-title", "url", "section-url", "playback-time")
            has("tag") -> listOf("tags", "part-of-speech")
            has("conjugat", "inflect", "grammar") -> listOf("conjugation", "conjugations", "conjugation-description", "part-of-speech")
            has("pos", "partofspeech", "wordtype") -> listOf("part-of-speech")
            has("expression", "word", "vocab", "term", "front", "key") -> listOf("expression", "furigana-plain")
            else -> emptyList()
        }
        return (listOfNotNull(guessed) + more).distinct().filter { it in available }
    }

    private fun exampleDescription(source: String, part: String): String {
        val from = when (source) {
            ExampleSentences.TATOEBA -> "from Tatoeba"
            ExampleSentences.IMMERSION_KIT -> "from Immersion Kit"
            else -> "from the first example source that has one"
        }
        return when (part) {
            "sentence" -> "An example sentence with the word, $from"
            "furigana" -> "The example sentence with furigana, $from"
            "translation" -> "The example sentence's translation, $from"
            "audio" -> "The example sentence's audio, $from"
            "image" -> "The example sentence's screenshot, $from"
            else -> "Where the example sentence is from, $from"
        }
    }

    private val KNOWN: Map<String, Pair<Group, String>> = mapOf(
        "expression" to (Group.WORD to "The word as the dictionary writes it"),
        "reading" to (Group.WORD to "The word's reading in kana"),
        "furigana" to (Group.WORD to "The word with furigana above its kanji (ruby)"),
        "furigana-plain" to (Group.WORD to "The word with its reading in brackets: 日本語[にほんご]"),
        "part-of-speech" to (Group.WORD to "What kind of word it is: noun, ichidan verb…"),
        "conjugation" to (Group.WORD to "How the text was inflected from the word: past, negative…"),
        "conjugation-description" to (Group.WORD to "The inflections, each with what it means"),
        "conjugations" to (Group.WORD to "A verb's or adjective's conjugation table, the form looked up in bold"),
        "tags" to (Group.WORD to "The word's tags from the dictionaries"),
        "cloze-prefix" to (Group.SENTENCE to "The sentence before the word"),
        "cloze-body" to (Group.SENTENCE to "The word as it is in the sentence"),
        "cloze-body-kana" to (Group.SENTENCE to "The word as it is in the sentence, in kana"),
        "cloze-suffix" to (Group.SENTENCE to "The sentence after the word"),
        "dictionary" to (Group.MEANING to "The dictionary the first meanings are from"),
        "dictionary-alias" to (Group.MEANING to "That dictionary's alias"),
        "glossary" to (Group.MEANING to "All the meanings, from every dictionary"),
        "glossary-brief" to (Group.MEANING to "All the meanings, without the tags"),
        "glossary-no-dictionary" to (Group.MEANING to "All the meanings, without the dictionaries' names"),
        "glossary-plain" to (Group.MEANING to "All the meanings, as plain text"),
        "glossary-plain-no-dictionary" to (Group.MEANING to "All the meanings, as plain text without the dictionaries' names"),
        "glossary-summary" to (Group.MEANING to "The first meanings in short, as the word in short has them: a line for each language, the ones other than English labelled (DE); of the meanings you marked, if you did"),
        "glossary-summary-plain" to (Group.MEANING to "The meanings in short, as plain text"),
        "glossary-first" to (Group.MEANING to "The first dictionary's meanings"),
        "glossary-first-brief" to (Group.MEANING to "The first dictionary's meanings, without the tags"),
        "glossary-first-no-dictionary" to (Group.MEANING to "The first dictionary's meanings, without its name"),
        "marked-glossary" to (Group.MEANING to "The meanings you marked in the results (tap beside a definition's number or a sense's ①), else empty"),
        "marked-glossary-brief" to (Group.MEANING to "The meanings you marked, without the tags"),
        "marked-glossary-no-dictionary" to (Group.MEANING to "The meanings you marked, without the dictionaries' names"),
        "marked-glossary-plain" to (Group.MEANING to "The meanings you marked, as plain text"),
        "marked-glossary-plain-no-dictionary" to (Group.MEANING to "The meanings you marked, as plain text without the dictionaries' names"),
        "kanji-meanings" to (Group.KANJI to "Each kanji of the word with its meanings"),
        "kanji-readings" to (Group.KANJI to "Each kanji of the word with its readings"),
        "kanji-parts" to (Group.KANJI to "Each kanji of the word with its parts"),
        "kanji-glossary" to (Group.KANJI to "Each kanji as the results show it: meanings, readings, parts"),
        "tatoeba-sentences" to (Group.EXAMPLES to "Several example sentences from Tatoeba, each with its furigana, audio, translation and source"),
        "immersion-kit-sentences" to (Group.EXAMPLES to "Several example sentences from Immersion Kit, each with its screenshot, furigana, audio, translation and source"),
        "example-sentences" to (Group.EXAMPLES to "Several example sentences from each example source, in their order, each with all it has"),
        "kanji-strokes" to (Group.KANJI to "Each kanji of the word drawn stroke by stroke, numbered"),
        "kanji-tree" to (Group.KANJI to "Each kanji of the word as a tree of its parts"),
        "audio" to (Group.PRONUNCIATION to "The word's audio, from the audio sources"),
        "pitch-accents" to (Group.PRONUNCIATION to "The pitch accents, drawn over the reading"),
        "pitch-accent-graphs" to (Group.PRONUNCIATION to "The pitch accents as graphs"),
        "pitch-accent-graphs-jj" to (Group.PRONUNCIATION to "The pitch accents as graphs, in the style of JJ dictionaries"),
        "pitch-accent-positions" to (Group.PRONUNCIATION to "The pitch accents as numbers: [0], [2]"),
        "pitch-accent-categories" to (Group.PRONUNCIATION to "The pitch accent kinds: heiban, atamadaka…"),
        "phonetic-transcriptions" to (Group.PRONUNCIATION to "The IPA transcriptions"),
        "frequencies" to (Group.FREQUENCY to "Every frequency dictionary's rank for the word"),
        "frequency-harmonic-rank" to (Group.FREQUENCY to "One rank from all the frequency dictionaries (harmonic mean)"),
        "frequency-harmonic-occurrence" to (Group.FREQUENCY to "One count from all the frequency dictionaries (harmonic mean)"),
        "frequency-average-rank" to (Group.FREQUENCY to "The frequency dictionaries' ranks, averaged"),
        "frequency-average-occurrence" to (Group.FREQUENCY to "The frequency dictionaries' counts, averaged"),
        "frequency-sort-rank" to (Group.FREQUENCY to "The rank results are sorted by: the lists' average, or the chosen dictionary's"),
        "sentence" to (Group.SENTENCE to "The sentence the word is in"),
        "sentence-furigana" to (Group.SENTENCE to "The sentence with furigana (ruby)"),
        "sentence-furigana-plain" to (Group.SENTENCE to "The sentence with readings in brackets"),
        "sentence-translation" to (Group.SENTENCE to "The sentence translated"),
        "text-block" to (Group.SENTENCE to "The whole text the word was looked up in: the box (with the boxes joined to it), or all"),
        "text-block-prefix" to (Group.SENTENCE to "That text before the word"),
        "text-block-suffix" to (Group.SENTENCE to "That text after the word"),
        "search-query" to (Group.SENTENCE to "What was looked up"),
        "popup-selection-text" to (Group.SENTENCE to "The text selected in the panel"),
        "clipboard-text" to (Group.SENTENCE to "The text on the clipboard"),
        "screenshot" to (Group.PICTURES to "A screenshot of the whole screen"),
        "screenshot-region" to (Group.PICTURES to "The screenshot of just the box"),
        "screenshot-picture" to (Group.PICTURES to "The picture the text is on (a manga page, a panel)"),
        "screenshot-box" to (Group.PICTURES to "Where the box is in the screenshot, as CSS in percent"),
        "screenshot-picture-box" to (Group.PICTURES to "Where the box is in the picture the text is on, as CSS in percent"),
        "document-title" to (Group.OTHER to "The page's or book's title, else the app's name"),
        "url" to (Group.OTHER to "A link to the page the word was on"),
        "url-plain" to (Group.OTHER to "The address of the page the word was on"),
        "section-url" to (Group.OTHER to "A link to the section of the page the word was in (its heading), else to the page"),
        "section-url-plain" to (Group.OTHER to "The address of that section"),
        "link-url" to (Group.OTHER to "A link to where the page's link the word was in goes"),
        "link-url-plain" to (Group.OTHER to "The address that link goes to"),
        "playback-time" to (Group.OTHER to "Where the video was"),
        "local-time" to (Group.OTHER to "When the card was made"),
        "hiroi-version" to (Group.OTHER to "The version of Hiroi that made the card"),
        "comment" to (Group.OTHER to "Your comment on the word (✎ in the results)"),
        "hint" to (Group.OTHER to "A hint written for this card when adding it (＋ Anki long-pressed, More)"),
        "word-link" to (Group.OTHER to "A link that opens the word in Hiroi's search (hiroi://word…), for a link on the card"),
    )
}
