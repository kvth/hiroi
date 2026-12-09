package io.github.kvth.hiroi

/**
 * A browser's address bar, read off the screen for a card's {url} when the browser didn't tell
 * the assistant its page's address itself.
 */
object AddressBar {
    /**
     * The address bar's view ID in the browsers' layouts, without the package (forks keep their
     * browser's): Chrome and Chromium browsers (Brave, Edge, Kiwi, Vivaldi, …), Firefox and its
     * forks, Samsung Internet, Opera, DuckDuckGo.
     */
    val VIEW_IDS = listOf("url_bar", "mozac_browser_toolbar_url_view", "location_bar_edit_text", "url_field", "omnibarTextInput")

    private val WEB = Regex("^(https?|file)://", RegexOption.IGNORE_CASE)
    private val HOST = Regex("^(localhost|[\\p{L}\\p{N}-]+(\\.[\\p{L}\\p{N}-]+)+)(:\\d+)?([/?#].*)?$")

    /**
     * The address in an address bar's [text], with the https:// that browsers leave out put back;
     * null for anything else there (search words, "Search or type web address").
     */
    fun url(text: String): String? {
        val t = text.trim()
        if (t.isEmpty() || t.any(Char::isWhitespace)) return null
        if (WEB.containsMatchIn(t)) return t
        // Not a page from the web (about:blank, chrome://…, view-source:…) or not an address at all
        return if (HOST.matches(t)) "https://$t" else null
    }

    /**
     * The address in an address bar's [text], with what browsers leave out put back as the
     * addresses on the page itself ([links]: its links', its images') say: Chrome shows neither
     * the scheme nor a host's www. (aozora.gr.jp for www.aozora.gr.jp), so where the bar doesn't
     * say, addresses on the host as shown, or on it with www. in front, tell which it is and
     * whether it's http or https (that of most of them; https if as many have each). Without
     * any, https and the host as shown ([url]).
     */
    fun url(text: String, links: List<String>): String? {
        val shown = url(text) ?: return null
        val t = text.trim()
        if (WEB.containsMatchIn(t)) return shown
        val hostEnd = t.indexOfAny(charArrayOf('/', '?', '#')).let { if (it < 0) t.length else it }
        val hostAndPort = t.substring(0, hostEnd)
        val host = hostAndPort.substringBefore(':').lowercase()
        val sites = links.mapNotNull { link -> SITE.find(link)?.let { it.groupValues[1].lowercase() to it.groupValues[2].lowercase() } }
        val same = sites.filter { it.second == host }
        val www = sites.filter { it.second == "www.$host" }
        val (found, realHost) = when {
            same.isNotEmpty() -> same to hostAndPort
            www.isNotEmpty() -> www to "www.$hostAndPort"
            else -> return shown
        }
        val scheme = if (found.count { it.first == "http" } * 2 > found.size) "http" else "https"
        return "$scheme://$realHost${t.substring(hostEnd)}"
    }

    /** A web address's scheme and host */
    private val SITE = Regex("^(https?)://([^/?#:@]+)", RegexOption.IGNORE_CASE)
}
