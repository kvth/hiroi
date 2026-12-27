package io.github.kvth.hiroi

// What the Rust core's lookup session (session.rs) names to the app: its texts, by name, which the
// app has in the user's language, its card buttons' kinds and the results' colour of a word in Anki.

/** The texts a lookup session shows, by name, which the app has in the user's language (LookupText.resource) */
enum class LookupText {
    SEARCH_PREPARING_SUFFIX,
    /** The Japanese word Latin letters spell (an argument) */
    SECTION_JAPANESE,
    SECTION_MEANING,
    /** What was meant, perhaps (an argument) */
    SECTION_DID_YOU_MEAN,
    /** The text the words start with (an argument) */
    SECTION_COMPLETIONS,
    /** The text typed, which is a word too, and the words it starts (an argument) */
    SECTION_TYPED_AND_COMPLETIONS,
    NO_MATCH,
    SEARCH_MEANING_UNAVAILABLE,
    NO_DICTIONARIES,
    NO_ENABLED_DICTIONARIES,
    NOT_JAPANESE,
    /** Why (an argument) */
    LOOKUP_FAILED,
    AUDIO_NO_TTS,
    /** A source that has no recording (an argument) */
    AUDIO_MENU_NONE,
    /** The word (an argument) */
    AUDIO_MENU_TITLE,
    ANKI_IN_DECK,
    /** Why (an argument) */
    ANKI_UNREACHABLE,
    ANKI_DUPLICATE,
    ANKI_OVERWRITE,
    ANKI_ADD_AGAIN,
    /** How many notes (an argument) */
    ANKI_OPEN_NOTES,
    ANKI_CONTEXT_ONE,
    /** How many contexts (an argument) */
    ANKI_CONTEXTS,
    /** The contexts, a line each (an argument) */
    ANKI_CONTEXTS_DETAILS,
    ANKI_NO_CONTEXT,
    /** The word's other forms in Anki (an argument) */
    ANKI_OTHER_FORMS,
    ANKI_OPEN,
    ANKI_OVERWRITING,
    ANKI_REPLACE,
    ANKI_REPLACING,
    ANKI_REPLACED,
    ANKI_ADDING,
    /** The templates that failed (an argument) */
    ANKI_TEMPLATE_ERRORS,
    /** Why (an argument) */
    DEDUP_UPDATE_FAILED_TOAST,
    /** The note type (an argument) */
    DEDUP_UPDATED_TOAST,
    DEDUP_CHANGED_TOAST,
    ANKI_OVERWRITTEN,
    ANKI_ADDED,
    ANKI_ADD,
    /** Why (an argument) */
    ANKI_ADD_FAILED,
    /** The word, and how adding its card went (arguments) */
    ANKI_CARD_OF,
    /** The word (an argument) */
    COMMENT_TITLE,
    COMMENT_HINT,
}

/** A card button that's its icon, ＋ and Anki's card */
const val CARD_ADD = "add"

/** A card button that says what it does (adding, added) */
const val CARD_TEXT = "text"

/** The colour of Open in Anki's icon, a word already in Anki: green, apart from ＋'s accent (the results, the word in short) */
const val IN_ANKI_COLOR = "#2E9D4F"

/** The colour of the ⚠ on a 🔊 that's text-to-speech for want of a recording (the results' is in results_html.rs) */
const val WARNING_COLOR = "#E09B00"
