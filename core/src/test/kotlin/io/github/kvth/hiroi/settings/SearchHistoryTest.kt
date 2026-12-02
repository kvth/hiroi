package io.github.kvth.hiroi.settings

import io.github.kvth.hiroi.settings.SearchHistory.Entry
import org.junit.Assert.assertEquals
import org.junit.Test

class SearchHistoryTest {
    private val history = SearchHistory(MemoryStore())

    @Test
    fun theLatestComesFirstOnceWithItsLatestWord() {
        assertEquals(emptyList<Entry>(), history.list())
        history.add(Entry("たべさせられた", "食べる", "たべる"))
        history.add(Entry("eat", "食べる", "たべる"))
        history.add(Entry("たべさせられた", "食べさせる", "たべさせる"))
        assertEquals(listOf(Entry("たべさせられた", "食べさせる", "たべさせる"), Entry("eat", "食べる", "たべる")), history.list())
    }

    @Test
    fun replacesTheQueryItWasTypedOnFrom() {
        history.add(Entry("猫"))
        history.add(Entry("たべ"))
        history.add(Entry("たべさせ"), replacing = "たべ")
        assertEquals(listOf("たべさせ", "猫"), history.list().map { it.query })
    }

    @Test
    fun forgetsOneOrAll() {
        history.add(Entry("猫", "猫", "ねこ"))
        history.add(Entry("犬", "犬", "いぬ"))
        history.add(Entry("鳥", "鳥", "とり"))
        history.remove("犬")
        assertEquals(listOf("鳥", "猫"), history.list().map { it.query })
        history.clear()
        assertEquals(emptyList<Entry>(), history.list())
    }

    @Test
    fun keepsTheLatestOnesOnALineEach() {
        history.add(Entry("一\n二\t三", "一", ""))
        assertEquals(Entry("一 二 三", "一", ""), history.list().single())
        history.add(Entry("  "))
        for (i in 1..SearchHistory.MAX + 5) history.add(Entry("word$i"))
        assertEquals(SearchHistory.MAX, history.list().size)
        assertEquals("word${SearchHistory.MAX + 5}", history.list().first().query)
        assertEquals("word6", history.list().last().query)
    }
}
