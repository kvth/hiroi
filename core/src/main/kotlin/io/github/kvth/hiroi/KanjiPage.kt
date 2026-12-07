package io.github.kvth.hiroi

import io.github.kvth.hiroi.anki.Html
import io.github.kvth.hiroi.japanese.KanjiLevels
import io.github.kvth.hiroi.japanese.Radical
import io.github.kvth.hiroi.marks.DeckKanji
import org.json.JSONArray
import org.json.JSONObject

/**
 * The kanji page's views, as HTML in the results' colours: the kanji by JLPT level and beyond
 * ([grid]: a grid, or a list with words), and finding kanji by their radicals ([radicals]).
 * Each kanji is coloured as the marks colour your words ([DeckKanji]): by the best known of
 * your words with it, with how many there are. What's tapped goes to Hiroi as hiroi({type…}):
 * "kanji" (open its card), "mode" (grid or list), "common" (a row's common words, when it
 * scrolls into view), "word" (look a word up), "radical" (choose or drop one), "radicalQuery"
 * (find radicals by name), "nickname" (give one a name of your own), "clearRadicals".
 */
class KanjiPage(private val colors: ResultsHtml.Colors) {
    /** The marks' rules: each one's name and colour, by id, in order; and how strong the colours are, in percent */
    data class Rules(val names: Map<String, String>, val colors: Map<String, Int>, val opacity: Int = 35)

    /**
     * The kanji in [sections], each section with how many of its kanji your words have, by
     * rule; as a grid (each kanji a cell, coloured, with the number of your words) or, as a
     * [list], a row per kanji with your words (the best known first) and then common words,
     * which are asked for as the row comes into view ([commonWords] fills them). A row shows
     * one line of them, and how many of yours there are, which a tap shows them all with.
     */
    fun grid(sections: List<KanjiLevels.Section>, deck: DeckKanji?, rules: Rules, list: Boolean): String = page(GRID_SCRIPT) {
        append("<div class=\"bar\">")
        append("<button class=\"mode").append(if (!list) " on" else "").append("\" onclick=\"hiroi({type: 'mode', list: false})\">Grid</button>")
        append("<button class=\"mode").append(if (list) " on" else "").append("\" onclick=\"hiroi({type: 'mode', list: true})\">List</button>")
        append("</div><nav class=\"levels\">")
        for ((i, section) in sections.withIndex()) append("<a href=\"#s").append(i).append("\">").append(Html.escape(short(section.name))).append("</a>")
        append("</nav>")
        for ((i, section) in sections.withIndex()) {
            append("<h2 id=\"s").append(i).append("\">").append(Html.escape(section.name)).append(" <span class=\"count\">").append(section.kanji.size).append(" kanji</span></h2>")
            summary(section, deck, rules)
            append(if (list) "<div class=\"list\">" else "<div class=\"grid\" lang=\"ja\">")
            for (kanji in section.kanji) if (list) row(kanji, deck, rules) else cell(kanji, deck, rules)
            append("</div>")
        }
    }

    /** "42 in your deck (53%): ● 30 Mature (38%) ● 8 Learning (10%) ● 4 New (5%)", each of the section's kanji */
    private fun StringBuilder.summary(section: KanjiLevels.Section, deck: DeckKanji?, rules: Rules) {
        if (deck == null) return
        val byRule = section.kanji.mapNotNull(deck::rule).groupingBy { it }.eachCount()
        val known = byRule.values.sum()
        val total = section.kanji.size
        append("<div class=\"summary\">").append(known).append(" in your deck")
        if (known > 0) {
            append(" <span class=\"share\">").append(percent(known, total)).append("</span>:")
            for ((id, name) in rules.names) {
                val count = byRule[id] ?: continue
                append(" <span class=\"rule\"><span class=\"dot\" style=\"color: ").append(css(rules.colors[id])).append("\">●</span> ")
                    .append(count).append(' ').append(Html.escape(name)).append(" <span class=\"share\">").append(percent(count, total)).append("</span></span>")
            }
        }
        append("</div>")
    }

    /** [count] of [total] as "(38%)": never 0% for some nor 100% for not all, but "(<1%)" and "(99%)" */
    private fun percent(count: Int, total: Int): String {
        val share = Math.round(count * 100.0 / total).toInt()
        return when {
            count > 0 && share == 0 -> "(&lt;1%)"
            count < total && share == 100 -> "(99%)"
            else -> "($share%)"
        }
    }

