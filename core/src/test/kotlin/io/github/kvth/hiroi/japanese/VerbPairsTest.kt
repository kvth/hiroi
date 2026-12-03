package io.github.kvth.hiroi.japanese

import org.junit.Assert.assertEquals
import org.junit.Test

class VerbPairsTest {
    private fun partners(written: String, reading: String) = VerbPairs.of(written, reading).map { it.written to it.transitive }

    @Test
    fun findsAVerbsPartnerEitherWay() {
        assertEquals(listOf("開ける" to true), partners("開く", "あく"))
        assertEquals(listOf("開く" to false), partners("開ける", "あける"))
        assertEquals(listOf("上げる" to true), partners("上がる", "あがる"))
        assertEquals(listOf("壊す" to true), partners("壊れる", "こわれる"))
        // The kanji read differently in each
        assertEquals(listOf("出す" to true), partners("出る", "でる"))
        assertEquals(listOf("消す" to true), partners("消える", "きえる"))
        // By reading too: 開く read ひらく has a pair of its own
        assertEquals(emptyList<Pair<String, Boolean>>(), partners("開く", "ひらく").filter { it.first == "開ける" })
    }

    @Test
    fun leavesOutPotentialsAndPassives() {
        assertEquals(emptyList<Pair<String, Boolean>>(), partners("頂ける", "いただける"))
        assertEquals(emptyList<Pair<String, Boolean>>(), partners("飲まれる", "のまれる"))
        assertEquals(emptyList<Pair<String, Boolean>>(), partners("眠れる", "ねむれる"))
        // A verb without a pair
        assertEquals(emptyList<Pair<String, Boolean>>(), partners("食べる", "たべる"))
    }
}
