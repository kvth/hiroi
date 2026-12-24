package io.github.kvth.hiroi

import io.github.kvth.hiroi.anki.HiroiStyles
import io.github.kvth.hiroi.anki.Html
import io.github.kvth.hiroi.dictionary.TermGroup
import io.github.kvth.hiroi.japanese.Conjugations
import io.github.kvth.hiroi.japanese.Conjugator
import io.github.kvth.hiroi.japanese.Deinflector
import io.github.kvth.hiroi.japanese.Japanese
import io.github.kvth.hiroi.japanese.Mazegaki
import io.github.kvth.hiroi.japanese.VerbPairs

/**
 * A word's conjugations ([Conjugator]) as a table, as the results' "Conjugations" and the
 * {conjugations} marker show them: a row for each form, affirmative and negative side by side,
 * the polite forms under the plain ones; the form that was looked up in bold. A word with two
 * (心配: a する verb and a な-adjective) has a table for each, each under what it's for. Above
 * them, a verb's intransitive or transitive partner ([VerbPairs]). What's made by a rule that
 * doesn't hold for every word (the pairs, お〜になる) says it's guessed. In the results, a row's name
 * says what the form is for when tapped, and the forms made with them (ている, てしまう…) are
 * folded under the table, each group of what they're made from folded too, with how many it has
 * and the first few endings; what has the one looked up is open. On
 * a card it has only the rows chosen for cards ([CARD_ROWS]), its look inline (the polite forms
 * and the row names fainter), in the card's colours, the descriptions as the names' tooltips;
 * the results page's CSS styles it by its classes instead.
 */
object ConjugationTable {
    /** [term]'s conjugations, by its entries' parts of speech; none if it doesn't conjugate */
    fun of(term: TermGroup): List<Conjugations> = Conjugator.conjugate(
        term.expression, term.reading,
        term.entries.map { it.rules },
        term.entries.map { it.definitionTags + " " + it.termTags + " " + it.glossary },
        // 勉強した: dictionaries list する verbs under the noun
        suru = term.inflections.firstOrNull() == "する",
    )

    /** The verbs [term] goes with as an intransitive and transitive pair, if it's a verb that has one */
    fun pairs(term: TermGroup, tables: List<Conjugations>): List<VerbPairs.Partner> =
        if (tables.any { "verb" in it.kind }) VerbPairs.of(term.expression, term.reading) else emptyList()

    /** What was looked up as the tables have it: the form to put in bold ([text]) and its [name] */
    data class Found(val text: String, val name: String)

    /**
     * What [term] was looked up as, if it's inflected (not the dictionary form): the form in the
     * tables it is, else the one it's an inflection of with the fewest steps, which Yomitan's
     * rules name ("Completed (てしまう) + -た" for 壊れちゃった); null if it's none of them. Written
     * otherwise than [term] (its other spelling 足が付く for 足がついた, 観る for 見た), it's the form spelled
     * as the tables have it ([sameForm]).
     */
    fun find(tables: List<Conjugations>, term: TermGroup): Found? {
        if (term.inflections.isEmpty()) return null
        val candidates = listOf(term.source to emptyList<String>(), term.transformed to emptyList()) +
            Deinflector.deinflect(term.transformed).map { it.text to it.inflections }.sortedBy { it.second.size }
        for ((text, steps) in candidates) {
            val name = formName(tables, listOf(text)) ?: continue
            return Found(text, name + steps.joinToString("") { " + $it" })
        }
        for ((text, steps) in candidates) {
            val (form, name) = form(tables) { sameForm(text, it) } ?: continue
            return Found(form.text, name + steps.joinToString("") { " + $it" })
        }
        return null
    }

    /**
     * Whether [text] is [form] written another way: with some of its kanji in kana or the other
     * way round ([Mazegaki]: 足がついた, 足が付いた), or other kanji with the same kana around them (見た, 観た).
     */
    private fun sameForm(text: String, form: Conjugations.Form): Boolean {
        fun kana(s: String) = Japanese.toHiragana(s).replace(Regex("[^぀-ヿ]+"), "*")
        return Mazegaki.matches(text, form.text, form.kana) || Mazegaki.matches(form.text, text, form.kana) ||
            text.any(Japanese::isKanji) && kana(text) == kana(form.text)
    }

    /**
     * Which form [bold] is, by its row and column: "Past, negative", "Present, polite";
     * null if it isn't in the tables
     */
    fun formName(tables: List<Conjugations>, bold: List<String>): String? = form(tables, matcher(bold))?.second

    /** The first form in the tables that [match]es, with its name as [formName] gives it */
    private fun form(tables: List<Conjugations>, match: (Conjugations.Form) -> Boolean): Pair<Conjugations.Form, String>? {
        for (conjugations in tables) {
            for (row in conjugations.rows + conjugations.more) {
                val columns = listOf(row.affirmative to "", row.negative to "negative", row.politeAffirmative to "polite", row.politeNegative to "polite negative")
                for ((forms, column) in columns) {
                    val form = forms.firstOrNull(match) ?: continue
                    return form to row.name + if (column.isEmpty()) "" else ", $column"
                }
            }
        }
        return null
    }

