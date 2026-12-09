package io.github.kvth.hiroi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AddressBarTest {
    @Test
    fun putsBackTheSchemeBrowsersLeaveOut() {
        assertEquals("https://kvth.github.io/mokuro-reader/#/reader/x", AddressBar.url("kvth.github.io/mokuro-reader/#/reader/x"))
        assertEquals("https://example.com", AddressBar.url(" example.com "))
        assertEquals("https://localhost:5173/?page=3", AddressBar.url("localhost:5173/?page=3"))
        assertEquals("https://192.168.0.20:8080/a", AddressBar.url("192.168.0.20:8080/a"))
        assertEquals("https://ja.wikipedia.org/wiki/日本語", AddressBar.url("ja.wikipedia.org/wiki/日本語"))
    }

    @Test
    fun keepsAddressesThatHaveTheirScheme() {
        assertEquals("http://example.com/a", AddressBar.url("http://example.com/a"))
        assertEquals("https://example.com/a", AddressBar.url("https://example.com/a"))
        assertEquals("file:///sdcard/a.html", AddressBar.url("file:///sdcard/a.html"))
    }

    @Test
    fun takesWhatTheBarLeavesOutFromThePagesOwnAddresses() {
        // Chrome shows www.aozora.gr.jp as aozora.gr.jp; the page's links and images say which it is
        val page = listOf("https://www.aozora.gr.jp/gaiji/1-87/1-87-40.png", "https://www.aozora.gr.jp/index.html", "https://example.com/aozora.gr.jp")
        assertEquals("https://www.aozora.gr.jp/cards/000148/files/789_14547.html", AddressBar.url("aozora.gr.jp/cards/000148/files/789_14547.html", page))
        // A host as shown that the page has addresses on is that one, even if it has www. ones too
        assertEquals("https://example.com/a", AddressBar.url("example.com/a", listOf("https://www.example.com/", "https://example.com/b")))
        // A page that isn't https: its own addresses are http
        assertEquals("http://www.abehiroshi.la.coocan.jp/", AddressBar.url("abehiroshi.la.coocan.jp/", listOf("http://www.abehiroshi.la.coocan.jp/top.htm")))
        assertEquals("https://example.com:8080/a", AddressBar.url("example.com:8080/a", listOf("https://EXAMPLE.com/")))
        // Without any, as shown, with https
        assertEquals("https://aozora.gr.jp/x", AddressBar.url("aozora.gr.jp/x", listOf("https://cdn.example.com/a.png")))
        // A bar that says it all says it
        assertEquals("http://aozora.gr.jp/x", AddressBar.url("http://aozora.gr.jp/x", page))
        assertNull(AddressBar.url("Search or type web address", page))
    }

    @Test
    fun isNullForWhatIsNoWebPage() {
        assertNull(AddressBar.url(""))
        assertNull(AddressBar.url("Search or type web address"))
        assertNull(AddressBar.url("日本語"))
        assertNull(AddressBar.url("about:blank"))
        assertNull(AddressBar.url("chrome://settings"))
        assertNull(AddressBar.url("view-source:example.com"))
        assertNull(AddressBar.url("word"))
    }
}