    private fun StringBuilder.cell(kanji: String, deck: DeckKanji?, rules: Rules) {
        val words = deck?.words(kanji).orEmpty()
        append("<button class=\"k\" data-k=\"").append(Html.escape(kanji)).append('"')
        background(deck?.rule(kanji), rules)
        append('>').append(Html.escape(kanji))
        if (words.isNotEmpty()) append("<small>").append(words.size).append("</small>")
        append("</button>")
    }

    private fun StringBuilder.row(kanji: String, deck: DeckKanji?, rules: Rules) {
        val words = deck?.words(kanji).orEmpty()
        append("<div class=\"row\"><button class=\"k\" lang=\"ja\" data-k=\"").append(Html.escape(kanji)).append('"')
        background(deck?.rule(kanji), rules)
        append('>').append(Html.escape(kanji)).append("</button><div class=\"words\" lang=\"ja\">")
        for (word in words) {
            append("<span class=\"word\" data-word=\"").append(Html.escape(word.word)).append("\" style=\"border-bottom-color: ")
                .append(css(rules.colors[word.rule])).append("\">").append(Html.escape(word.word)).append("</span> ")
        }
        append("<span class=\"common\" data-common=\"").append(Html.escape(kanji)).append("\"></span></div>")
        // How many of yours there are, or ⋯ for a row without any whose common words don't fit
        append("<button class=\"total").append(if (words.isEmpty()) " none" else "").append("\" aria-expanded=\"false\">")
            .append(if (words.isEmpty()) "⋯" else words.size.toString()).append("</button></div>")
    }

    /**
     * A row's common words ([words]: expression and reading), as the script's setCommon puts
     * them in: the words that aren't yours, a tap looking one up.
     */
    fun commonWords(kanji: String, words: List<Pair<String, String>>, deck: DeckKanji?): String {
        val yours = deck?.words(kanji).orEmpty().map { it.word }.toSet()
        val html = buildString {
            for ((expression, reading) in words) {
                if (expression in yours) continue
                append("<span class=\"word common-word\" data-word=\"").append(Html.escape(expression)).append("\" title=\"").append(Html.escape(reading)).append("\">")
                    .append(Html.escape(expression)).append("</span> ")
            }
        }
        return "setCommon(" + JSONObject.quote(kanji) + "," + JSONObject.quote(html) + ");"
    }

    /**
     * The radicals in rows by their strokes, with a field to find them by name (theirs, or
     * the [nicknames] you gave them), above them the kanji with all those chosen. [update]
     * shows what's chosen.
     */
    fun radicals(radicals: List<Radical>, nicknames: Map<String, List<String>>): String = page(RADICALS_SCRIPT) {
        append("<div class=\"radical-page\"><div class=\"top\"><input id=\"q\" type=\"search\" placeholder=\"Find a radical: mouth, くち, a name you gave it…\" oninput=\"hiroi({type: 'radicalQuery', q: this.value})\">")
        append("<div class=\"chosen\"><span id=\"count\">Choose radicals; long-press one to name it</span><button class=\"clear\" onclick=\"hiroi({type: 'clearRadicals'})\">Clear</button></div>")
        append("<div id=\"results\" class=\"grid results\" lang=\"ja\"></div></div><div class=\"radicals\" lang=\"ja\">")
        for ((strokes, group) in radicals.groupBy { it.strokes }.toSortedMap()) {
            append("<span class=\"strokes\">").append(strokes).append("</span>")
            for (radical in group) {
                val names = (radical.names + nicknames[radical.glyph].orEmpty()).joinToString(", ")
                append("<button class=\"r\" data-r=\"").append(Html.escape(radical.glyph)).append("\" title=\"").append(Html.escape(names)).append("\">")
                    .append(Html.escape(radical.glyph)).append("</button>")
            }
        }
        append("</div></div>")
    }

