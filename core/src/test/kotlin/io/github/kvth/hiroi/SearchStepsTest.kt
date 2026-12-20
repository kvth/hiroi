package io.github.kvth.hiroi

import io.github.kvth.hiroi.SearchSteps.Step
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SearchStepsTest {
    private val steps = SearchSteps()

    @Test
    fun backGoesThroughTheSearchesNotWhatWasTypedOnTheWay() {
        steps.show(Step("た"))
        steps.show(Step("たべ"))
        steps.show(Step("たべさせ"))
        steps.show(Step("たべ"))
        // A tile's word, even one the text is the start of
        steps.show(Step("食べ物", "食べ物", "たべもの"))
        // A character of it tapped, its results left scrolled down
        steps.show(Step("食べ物", "食べ物", "たべもの", at = 1), scroll = 120)
        steps.show(Step("*食べ*", handed = true))
        assertEquals(Step("食べ物", "食べ物", "たべもの", at = 1), steps.back())
        assertEquals(Step("食べ物", "食べ物", "たべもの", scroll = 120), steps.back())
        assertEquals(Step("たべ"), steps.back())
        assertNull(steps.back())
        assertEquals(Step("たべ"), steps.current)
    }

    @Test
    fun theEmptyPageIsNoStepButLeavingASearchForItKeepsIt() {
        steps.show(Step(""))
        steps.show(Step("はし"))
        steps.show(Step(""))
        assertEquals(Step("はし"), steps.back())
        assertNull(steps.back())
        // ✕, then the same word again: no second step for it
        steps.show(Step(""))
        steps.show(Step("はし"))
        steps.show(Step("かみ"))
        assertEquals(Step("はし"), steps.back())
        assertNull(steps.back())
    }

    @Test
    fun forgetsTheSearchShownAndTheOldest() {
        steps.show(Step("猫"))
        steps.show(Step("犬"))
        steps.forgetCurrent()
        assertEquals(Step("猫"), steps.current)
        steps.show(Step("鳥"))
        assertEquals(Step("猫"), steps.back())

        val few = SearchSteps(max = 2)
        for (query in listOf("一", "二", "三", "四")) few.show(Step(query))
        assertEquals(Step("三"), few.back())
        assertEquals(Step("二"), few.back())
        assertNull(few.back())
    }

    @Test
    fun keepsTheStepsWhenThePageIsMadeAgain() {
        steps.show(Step("はし"))
        steps.show(Step("走る", "走る", "はしる", handed = true))
        val again = SearchSteps().apply { restore(steps.save(scroll = 40)) }
        assertEquals(Step("走る", "走る", "はしる", handed = true, scroll = 40), again.current)
        assertEquals(Step("はし"), again.back())
        assertNull(again.back())
        assertNull(SearchSteps().apply { restore(SearchSteps().save()) }.current)
    }
}
