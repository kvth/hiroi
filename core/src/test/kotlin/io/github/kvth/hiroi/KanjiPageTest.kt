package io.github.kvth.hiroi

import io.github.kvth.hiroi.japanese.KanjiLevels
import io.github.kvth.hiroi.japanese.Radicals
import io.github.kvth.hiroi.marks.DeckKanji
import io.github.kvth.hiroi.marks.RuleNote
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class KanjiPageTest {
    private val page = KanjiPage(ResultsHtml.Colors("#000000", "#666666", "#0055AA", "#FFFFFF"))
    private val words = mapOf("日本" to listOf(RuleNote("mature", 1)), "一日" to listOf(RuleNote("new", 2)))
    private val deck = DeckKanji(words, words, listOf("mature", "new"))
    private val rules = KanjiPage.Rules(mapOf("mature" to "Mature", "new" to "New"), mapOf("mature" to 0xFF28C85A.toInt(), "new" to 0xFF408CFF.toInt()), 40)
    private val sections = listOf(KanjiLevels.Section("N5", listOf("日", "一", "人")))

    @Test
    fun aGridOfKanjiColouredByYourWords() {
        val html = page.grid(sections, deck, rules, list = false)
        // 日: two words, the best mature; 人: none
        assertTrue(html, "<button class=\"k\" data-k=\"日\" style=\"background: #28C85A66\">日<small>2</small></button>" in html)
        assertTrue(html, "<button class=\"k\" data-k=\"人\">人</button>" in html)
        // How many are yours, by rule, and what share of the section's kanji
        assertTrue(html, "<div class=\"summary\">2 in your deck <span class=\"share\">(67%)</span>: " +
            "<span class=\"rule\"><span class=\"dot\" style=\"color: #28C85A\">●</span> 1 Mature <span class=\"share\">(33%)</span></span> " +
            "<span class=\"rule\"><span class=\"dot\" style=\"color: #408CFF\">●</span> 1 New <span class=\"share\">(33%)</span></span></div>" in html)
        // Some of many is never 0%, nor all but one 100%
        val many = KanjiLevels.Section("N1", listOf("日") + (1..999).map { "x$it" })
        val few = page.grid(listOf(many), deck, rules, list = false)
        assertTrue(few, "1 in your deck <span class=\"share\">(&lt;1%)</span>:" in few)
        assertTrue(html, "<a href=\"#s0\">N5</a>" in html)
    }

    @Test
    fun aListWithYourWordsThenCommonOnes() {
        val html = page.grid(sections, deck, rules, list = true)
        assertTrue(html, "<span class=\"word\" data-word=\"日本\" style=\"border-bottom-color: #28C85A\">日本</span>" in html)
        assertTrue(html, "<span class=\"common\" data-common=\"日\"></span>" in html)
        // How many of yours, a tap showing them all; ⋯ for a row without any
        assertTrue(html, "<button class=\"total\" aria-expanded=\"false\">2</button>" in html)
        assertTrue(html, "<button class=\"total none\" aria-expanded=\"false\">⋯</button>" in html)
        // Common words, but yours
        val script = page.commonWords("日", listOf("日本" to "にほん", "毎日" to "まいにち"), deck)
        assertTrue(script, "毎日" in script && "data-word=\\\"日本\\\"" !in script)
    }

    @Test
    fun radicalsByStrokesAndWhatTheyFind() {
        val html = page.radicals(Radicals.all, mapOf("口" to listOf("box")))
        assertTrue(html, "<span class=\"strokes\">3</span>" in html)
        assertTrue(html, "data-r=\"口\" title=\"mouth, くち, くちへん, box\"" in html)
        val search = Radicals.search(setOf("口", "木"))
        val script = page.update(setOf("口", "木"), search.possible, null, search.kanji, deck, rules)
        assertTrue(script, "data-k=\\\"杏\\\"" in script && "kanji\");" in script)
        assertFalse(script, "Choose radicals" in script)
    }
}