    /**
     * The script that shows the radical search's state: [chosen] radicals marked, those that
     * can't be chosen with them dimmed, those [named] by the query shown (all if null), and
     * the kanji found ([kanji], the first [MAX_FOUND]), coloured as in the grid.
     */
    fun update(chosen: Set<String>, possible: Set<String>, named: Set<String>?, kanji: List<String>, deck: DeckKanji?, rules: Rules): String {
        val found = buildString {
            for (k in kanji.take(MAX_FOUND)) cell(k, deck, rules)
        }
        val count = when {
            chosen.isEmpty() -> "Choose radicals; long-press one to name it"
            kanji.size > MAX_FOUND -> "${kanji.size} kanji, the first $MAX_FOUND"
            else -> "${kanji.size} kanji"
        }
        return "update(" + JSONArray(chosen.toList()) + "," + JSONArray(possible.toList()) + "," + (named?.let { JSONArray(it.toList()).toString() } ?: "null") + "," +
            JSONObject.quote(found) + "," + JSONObject.quote(count) + ");"
    }

    /** N5, Jōyō, Names, Deck: a section's name in the bar of links to them */
    private fun short(name: String) = when (name) {
        KanjiLevels.JOYO -> "Jōyō"
        KanjiLevels.JINMEIYO -> "Names"
        KanjiLevels.DECK -> "Deck"
        else -> name
    }

    private fun StringBuilder.background(rule: String?, rules: Rules) {
        val color = rule?.let(rules.colors::get) ?: return
        val alpha = (rules.opacity.coerceIn(10, 80) * 255 / 100)
        append(" style=\"background: ").append(String.format("#%06X%02X", color and 0xFFFFFF, alpha)).append('"')
    }

    private fun css(color: Int?) = if (color == null) colors.secondary else String.format("#%06X", color and 0xFFFFFF)

    private fun page(script: String, body: StringBuilder.() -> Unit): String = buildString {
        append("<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><style>")
        append(style())
        append("</style></head><body>")
        body()
        append("<script>").append(COMMON_SCRIPT).append(script).append("</script></body></html>")
    }

    private fun style() = """
        body { margin: 0; padding: 0 12px 24px; color: ${colors.text}; background: ${colors.background}; font-family: sans-serif; }
        button { font: inherit; color: inherit; }
        .bar { display: flex; gap: 6px; padding: 10px 0 4px; }
        .mode { border: 1px solid ${colors.secondary}66; background: none; border-radius: 14px; padding: 3px 14px; }
        .mode.on { background: ${colors.accent}26; color: ${colors.accent}; border-color: ${colors.accent}; font-weight: bold; }
        .levels { position: sticky; top: 0; z-index: 1; display: flex; gap: 4px; overflow-x: auto; padding: 6px 0; background: ${colors.background}; }
        .levels a { flex: none; padding: 3px 10px; border-radius: 14px; color: ${colors.accent}; text-decoration: none; background: ${colors.accent}14; }
        h2 { margin: 16px 0 2px; font-size: 1.15em; }
        h2 .count, .summary { color: ${colors.secondary}; font-size: 0.8em; font-weight: normal; }
        .summary .rule { white-space: nowrap; margin-left: 4px; }
        .summary .share { opacity: 0.8; }
        .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(2.6em, 1fr)); gap: 4px; margin-top: 8px; }
        .k { position: relative; border: 1px solid ${colors.secondary}40; border-radius: 6px; background: none; font-size: 1.5em; padding: 4px 0; line-height: 1.2; }
        .k small { position: absolute; right: 2px; bottom: 0; font-size: 0.4em; color: ${colors.secondary}; }
        .list .row { display: flex; gap: 10px; align-items: flex-start; padding: 6px 0; border-bottom: 1px solid ${colors.secondary}26; }
        .list .k { flex: none; width: 2.2em; }
        .words { flex: 1; min-width: 0; line-height: 2; max-height: 2em; overflow: hidden; }
        .open .words { max-height: none; }
        .total { flex: none; border: none; background: none; padding: 0 2px; font-size: 0.85em; line-height: 2.35; color: ${colors.secondary}; }
        .clipped .total, .open .total { color: ${colors.accent}; font-weight: bold; }
        .total.none { visibility: hidden; }
        .clipped .total.none, .open .total.none { visibility: visible; }
        .word { border-bottom: 2px solid transparent; margin-right: 4px; white-space: nowrap; }
        .common-word { color: ${colors.secondary}; }
        .radical-page { display: flex; flex-direction: column; height: 100vh; }
        .top { flex: none; padding-top: 10px; }
        #q { width: 100%; box-sizing: border-box; padding: 8px; font-size: 1em; border: 1px solid ${colors.secondary}66; border-radius: 6px; background: none; color: inherit; }
        .chosen { display: flex; justify-content: space-between; align-items: center; color: ${colors.secondary}; font-size: 0.85em; padding: 6px 0; }
        .clear { border: none; background: none; color: ${colors.accent}; }
        .results { max-height: 28vh; overflow-y: auto; margin: 0; }
        .radicals { flex: 1; overflow-y: auto; display: flex; flex-wrap: wrap; gap: 4px; align-content: flex-start; padding: 8px 0; border-top: 1px solid ${colors.secondary}40; }
        .strokes { width: 1.8em; height: 1.8em; line-height: 1.8em; text-align: center; border-radius: 4px; background: ${colors.secondary}; color: ${colors.background.takeIf { it != "transparent" } ?: "white"}; font-size: 0.85em; }
        .r { width: 2em; height: 2em; border: 1px solid ${colors.secondary}40; border-radius: 6px; background: none; font-size: 1.2em; padding: 0; }
        .r.on { background: ${colors.accent}; color: ${colors.background.takeIf { it != "transparent" } ?: "white"}; border-color: ${colors.accent}; }
        .r.off { opacity: 0.25; }
        .r[hidden] { display: none; }
    """.trimIndent()

