package io.github.kvth.hiroi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PageMarkupTest {
    @Test
    fun aSectionsAddressIsThePagesWithItsHeadingsId() {
        assertEquals("https://ja.wikipedia.org/wiki/江戸時代#%E6%B2%BF%E9%9D%A9", PageAddress.section("https://ja.wikipedia.org/wiki/江戸時代", "沿革"))
        // In place of the fragment the page had
        assertEquals(
            "https://ja.wikipedia.org/wiki/%E6%B1%9F%E6%88%B8#%E7%A4%BE%E4%BC%9A",
            PageAddress.section("https://ja.wikipedia.org/wiki/%E6%B1%9F%E6%88%B8#%E6%B2%BF%E9%9D%A9", "社会"),
        )
        assertEquals("https://www.aozora.gr.jp/x.html#midashi10", PageAddress.section("https://www.aozora.gr.jp/x.html", "midashi10"))
        // What a fragment can't have is encoded, what it can stays
        assertEquals("a%20b%23c%25d-_.~:/?@", PageAddress.fragment("a b#c%d-_.~:/?@"))
        // Without a heading, the page; without a page, nothing
        assertEquals("https://example.com/a#b", PageAddress.section("https://example.com/a#b", null))
        assertEquals("", PageAddress.section("", "沿革"))
    }

    @Test
    fun theLinkAWordIsIn() {
        val markup = PageMarkup(links = listOf(PageLink(5, 9, "https://a"), PageLink(10, 12, "https://b")))
        assertEquals("https://a", markup.linkAt(5, 9))
        // Partly in it, or a word without a length
        assertEquals("https://a", markup.linkAt(8, 10))
        assertEquals("https://b", markup.linkAt(10, 10))
        assertNull(markup.linkAt(0, 5))
        assertNull(markup.linkAt(9, 10))
    }
}
