package io.github.kvth.hiroi.anki

/** Markers the app looks for in card formats' fields (the Rust core lists and fills them all) */
object AnkiMarkers {
    /** {sentence-translation}: Hiroi's own marker (Yomitan has none for it), the sentence translated. */
    const val SENTENCE_TRANSLATION = "{sentence-translation}"

    /** {screenshot-region}: the screenshot cut to the box tapped or the region dragged out; {screenshot} is the whole screen */
    const val SCREENSHOT_REGION = "{screenshot-region}"

    /** {screenshot-picture}: the picture the text is on (the manga page, a panel), cut out of the screenshot */
    const val SCREENSHOT_PICTURE = "{screenshot-picture}"
}