    private companion object {
        /** How many kanji the radical search shows */
        const val MAX_FOUND = 300

        val COMMON_SCRIPT = """
            function hiroi(message) { Hiroi.post(JSON.stringify(message)); }
            // A kanji opens its card, a word is looked up
            document.addEventListener('click', function (e) {
              var word = e.target.closest('[data-word]');
              if (word) { hiroi({type: 'word', word: word.dataset.word}); return; }
              var kanji = e.target.closest('[data-k]');
              if (kanji) hiroi({type: 'kanji', kanji: kanji.dataset.k});
            });
        """.trimIndent()

        /**
         * The list's common words, asked for as each row comes into view; a row whose words
         * don't fit on its line is marked clipped, and its count opens and closes it
         */
        val GRID_SCRIPT = """
            function fit(row) {
              var words = row.querySelector('.words');
              row.classList.add('seen');
              row.classList.toggle('clipped', !row.classList.contains('open') && words.scrollHeight > words.clientHeight + 1);
            }
            var asked = new IntersectionObserver(function (entries) {
              entries.forEach(function (entry) {
                if (!entry.isIntersecting) return;
                asked.unobserve(entry.target);
                fit(entry.target.closest('.row'));
                hiroi({type: 'common', kanji: entry.target.dataset.common});
              });
            }, {rootMargin: '200px'});
            document.querySelectorAll('[data-common]').forEach(function (e) { asked.observe(e); });
            function setCommon(kanji, html) {
              document.querySelectorAll('[data-common]').forEach(function (e) {
                if (e.dataset.common !== kanji) return;
                e.innerHTML = html;
                fit(e.closest('.row'));
              });
            }
            document.addEventListener('click', function (e) {
              var total = e.target.closest('.total');
              if (!total) return;
              var row = total.closest('.row');
              total.setAttribute('aria-expanded', row.classList.toggle('open'));
              fit(row);
            });
            window.addEventListener('resize', function () { document.querySelectorAll('.row.seen').forEach(fit); });
        """.trimIndent()

        val RADICALS_SCRIPT = """
            var pressed = null;
            document.querySelectorAll('.r').forEach(function (r) {
              r.addEventListener('click', function () { hiroi({type: 'radical', glyph: r.dataset.r}); });
              r.addEventListener('contextmenu', function (e) { e.preventDefault(); hiroi({type: 'nickname', glyph: r.dataset.r}); });
            });
            function update(chosen, possible, named, found, count) {
              document.querySelectorAll('.r').forEach(function (r) {
                var g = r.dataset.r, on = chosen.indexOf(g) >= 0;
                r.classList.toggle('on', on);
                r.classList.toggle('off', !on && possible.indexOf(g) < 0);
                r.hidden = !on && named !== null && named.indexOf(g) < 0;
              });
              document.querySelectorAll('.strokes').forEach(function (s) {
                var next = s.nextElementSibling, shown = false;
                while (next && next.classList.contains('r')) { if (!next.hidden) shown = true; next = next.nextElementSibling; }
                s.hidden = !shown;
              });
              document.getElementById('results').innerHTML = found;
              document.getElementById('count').textContent = count;
            }
            function setNames(glyph, names) {
              document.querySelectorAll('.r').forEach(function (r) { if (r.dataset.r === glyph) r.title = names; });
            }
        """.trimIndent()
    }
}
