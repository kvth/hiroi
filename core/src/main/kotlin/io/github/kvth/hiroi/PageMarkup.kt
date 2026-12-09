package io.github.kvth.hiroi

/** Characters [start] to [end] (exclusive) of a text that a web page made a link to [url] */
data class PageLink(val start: Int, val end: Int, val url: String)

/**
 * What a web page said about a text, besides the text: the furigana it wrote over it ([rubies])
 * and its links ([links]), both over the text as looked up, and the HTML id of the heading the
 * text is under ([anchor]), for a link to its section.
 */
data class PageMarkup(val rubies: List<Ruby> = emptyList(), val links: List<PageLink> = emptyList(), val anchor: String? = null) {
    /** The address of the link the characters [start] to [end] are in (the first, if they're in several); null if they're in none */
    fun linkAt(start: Int, end: Int): String? = links.firstOrNull { it.start < maxOf(end, start + 1) && it.end > start }?.url
}

object PageAddress {
    /**
     * [pageUrl] pointing at the element whose HTML id is [anchor] (a section's heading), in place of
     * the fragment it had: https://ja.wikipedia.org/wiki/江戸時代#沿革. [pageUrl] as it is without
     * an anchor; empty without a page.
     */
    fun section(pageUrl: String, anchor: String?): String {
        if (pageUrl.isEmpty() || anchor.isNullOrEmpty()) return pageUrl
        return pageUrl.substringBefore('#') + "#" + fragment(anchor)
    }

    /**
     * [id] as a URL's fragment: what a fragment can't have percent-encoded, as UTF-8 (沿革 as
     * %E6%B2%BF%E9%9D%A9, a space as %20), as browsers do in the address they share.
     */
    internal fun fragment(id: String): String = buildString {
        for (byte in id.toByteArray(Charsets.UTF_8)) {
            val c = (byte.toInt() and 0xFF).toChar()
            if (c in 'A'..'Z' || c in 'a'..'z' || c in '0'..'9' || c in FRAGMENT_PUNCTUATION) append(c)
            else append('%').append("%02X".format(byte.toInt() and 0xFF))
        }
    }

    /** What a fragment may have besides letters and digits (RFC 3986's unreserved, sub-delims, ":", "@", "/" and "?") */
    private const val FRAGMENT_PUNCTUATION = "-._~!$&'()*+,;=:@/?"
}
