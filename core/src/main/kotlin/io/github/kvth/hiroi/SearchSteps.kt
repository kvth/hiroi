package io.github.kvth.hiroi

import org.json.JSONArray
import org.json.JSONObject

/**
 * The searches the search page went through, which Back goes back to one by one: a search is a
 * step of its own unless it's the one before typed on or back (たべ, たべさせ, たべ), as the
 * search history has it. The empty page is no step to go back to, but leaving a search for it
 * (✕) keeps that search. At most [max] steps are kept, the oldest forgotten.
 */
class SearchSteps(private val max: Int = MAX) {

    /**
     * A search: [query] as the search box had it; [word] and [reading] if a tile's word was
     * searched (or a link's), which shows only that word; [handed]: the text wasn't typed, so its
     * question marks are no wildcards; [at]: the character of the query tapped, whose word it
     * looked up, or -1; [scroll]: how far its results were scrolled when it was left.
     */
    data class Step(
        val query: String,
        val word: String = "",
        val reading: String = "",
        val handed: Boolean = false,
        val at: Int = -1,
        val scroll: Int = 0,
    )

    private val before = ArrayList<Step>()

    /** The search shown now; null before the first */
    var current: Step? = null
        private set

    /**
     * [step] is shown now; the one shown so far, scrolled to [scroll], is kept to go back to
     * unless [step] is it typed on or back. From the empty page, the search kept last typed
     * again (✕, then the same word) is that one again, not another step.
     */
    fun show(step: Step, scroll: Int = 0) {
        val now = current
        if (now != null && now.query.isNotEmpty() && !sameSearch(now, step)) {
            before += now.copy(scroll = scroll)
            if (before.size > max) before.removeAt(0)
        } else if (now != null && now.query.isEmpty() && before.lastOrNull()?.let { sameSearch(it, step) } == true) {
            before.removeAt(before.lastIndex)
        }
        current = step
    }

    /** The search before the one shown, which is shown now; null if there's none */
    fun back(): Step? = before.removeLastOrNull()?.also { current = it }

    /** Forgets the search shown, as if it wasn't searched (the clipboard's, undone): the one before is shown again */
    fun forgetCurrent() {
        current = before.removeLastOrNull()
    }

    /** Whether [b] is [a] typed on or back, or [a] again: neither a tile's word nor a character tapped, or the same */
    private fun sameSearch(a: Step, b: Step): Boolean =
        b.query.isNotEmpty() && a.word == b.word && a.reading == b.reading && a.at == b.at &&
            (if (a.word.isEmpty() && a.at < 0) b.query.startsWith(a.query) || a.query.startsWith(b.query) else a.query == b.query)

    /** As text, to [restore] when the page is made again (turning the phone); the search shown is scrolled to [scroll] */
    fun save(scroll: Int = current?.scroll ?: 0): String =
        JSONArray().apply { for (step in before + listOfNotNull(current?.copy(scroll = scroll))) put(json(step)) }.put(current != null).toString()

    /** What [save] made */
    fun restore(saved: String) {
        val array = runCatching { JSONArray(saved) }.getOrNull() ?: return
        val steps = (0 until array.length() - 1).mapNotNull { array.optJSONObject(it)?.let(::step) }
        val hasCurrent = array.optBoolean(array.length() - 1)
        before.clear()
        before += if (hasCurrent) steps.dropLast(1) else steps
        current = if (hasCurrent) steps.lastOrNull() else null
    }

    private fun json(step: Step) = JSONObject()
        .put("query", step.query).put("word", step.word).put("reading", step.reading)
        .put("handed", step.handed).put("at", step.at).put("scroll", step.scroll)

    private fun step(o: JSONObject) = Step(
        o.optString("query"), o.optString("word"), o.optString("reading"),
        o.optBoolean("handed"), o.optInt("at", -1), o.optInt("scroll"),
    )

    companion object {
        /** How many searches Back can go back through */
        const val MAX = 30
    }
}