    private fun matcher(bold: List<String>): (Conjugations.Form) -> Boolean {
        val kana = bold.filter { it.isNotEmpty() }.map(Japanese::toHiragana).toSet()
        return { form -> form.text in bold || Japanese.toHiragana(form.kana) in kana }
    }

    /**
     * The tables as HTML. On a [card], only the rows [cardRows] has ([cardKey]), the more forms
     * chosen after the others; a table without any is left out, and the pair line without
     * [PAIR]. Empty if nothing is left. A card's styles are inline unless [inlineStyles] is
     * false: then they're in the note type ([HiroiStyles]).
     */
    fun html(
        tables: List<Conjugations>,
        bold: List<String>,
        card: Boolean,
        pairs: List<VerbPairs.Partner> = emptyList(),
        cardRows: Set<String> = CARD_DEFAULT,
        inlineStyles: Boolean = true,
    ): String = buildString {
        val inline = card && inlineStyles
        val chosen = tables.mapNotNull { conjugations ->
            if (!card) return@mapNotNull conjugations
            val rows = conjugations.rows.filter { cardKey(conjugations.group, it) in cardRows } + conjugations.more.filter { cardKey(MORE, it) in cardRows }
            conjugations.copy(rows = rows, more = emptyList()).takeIf { rows.isNotEmpty() }
        }
        if (pairs.isNotEmpty() && (!card || PAIR in cardRows)) pairLine(pairs, card, inline)
        val match = matcher(bold)
        for (conjugations in chosen) {
            if (chosen.size > 1) {
                append("<div class=\"conjugation-kind\"")
                append(HiroiStyles.CONJUGATION_KIND.attribute(inline))
                append('>').append(Html.escape(conjugations.kind)).append("</div>")
            }
            table(conjugations.rows, match, card, inline, kind = conjugations.kind)
            if (!card && conjugations.more.isNotEmpty()) {
                fun open(rows: List<Conjugations.Row>) = if (rows.any { row -> row.forms.any(match) }) " open" else ""
                append("<details class=\"conjugation-more\"").append(open(conjugations.more)).append("><summary>More forms ")
                count(conjugations.more.size)
                append("</summary>")
                val groups = conjugations.more.groupBy { it.group }
                if (groups.size == 1) table(conjugations.more, match, card = false, inline = false, kind = null)
                else for ((group, rows) in groups) {
                    append("<details class=\"form-group\"").append(open(rows)).append("><summary>").append(Html.escape(group)).append(' ')
                    count(rows.size)
                    val endings = rows.mapNotNull { ENDING.find(it.name)?.groupValues?.get(1) }
                    if (endings.isNotEmpty()) {
                        append(" <span class=\"form-endings\" lang=\"ja\">").append(Html.escape(endings.take(3).joinToString("・")))
                        if (endings.size > 3) append("…")
                        append("</span>")
                    }
                    append("</summary>")
                    table(rows, match, card = false, inline = false, kind = null)
                    append("</details>")
                }
                append("</details>")
            }
        }
    }

    /** A row name's ending, for its group's summary: ている in "Progressive (ている)" */
    private val ENDING = Regex("\\(([^)]*)\\)")

    private fun StringBuilder.count(n: Int) {
        append("<span class=\"form-count\">").append(n).append("</span>")
    }

    /** Groups of rows for [cardKey] besides [Conjugations.group]'s: the more forms */
    const val MORE = "more"

    /** The verb pair line, as a card row */
    const val PAIR = "verb:Pair"

    /** How [CARD_ROWS] names a row of [group]'s tables: "verb:Past", "more:Try (てみる)", "verb:Honorific (guessed)" */
    fun cardKey(group: String, row: Conjugations.Row) = group + ":" + row.name + if (row.guessed) " (guessed)" else ""

    /**
     * The rows cards have unless chosen otherwise: those where a verb or い-adjective changes
     * (the rest is made from them), a verb's own honorific and humble words (not the guessed
     * お〜になる) and its pair; な-adjectives none, as theirs are the word and an ending.
     */
    val CARD_DEFAULT: Set<String> = setOf(
        "verb:Present", "verb:Past", "verb:て-form", "verb:Volitional", "verb:Potential", "verb:Honorific", "verb:Humble", PAIR,
        "adj-i:Present", "adj-i:Past", "adj-i:て-form", "adj-i:Adverb",
    )

