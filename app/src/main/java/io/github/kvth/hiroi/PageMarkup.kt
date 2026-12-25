package io.github.kvth.hiroi

/** Characters [start] to [end] (exclusive) of a text that a web page made a link to [url] */
data class PageLink(val start: Int, val end: Int, val url: String)

/**
 * What a web page said about a text, besides the text: the furigana it wrote over it ([rubies])
 * and its links ([links]), both over the text as looked up, and the HTML id of the heading the
 * text is under ([anchor]), for a link to its section.
 */
data class PageMarkup(val rubies: List<Ruby> = emptyList(), val links: List<PageLink> = emptyList(), val anchor: String? = null)