    /**
     * Every row a card can have, as its key ([cardKey]) and a name for choosing it: the rows of
     * a verb (書く, 開ける for the forms only transitive or ichidan verbs have), an い-adjective
     * and a な-adjective, then the more forms.
     */
    val CARD_ROWS: List<Pair<String, String>> by lazy {
        val verbs = listOf(
            Conjugator.conjugate("書く", "かく", listOf("v5")).single(),
            Conjugator.conjugate("開ける", "あける", listOf("v1"), listOf("vt")).single(),
            Conjugator.conjugate("食べる", "たべる", listOf("v1")).single(),
        )
        val adjective = Conjugator.conjugate("高い", "たかい", listOf("adj-i")).single()
        val na = Conjugator.conjugate("静か", "しずか", listOf(""), listOf("adj-na")).single()
        val out = LinkedHashMap<String, String>()
        for (row in verbs.flatMap { it.rows }) {
            if (row.name == "Honorific" || row.name == "Humble") {
                // In their place: the own words (召し上がる, 伺う), then the guessed ones (お書きになる, お書きする)
                if (row.name == "Humble") continue
                out["verb:Honorific"] = "Verbs · Honorific, own words (召し上がる)"
                out["verb:Humble"] = "Verbs · Humble, own words (伺う)"
                out["verb:Honorific (guessed)"] = "Verbs · Honorific, guessed (お〜になる)"
                out["verb:Humble (guessed)"] = "Verbs · Humble, guessed (お〜する)"
            } else out[cardKey(Conjugations.VERB, row)] = "Verbs · " + row.name
        }
        out[PAIR] = "Verbs · Intransitive or transitive pair (guessed)"
        for (row in adjective.rows) out[cardKey(Conjugations.ADJECTIVE, row)] = "い-adjectives · " + row.name
        for (row in na.rows) out[cardKey(Conjugations.NA_ADJECTIVE, row)] = "な-adjectives · " + row.name
        for (row in verbs.flatMap { it.more } + adjective.more + na.more) {
            out.getOrPut(cardKey(MORE, row)) { "More · " + (if (row.group.isEmpty()) "adjectives" else row.group) + " · " + row.name }
        }
        out.toList()
    }

    /** "Transitive · intransitive: 開く": what the verb is and its partners, each tappable to look up in the results */
    private fun StringBuilder.pairLine(pairs: List<VerbPairs.Partner>, card: Boolean, inline: Boolean) {
        val transitive = !pairs.first().transitive
        append("<div class=\"verb-pair\"").append(HiroiStyles.VERB_PAIR.attribute(inline))
        append('>').append(if (transitive) "Transitive (takes an object) · intransitive: " else "Intransitive (no object) · transitive: ")
        pairs.filter { it.transitive != transitive }.forEachIndexed { i, partner ->
            if (i > 0) append("、")
            if (card) append("<span lang=\"ja\">").append(Html.escape(partner.written)).append("</span>")
            else append("<span class=\"pair-word\" lang=\"ja\" role=\"link\" tabindex=\"0\" data-query=\"").append(Html.escape(partner.written)).append("\">")
                .append(Html.escape(partner.written)).append("</span>")
        }
        guess(inline)
        append("</div>")
    }

    /** " (guessed)": what's made by a rule that doesn't hold for every word; [inline]: styled for a card */
    private fun StringBuilder.guess(inline: Boolean) {
        append(" <span class=\"guessed\"").append(HiroiStyles.GUESSED.attribute(inline))
        append(">(guessed)</span>")
    }

    /** [kind]: the main table's, which has the columns' names; null for the more forms. [inline]: a card's, styled inline */
    private fun StringBuilder.table(rows: List<Conjugations.Row>, match: (Conjugations.Form) -> Boolean, card: Boolean, inline: Boolean, kind: String?) {
        val cellStyle = HiroiStyles.CONJUGATION_CELL.attribute(inline)
        val nameStyle = HiroiStyles.CONJUGATION_NAME.attribute(inline)
        fun cell(plain: List<Conjugations.Form>, polite: List<Conjugations.Form>) {
            append("<td lang=\"ja\"").append(cellStyle).append('>')
            for ((forms, kind) in listOf(plain to "plain", polite to "polite")) {
                for (form in forms) {
                    append("<div class=\"").append(kind).append('"')
                    if (kind == "polite") append(HiroiStyles.POLITE.attribute(inline))
                    append('>')
                    val text = Html.escape(form.text)
                    if (match(form)) append("<b class=\"looked-up\">").append(text).append("</b>") else append(text)
                    append("</div>")
                }
            }
            append("</td>")
        }
        append("<table class=\"conjugation-table\"")
        if (kind != null) append(" data-kind=\"").append(Html.escape(kind)).append('"')
        append(HiroiStyles.CONJUGATION_TABLE.attribute(inline))
        append('>')
        if (kind != null) append("<tr><th").append(nameStyle).append("></th><th").append(nameStyle).append(">Affirmative</th><th").append(nameStyle).append(">Negative</th></tr>")
        for (row in rows) {
            append("<tr><th").append(nameStyle)
            if (card && row.description.isNotEmpty()) append(" title=\"").append(Html.escape(row.description)).append('"')
            append('>')
            if (card || row.description.isEmpty()) append(Html.escape(row.name))
            else append("<span class=\"form-name\" role=\"button\" tabindex=\"0\" aria-expanded=\"false\" onclick=\"formInfo(this)\">").append(Html.escape(row.name)).append("</span>")
            if (row.guessed) guess(inline)
            append("</th>")
            cell(row.affirmative, row.politeAffirmative)
            cell(row.negative, row.politeNegative)
            append("</tr>")
            if (!card && row.description.isNotEmpty()) append("<tr class=\"form-info\" hidden><td colspan=\"3\">").append(Html.escape(row.description)).append("</td></tr>")
        }
        append("</table>")
    }
}
