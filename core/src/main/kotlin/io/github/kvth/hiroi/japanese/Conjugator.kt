package io.github.kvth.hiroi.japanese

/**
 * A verb's or adjective's conjugations, as Akebi's table shows them: [rows] of forms (past,
 * potential…), each affirmative and negative, plain and polite, and [more] forms made with them
 * (ている, てしまう, なきゃ…). [kind] says what conjugates so ("godan verb").
 */
data class Conjugations(val kind: String, val rows: List<Row>, val more: List<Row> = emptyList(), val group: String = VERB) {
    /** One way to say a form: as the dictionary writes the word ([text]: 書かない) and in kana (かかない) */
    data class Form(val text: String, val kana: String)

    /**
     * A form of the word: each cell has its ways to say it, none if there's no such form (食べよう's
     * negative); [description] says what it's for. [guessed]: made by a rule that doesn't hold for
     * every word (お〜になる), so it may not be said. [group]: what a more form is made from
     * ("て-form"), which the results head them with.
     */
    data class Row(
        val name: String,
        val affirmative: List<Form>,
        val negative: List<Form>,
        val politeAffirmative: List<Form> = emptyList(),
        val politeNegative: List<Form> = emptyList(),
        val description: String = "",
        val guessed: Boolean = false,
        val group: String = "",
    ) {
        val forms: List<Form> get() = affirmative + negative + politeAffirmative + politeNegative
    }

    companion object {
        /** What conjugates so, as [group]: verbs, い-adjectives, な-adjectives */
        const val VERB = "verb"
        const val ADJECTIVE = "adj-i"
        const val NA_ADJECTIVE = "adj-na"
    }
}

/**
 * Conjugates verbs and adjectives by their dictionary's part of speech (Yomitan's rules: v1, v5,
 * vs, vk, vz, adj-i), the irregular ones (行く, ある, くださる, 問う, くれる…) told apart by their
 * spelling. Dictionaries leave some out of the rules, so their tags and definitions are read for
 * JMdict's parts of speech too: する nouns (勉強, "vs"), な-adjectives (静か, "adj-na"), 愛する's
 * class ("vs-s") and いい's ("adj-ix").
 */
object Conjugator {
    /**
     * [expression]'s conjugations ([reading] its kana), none if it doesn't conjugate or the parts
     * of speech don't say how. [rules]: each dictionary entry's rules (space-separated);
     * [partsOfSpeech]: its tags and definitions, searched for the parts of speech the rules don't
     * have. [suru]: the word was found as a する verb (勉強した), so it's one even if no entry says.
     * A noun can be both a する verb and a な-adjective (心配), so it has both tables, in the
     * order the parts of speech give them (the する verb first if it was found as one).
     */
    fun conjugate(expression: String, reading: String, rules: List<String>, partsOfSpeech: List<String> = emptyList(), suru: Boolean = false): List<Conjugations> {
        val kana = reading.ifEmpty { expression }
        val ruled = rules.indices.firstNotNullOfOrNull { i -> kind(expression, kana, rules[i].split(' ').toSet(), partsOfSpeech.getOrElse(i) { "" })?.let { it to i } }
        val kinds = ruled?.first?.let(::listOf) ?: nounKinds(expression, partsOfSpeech.joinToString("\n"), suru)
        val transitive = ruled?.let { transitive(partsOfSpeech.getOrElse(it.second) { "" }) } ?: transitive(partsOfSpeech.joinToString("\n"))
        return kinds.mapNotNull { kind ->
            val written = rows(kind, expression, transitive) ?: return@mapNotNull null
            val spoken = rows(kind, kana, transitive)?.takeIf { it.size == written.size } ?: return@mapNotNull null
            val all = written.zip(spoken) { w, k ->
                fun cell(i: Int) = w.cells[i].zip(k.cells[i]) { text, inKana -> Conjugations.Form(text, inKana) }
                w.more to Conjugations.Row(w.name, cell(0), cell(1), cell(2), cell(3), DESCRIPTIONS[w.name].orEmpty(), group = w.group)
            }
            val rows = all.filter { !it.first }.map { it.second }.toMutableList()
            // The honorific and humble forms before the ます-stem
            rows.addAll(rows.indexOfFirst { it.name == "ます-stem" }.takeIf { it >= 0 } ?: rows.size, keigo(kind, expression, kana, transitive))
            val group = when (kind) {
                is Kind.Adjective -> Conjugations.ADJECTIVE
                Kind.NaAdjective -> Conjugations.NA_ADJECTIVE
                else -> Conjugations.VERB
            }
            Conjugations(kind.label, rows, all.filter { it.first }.map { it.second }, group)
        }
    }

    /**
     * Whether a verb is transitive by the first sense its parts of speech say ("vt", "vi", or
     * Jitendex's titles); null if they don't say
     */
    private fun transitive(partsOfSpeech: String): Boolean? {
        fun at(code: String, title: String) = listOfNotNull(
            Regex("(^|\\s)$code(\\s|$)").find(partsOfSpeech)?.range?.first,
            partsOfSpeech.indexOf("\"$title\"").takeIf { it >= 0 },
        ).minOrNull()
        val vt = at("vt", "transitive verb")
        val vi = at("vi", "intransitive verb")
        return if (vt == null || vi == null) vt?.let { true } ?: vi?.let { false } else vt < vi
    }

    /**
     * Without rules: what JMdict's parts of speech, as a tag (JMdict for Yomitan's "vs", "adj-na")
     * or a definition's (Jitendex's titles) say the noun is, the first said first.
     */
    private fun nounKinds(expression: String, partsOfSpeech: String, suru: Boolean): List<Kind> {
        fun at(code: String, title: String): Int? = listOfNotNull(
            Regex("(^|\\s)" + Regex.escape(code) + "(\\s|$)").find(partsOfSpeech)?.range?.first,
            partsOfSpeech.indexOf(title).takeIf { it >= 0 },
        ).minOrNull()
        val suruAt = if (expression.endsWith("する")) null else if (suru) -1 else at("vs", "takes the aux. verb suru")
        return listOfNotNull(
            suruAt?.let { it to Kind.Suru(noun = true, special = false) },
            at("adj-na", "adjectival nouns or quasi-adjectives (keiyodoshi)")?.let { it to Kind.NaAdjective },
        ).sortedBy { it.first }.map { it.second }
    }

    private sealed class Kind(val label: String) {
        /** [special]: 行く's -って, ある's ない, くださる's -い, 問う's -うて */
        class Godan(val special: Special?) : Kind(if (special == null) "godan verb" else "godan verb, irregular")
        /** [kureru]: くれる, whose imperative is くれ */
        class Ichidan(val kureru: Boolean) : Kind("ichidan verb")
        /** [noun]: the dictionary has the noun (勉強), without する; [special]: 愛する, which goes like 愛す */
        class Suru(val noun: Boolean, val special: Boolean) : Kind(if (special) "する verb, special" else "する verb")
        object Kuru : Kind("irregular verb (来る)")
        object Zuru : Kind("ずる verb")
        /** [ii]: いい and words ending in it, which conjugate as よい */
        class Adjective(val ii: Boolean) : Kind("い-adjective")
        object NaAdjective : Kind("な-adjective")
    }

    private enum class Special { IKU, ARU, ARU_HONORIFIC, U_TE }

    private const val GODAN_ENDINGS = "うくぐすつぬぶむる"

    private fun kind(expression: String, kana: String, rules: Set<String>, partsOfSpeech: String): Kind? {
        // Tags are space-separated; a definition's JSON never has a code on its own between spaces
        val tags = partsOfSpeech.split(' ').toSet()
        fun says(code: String, title: String) = code in tags || title in partsOfSpeech
        fun endsBoth(written: String, spoken: String) = expression.endsWith(written) && kana.endsWith(spoken)
        return when {
            // Jitendex has some 来る compounds without a reading (やって來る)
            "vk" in rules -> Kind.Kuru.takeIf { (kanjiKuru(expression) && (kana.endsWith("くる") || kana == expression)) || endsBoth("くる", "くる") }
            "vz" in rules -> Kind.Zuru.takeIf { endsBoth("ずる", "ずる") }
            "vs" in rules -> {
                val verb = expression.endsWith("する") || expression.endsWith("為る")
                // Classical す verbs (宣す, "vs-c"), which Jitendex gives the rules of する verbs
                val classical = !verb && (says("vs-c", "precursor to the modern suru") || kana.endsWith("す"))
                Kind.Suru(noun = !verb, special = verb && says("vs-s", "suru verb - special class")).takeIf { if (verb) kana.endsWith("する") else !classical }
            }
            "v1" in rules -> Kind.Ichidan(kureru = kana.endsWith("くれる") && (expression.endsWith("くれる") || expression.endsWith("呉れる")))
                .takeIf { expression.endsWith("る") && kana.endsWith("る") }
            "v5" in rules -> {
                if (expression.lastOrNull()?.let { it in GODAN_ENDINGS } != true || kana.last() != expression.last()) return null
                Kind.Godan(
                    when {
                        expression in setOf("ある", "有る", "在る") -> Special.ARU
                        (endsBoth("行く", "いく") || endsBoth("行く", "ゆく") || endsBoth("逝く", "いく") || endsBoth("逝く", "ゆく") || endsBoth("往く", "ゆく") ||
                            (expression == kana && (kana.endsWith("いく") || kana.endsWith("ゆく")) && says("v5k-s", "Iku/Yuku special class"))) -> Special.IKU
                        listOf("いらっしゃる", "おっしゃる", "くださる", "なさる", "ござる").any { kana.endsWith(it) } -> Special.ARU_HONORIFIC
                        kana in setOf("とう", "こう") && expression in setOf("問う", "請う", "乞う", "恋う", "とう", "こう") -> Special.U_TE
                        else -> null
                    },
                )
            }
            // かわいい is an い-adjective of its own; only those the parts of speech say go like いい
            "adj-i" in rules -> Kind.Adjective(ii = endsBoth("いい", "いい") && says("adj-ix", "yoi/ii class")).takeIf { expression.endsWith("い") }
            // No rules: JMdict's parts of speech, as a tag (JMdict for Yomitan) or a definition's (Jitendex's)
            says("adj-ix", "yoi/ii class") && endsBoth("いい", "いい") -> Kind.Adjective(ii = true)
            else -> null
        }
    }

    /**
     * A row's cells (affirmative, negative, polite affirmative, polite negative) for one spelling
     * of the word; [more]: one of the more forms ([Conjugations.more]), made from [group]
     */
    private class Cells(val name: String, vararg cells: List<String>, val more: Boolean = false, val group: String = "") {
        val cells = List(4) { cells.getOrElse(it) { emptyList() } }
    }

    private fun more(group: String, name: String, vararg cells: List<String>) = Cells(name, *cells, more = true, group = group)

    /** The more forms' groups, by what they're made from, in the order the results show them */
    const val TE = "て-form"
    const val STEM = "ます-stem"
    const val TA = "た-form"
    const val NEGATIVE = "Negative"
    const val DICTIONARY = "Dictionary form"
    const val COMMANDS = "Commands"
    const val OTHER = "Other"

    /** What a verb's forms are made from, for one spelling of it */
    private class Verb(
        val dictionary: String,
        /** Before ない: 書か, 食べ, し, こ (ある: nothing, its negative is ない) */
        val nai: String,
        /** Before ます: 書き */
        val masu: String,
        val te: String,
        val ta: String,
        /** Ichidan verbs of their own: 書ける, 書かれる, 書かせる, 書かされる (none for ある) */
        val potential: String?,
        val passive: String?,
        val causative: String?,
        val causativePassive: String?,
        val volitional: String,
        val imperative: String,
        val ba: String,
        /** Before たい: as [masu] but for いらっしゃる's kind (いらっしゃいます, いらっしゃりたい) */
        val tai: String = masu,
        /** Before ずに: as [nai] but for する (せずに) */
        val zu: String = nai,
        /** 食べれる, 来れる: ichidan verbs' and 来る's potential without ら */
        val colloquialPotential: String? = null,
        /** 書かす, 食べさす */
        val shortCausative: String? = null,
        /** ある, which has few of the forms made with others */
        val aru: Boolean = false,
        /** Godan verbs' long causative-passive, besides [causativePassive]'s short one: 書かせられる */
        val causativePassiveLong: String? = null,
        /** The written imperative, where it isn't [imperative]: 食べよ, 勉強せよ */
        val writtenImperative: String? = null,
    )

    /** [transitive]: whether the verb is, for てある; null if the parts of speech don't say */
    private fun rows(kind: Kind, word: String, transitive: Boolean?): List<Cells>? = when (kind) {
        is Kind.Adjective -> adjective(word, kind.ii)
        Kind.NaAdjective -> naAdjective(word)
        else -> verb(kind, word)?.let { verbRows(it, transitive == true) }
    }

    private fun verb(kind: Kind, word: String): Verb? = when (kind) {
        is Kind.Godan -> godan(word, word, kind.special)
        is Kind.Ichidan -> ichidan(word, word.dropLast(1), kind.kureru)
        is Kind.Suru -> {
            val base = if (kind.noun) word else word.dropLast(2)
            if (kind.special) godan(base + "す", word, null)?.let { copyWith(it, ba = base + "すれば") }
            else Verb(
                base + "する", base + "し", base + "し", base + "して", base + "した", base + "できる", base + "される", base + "させる",
                base + "させられる", base + "しよう", base + "しろ", base + "すれば", zu = base + "せ", writtenImperative = base + "せよ",
            )
        }
        Kind.Kuru -> {
            // 来る keeps its kanji, and only its reading changes; くる's kana do
            val (ko, ki, ku) = if (kanjiKuru(word)) word.dropLast(1).let { Triple(it, it, it) }
            else word.dropLast(2).let { Triple(it + "こ", it + "き", it + "く") }
            Verb(
                word, ko, ki, ki + "て", ki + "た", ko + "られる", ko + "られる", ko + "させる", ko + "させられる", ko + "よう", ko + "い", ku + "れば",
                colloquialPotential = ko + "れる",
            )
        }
        // 信ずる goes like 信じる, but for its dictionary form and 信ずれば
        Kind.Zuru -> copyWith(ichidan(word, word.dropLast(2) + "じ", kureru = false), ba = word.dropLast(1) + "れば")
        is Kind.Adjective, Kind.NaAdjective -> null
    }

    private fun kanjiKuru(word: String) = word.endsWith("来る") || word.endsWith("來る")

    private fun copyWith(verb: Verb, ba: String) = Verb(
        verb.dictionary, verb.nai, verb.masu, verb.te, verb.ta, verb.potential, verb.passive, verb.causative, verb.causativePassive,
        verb.volitional, verb.imperative, ba, verb.tai, verb.zu, verb.colloquialPotential, verb.shortCausative, verb.aru, verb.causativePassiveLong,
        verb.writtenImperative,
    )

    private fun ichidan(dictionary: String, stem: String, kureru: Boolean) = Verb(
        dictionary, stem, stem, stem + "て", stem + "た", stem + "られる", stem + "られる", stem + "させる", stem + "させられる",
        stem + "よう", if (kureru) stem else stem + "ろ", stem + "れば", colloquialPotential = stem + "れる", shortCausative = stem + "さす",
        writtenImperative = if (kureru) null else stem + "よ",
    )

    /** [word] a godan verb ([dictionary] is how the dictionary writes it: 愛する for 愛す) */
    private fun godan(word: String, dictionary: String, special: Special?): Verb? {
        val row = GODAN_ENDINGS.indexOf(word.lastOrNull() ?: return null).takeIf { it >= 0 } ?: return null
        val base = word.dropLast(1)
        val a = base + "わかがさたなばまら"[row]
        val i = base + "いきぎしちにびみり"[row]
        val e = base + "えけげせてねべめれ"[row]
        val o = base + "おこごそとのぼもろ"[row]
        val (te, ta) = when {
            special == Special.IKU -> base + "って" to base + "った"
            special == Special.U_TE -> word + "て" to word + "た"
            else -> when (word.last()) {
                'う', 'つ', 'る' -> base + "って" to base + "った"
                'く' -> base + "いて" to base + "いた"
                'ぐ' -> base + "いで" to base + "いだ"
                'す' -> base + "して" to base + "した"
                else -> base + "んで" to base + "んだ"
            }
        }
        val honorific = special == Special.ARU_HONORIFIC
        val aru = special == Special.ARU
        return Verb(
            dictionary, if (aru) "" else a,
            if (honorific) base + "い" else i, te, ta,
            if (aru) null else e + "る", if (aru) null else a + "れる", if (aru) null else a + "せる",
            if (aru) null else if (word.last() == 'す') a + "せられる" else a + "される",
            o + "う", if (honorific) base + "い" else e, e + "ば", i,
            shortCausative = if (aru) null else a + "す", aru = aru,
            causativePassiveLong = if (aru || word.last() == 'す') null else a + "せられる",
        )
    }

    private fun verbRows(v: Verb, transitive: Boolean): List<Cells> {
        fun ichidan(name: String, vararg form: String?): Cells? {
            val forms = form.filterNotNull().ifEmpty { return null }
            val stems = forms.map { it.dropLast(1) }
            return Cells(name, forms, stems.map { it + "ない" }, stems.map { it + "ます" }, stems.map { it + "ません" })
        }
        return listOfNotNull(
            Cells("Present", listOf(v.dictionary), listOf(v.nai + "ない"), listOf(v.masu + "ます"), listOf(v.masu + "ません")),
            Cells("Past", listOf(v.ta), listOf(v.nai + "なかった"), listOf(v.masu + "ました"), listOf(v.masu + "ませんでした")),
            Cells("て-form", listOf(v.te), listOf(v.nai + "ないで", v.nai + "なくて")),
            Cells("Volitional", listOf(v.volitional), emptyList(), listOf(v.masu + "ましょう")),
            Cells("Imperative", listOf(v.imperative), listOf(v.dictionary + "な"), listOf(v.te + "ください"), listOf(v.nai + "ないでください")),
            Cells("ば-conditional", listOf(v.ba), listOf(v.nai + "なければ")),
            Cells("たら-conditional", listOf(v.ta + "ら"), listOf(v.nai + "なかったら")),
            Cells("Want to (たい)", listOf(v.tai + "たい"), listOf(v.tai + "たくない")),
            ichidan("Potential", v.potential),
            ichidan("Passive", v.passive),
            ichidan("Causative", v.causative),
            ichidan("Causative-passive", v.causativePassive, v.causativePassiveLong),
            Cells("ます-stem", listOf(v.masu)),
        ) + if (v.aru) emptyList() else verbMore(v, transitive)
    }

    /**
     * The forms made with a verb's て-form, stems and negative: ている, てしまう, なきゃ…, by what
     * they're made from; てある only for a [transitive] verb (窓が開けてある), which it's for.
     */
    private fun verbMore(v: Verb, transitive: Boolean): List<Cells> {
        // 読んで: 読んじゃう, 読んどく, 読んじゃだめ
        val voiced = v.te.endsWith("で")
        val t = v.te.dropLast(1)
        fun te(plain: String, voicedForm: String) = t + if (voiced) voicedForm else plain
        // する verbs: するべき and すべき
        val suru = v.dictionary.endsWith("する") && v.zu.endsWith("せ")
        return listOfNotNull(
            more(TE, "Progressive (ている)", listOf(v.te + "いる"), listOf(v.te + "いない"), listOf(v.te + "います"), listOf(v.te + "いません")),
            more(TE, "Progressive, casual (てる)", listOf(v.te + "る"), listOf(v.te + "ない")),
            if (transitive) more(TE, "Done and so (てある)", listOf(v.te + "ある"), listOf(v.te + "ない")) else null,
            more(TE, "Completed (てしまう)", listOf(v.te + "しまう", te("ちゃう", "じゃう"), te("ちまう", "じまう"))),
            more(TE, "In advance (ておく)", listOf(v.te + "おく", te("とく", "どく"))),
            more(TE, "Try (てみる)", listOf(v.te + "みる")),
            more(TE, "For someone (てあげる)", listOf(v.te + "あげる")),
            more(TE, "For me (てくれる)", listOf(v.te + "くれる"), listOf(v.te + "くれない")),
            more(TE, "Get it done (てもらう)", listOf(v.te + "もらう")),
            more(TE, "Going on (ていく)", listOf(v.te + "いく")),
            more(TE, "Coming (てくる)", listOf(v.te + "くる")),
            more(TE, "After (てから)", listOf(v.te + "から")),
            more(TE, "Even if (ても)", listOf(v.te + "も"), listOf(v.nai + "なくても")),
            more(TE, "Ask someone to (てほしい)", listOf(v.te + "ほしい"), listOf(v.nai + "ないでほしい")),
            more(TE, "May (てもいい)", listOf(v.te + "もいい", v.te + "もかまわない"), listOf(v.nai + "なくてもいい", v.nai + "なくていい")),
            more(TE, "Mustn't (てはいけない)", listOf(v.te + "はいけない", v.te + "はならない", v.te + "はだめ", te("ちゃだめ", "じゃだめ"))),
            more(TE, "Glad (てよかった)", listOf(v.te + "よかった"), listOf(v.nai + "なくてよかった")),
            more(TE, "Sorry for (てすみません)", listOf(v.te + "すみません")),
            more(STEM, "While (ながら)", listOf(v.tai + "ながら")),
            more(STEM, "About to (そう)", listOf(v.tai + "そう"), listOf(v.nai + "なさそう")),
            more(STEM, "Easy to (やすい)", listOf(v.tai + "やすい")),
            more(STEM, "Hard to (にくい)", listOf(v.tai + "にくい")),
            more(STEM, "Too much (すぎる)", listOf(v.tai + "すぎる")),
            more(STEM, "Wants to, of others (たがる)", listOf(v.tai + "たがる")),
            more(STEM, "Won't at all (はしない)", listOf(v.tai + "はしない", v.tai + "やしない")),
            more(STEM, "Tends to (がち)", listOf(v.tai + "がち")),
            more(STEM, "Way of (方)", listOf(v.tai + "方")),
            more(STEM, "Go to (に行く)", listOf(v.tai + "に行く")),
            more(STEM, "Come to (に来る)", listOf(v.tai + "に来る")),
            more(STEM, "Rude (やがる)", listOf(v.tai + "やがる")),
            more(STEM, "Polite て-form (まして)", listOf(v.masu + "まして")),
            more(STEM, "Polite conditional (ましたら)", listOf(v.masu + "ましたら", v.masu + "ますれば")),
            more(TA, "Listing (たり)", listOf(v.ta + "り"), listOf(v.nai + "なかったり")),
            more(TA, "Just did (たばかり)", listOf(v.ta + "ばかり")),
            more(TA, "Had better (たほうがいい)", listOf(v.ta + "ほうがいい"), listOf(v.nai + "ないほうがいい")),
            more(TA, "How about (たらどう)", listOf(v.ta + "らどう", v.te + "はどう")),
            more(TA, "Have done (たことがある)", listOf(v.ta + "ことがある"), listOf(v.ta + "ことがない")),
            more(NEGATIVE, "Must (なければならない)", listOf(
                v.nai + "なければならない", v.nai + "なければいけない", v.nai + "なくてはならない", v.nai + "なくてはいけない", v.nai + "なきゃ", v.nai + "なくちゃ",
            )),
            more(NEGATIVE, "Without (ずに)", listOf(v.zu + "ずに")),
            more(NEGATIVE, "Negative, classical (ず・ぬ)", listOf(v.zu + "ず", v.zu + "ぬ")),
            more(NEGATIVE, "Negative, casual (ん)", listOf(v.zu + "ん")),
            more(NEGATIVE, "Probably not (なかろう)", listOf(v.nai + "なかろう")),
            more(DICTIONARY, "Nominalized (の・こと)", listOf(v.dictionary + "の", v.dictionary + "こと"), listOf(v.nai + "ないの", v.nai + "ないこと")),
            more(DICTIONARY, "When (と)", listOf(v.dictionary + "と"), listOf(v.nai + "ないと")),
            more(DICTIONARY, "If it's so (なら)", listOf(v.dictionary + "なら"), listOf(v.nai + "ないなら")),
            more(DICTIONARY, "Because (から)", listOf(v.dictionary + "から", v.dictionary + "ので"), listOf(v.nai + "ないから", v.nai + "ないので")),
            more(DICTIONARY, "I hear (そうだ)", listOf(v.dictionary + "そうだ"), listOf(v.nai + "ないそうだ")),
            more(DICTIONARY, "Seems like (みたい)", listOf(v.dictionary + "みたい"), listOf(v.nai + "ないみたい")),
            more(DICTIONARY, "Apparently (らしい)", listOf(v.dictionary + "らしい"), listOf(v.nai + "ないらしい")),
            more(DICTIONARY, "Can (ことができる)", listOf(v.dictionary + "ことができる")),
            more(DICTIONARY, "Sometimes (ことがある)", listOf(v.dictionary + "ことがある"), listOf(v.nai + "ないことがある")),
            more(DICTIONARY, "Decide to (ことにする)", listOf(v.dictionary + "ことにする")),
            more(DICTIONARY, "It's decided (ことになる)", listOf(v.dictionary + "ことになる")),
            more(DICTIONARY, "Before (前に)", listOf(v.dictionary + "前に")),
            more(DICTIONARY, "Should (べき)", listOfNotNull(v.dictionary + "べき", if (suru) v.dictionary.dropLast(2) + "すべき" else null)),
            more(DICTIONARY, "Won't (まい)", listOf(v.dictionary + "まい")),
            more(DICTIONARY, "As soon as (が早いか)", listOf(v.dictionary + "が早いか")),
            more(DICTIONARY, "Without meaning to (ともなく)", listOf(v.dictionary + "ともなく")),
            more(COMMANDS, "Command, polite (なさい)", listOf(v.tai + "なさい")),
            more(COMMANDS, "Command, casual (な)", listOf(v.tai + "な")),
            v.writtenImperative?.let { more(COMMANDS, "Command, written (よ)", listOf(it)) },
            more(OTHER, "Should have (ばよかった)", listOf(v.ba + "よかった"), listOf(v.nai + "なければよかった")),
            v.colloquialPotential?.let { more(OTHER, "Potential, casual (ら抜き)", listOf(it), listOf(it.dropLast(1) + "ない")) },
            v.shortCausative?.let { more(OTHER, "Causative, short", listOf(it)) },
        )
    }

    private fun adjective(word: String, ii: Boolean): List<Cells>? {
        if (!word.endsWith("い")) return null
        val stem = if (ii) word.dropLast(2) + "よ" else word.dropLast(1)
        // よさそう, なさそう: the stem is one kana
        val sou = if (ii || word in setOf("よい", "良い", "好い", "ない", "無い")) stem + "さそう" else stem + "そう"
        return listOf(
            Cells("Present", listOf(word), listOf(stem + "くない"), listOf(word + "です"), listOf(stem + "くないです")),
            Cells("Past", listOf(stem + "かった"), listOf(stem + "くなかった"), listOf(stem + "かったです"), listOf(stem + "くなかったです")),
            Cells("て-form", listOf(stem + "くて"), listOf(stem + "くなくて")),
            Cells("Adverb", listOf(stem + "く")),
            Cells("ば-conditional", listOf(stem + "ければ"), listOf(stem + "くなければ")),
            Cells("たら-conditional", listOf(stem + "かったら"), listOf(stem + "くなかったら")),
            Cells("Seems (そう)", listOf(sou), listOf(stem + "くなさそう")),
            Cells("Noun (さ)", listOf(stem + "さ")),
            more("", "Too (すぎる)", listOf(stem + "すぎる")),
            more("", "Become (なる)", listOf(stem + "くなる")),
            more("", "Make (する)", listOf(stem + "くする")),
            more("", "Even if (ても)", listOf(stem + "くても")),
        )
    }

    /** A な-adjective's forms: the word itself with だ, です, な, に… after it */
    private fun naAdjective(word: String): List<Cells> = listOf(
        Cells("Present", listOf(word + "だ"), listOf(word + "じゃない", word + "ではない"), listOf(word + "です"), listOf(word + "じゃありません", word + "ではありません")),
        Cells("Past", listOf(word + "だった"), listOf(word + "じゃなかった"), listOf(word + "でした"), listOf(word + "じゃありませんでした")),
        Cells("て-form", listOf(word + "で"), listOf(word + "じゃなくて")),
        Cells("Before a noun", listOf(word + "な")),
        Cells("Adverb", listOf(word + "に")),
        Cells("ば-conditional", listOf(word + "なら"), listOf(word + "じゃなければ")),
        Cells("たら-conditional", listOf(word + "だったら"), listOf(word + "じゃなかったら")),
        Cells("Seems (そう)", listOf(word + "そう"), listOf(word + "じゃなさそう")),
        more("", "Too (すぎる)", listOf(word + "すぎる")),
        more("", "Become (なる)", listOf(word + "になる")),
        more("", "Make (する)", listOf(word + "にする")),
        more("", "Even if (でも)", listOf(word + "でも")),
    )

    /**
     * A verb's honorific and humble forms (尊敬語, 謙譲語): those of its own (食べる: 召し上がる,
     * いただく) for the verbs that have them ([KEIGO]), else する verbs' 〜なさる and 〜いたす, else
     * the regular お〜になる and お〜する, the humble one only for a [transitive] verb (or one whose
     * parts of speech don't say). None for what happens rather than what people do: the
     * intransitive verb of a pair (壊れる, 開く, 始まる; [VerbPairs]), but for those people do
     * ([DONE_BY_PEOPLE]: 帰る, 乗る). None either for verbs whose ます-stem is one kana (見る, 寝る
     * have their own, お見になる isn't said), nor for ずる verbs, 愛する's kind or honorific verbs.
     */
    private fun keigo(kind: Kind, expression: String, kana: String, transitive: Boolean?): List<Conjugations.Row> {
        fun row(name: String, forms: List<Conjugations.Form>, guessed: Boolean) =
            Conjugations.Row(name, forms, emptyList(), forms.map { Conjugations.Form(polite(it.text), polite(it.kana)) }, emptyList(), DESCRIPTIONS[name].orEmpty(), guessed)
        fun rows(honorific: List<Conjugations.Form>, humble: List<Conjugations.Form>, guessed: Boolean = false) =
            listOfNotNull(row("Honorific", honorific, guessed).takeIf { honorific.isNotEmpty() }, row("Humble", humble, guessed).takeIf { humble.isNotEmpty() })
        KEIGO.firstOrNull { expression in it.spellings && it.kind(kind) }?.let { return rows(it.honorific, it.humble) }
        return when (kind) {
            is Kind.Suru -> {
                if (kind.special) return emptyList()
                val (w, k) = (if (kind.noun) expression else expression.dropLast(2)) to (if (kind.noun) kana else kana.dropLast(2))
                rows(listOf(Conjugations.Form(w + "なさる", k + "なさる")), listOf(Conjugations.Form(w + "いたす", k + "いたす")))
            }
            is Kind.Godan, is Kind.Ichidan -> {
                if (kind is Kind.Godan && kind.special == Special.ARU_HONORIFIC) return emptyList()
                val w = verb(kind, expression)?.tai ?: return emptyList()
                val k = verb(kind, kana)?.tai ?: return emptyList()
                if (k.length < 2) return emptyList()
                if (expression !in DONE_BY_PEOPLE && VerbPairs.of(expression, kana).any { it.transitive }) return emptyList()
                val humble = if (transitive == false) emptyList() else listOf(Conjugations.Form("お" + w + "する", "お" + k + "する"))
                // The regular forms: a guess, as not every verb has them
                rows(listOf(Conjugations.Form("お" + w + "になる", "お" + k + "になる")), humble, guessed = true)
            }
            else -> emptyList()
        }
    }

    /** Intransitive verbs of pairs that people do, which have お〜になる: お帰りになる, お乗りになる */
    private val DONE_BY_PEOPLE = setOf(
        "帰る", "乗る", "入る", "戻る", "降りる", "起きる", "渡る", "通る", "集まる", "並ぶ", "進む", "移る", "上がる", "下がる", "残る", "回る",
        "動く", "立つ", "座る", "休む", "泊まる", "止まる", "逃げる", "隠れる", "向かう", "揃う", "続く",
    )

    /** A keigo verb's polite form: 召し上がります, いらっしゃいます, ご存じです, 拝見します */
    private fun polite(word: String): String = when {
        word.endsWith("だ") -> word.dropLast(1) + "です"
        word.endsWith("する") -> word.dropLast(2) + "します"
        listOf("いらっしゃる", "おっしゃる", "くださる", "なさる", "ござる").any { word.endsWith(it) } -> word.dropLast(1) + "います"
        word in ICHIDAN_KEIGO || ICHIDAN_KEIGO.any { word.endsWith(it) } -> word.dropLast(1) + "ます"
        else -> godan(word, word, null)?.masu?.plus("ます") ?: word
    }

    /** The ichidan verbs among [KEIGO]'s: the others are godan verbs or する */
    private val ICHIDAN_KEIGO = setOf("見える", "みえる", "申し上げる", "もうしあげる", "存じる", "ぞんじる", "存じ上げる", "ぞんじあげる", "差し上げる", "さしあげる", "お目にかける", "おめにかける", "ご覧に入れる", "ごらんにいれる")

    /** Verbs with honorific or humble words of their own, by how they're written; [kind]: the kind they must be (いる "to be", not 要る) */
    private class Keigo(val spellings: Set<String>, honorific: String, humble: String, val kind: (Kind) -> Boolean = { true }) {
        val honorific = forms(honorific)
        val humble = forms(humble)

        // "召し上がる めしあがる, いただく いただく"
        private fun forms(list: String) = list.split(", ").filter { it.isNotEmpty() }.map { it.split(' ').let { (w, k) -> Conjugations.Form(w, k) } }
    }

    private val KEIGO = listOf(
        Keigo(setOf("食べる", "喰べる", "たべる", "飲む", "呑む", "のむ"), "召し上がる めしあがる", "いただく いただく"),
        Keigo(setOf("いる", "居る"), "いらっしゃる いらっしゃる, おいでになる おいでになる", "おる おる") { it is Kind.Ichidan },
        Keigo(setOf("行く", "往く", "いく", "ゆく"), "いらっしゃる いらっしゃる, おいでになる おいでになる", "参る まいる, 伺う うかがう"),
        Keigo(setOf("来る", "來る", "くる"), "いらっしゃる いらっしゃる, おいでになる おいでになる, 見える みえる", "参る まいる") { it == Kind.Kuru },
        Keigo(setOf("する", "為る"), "なさる なさる", "いたす いたす") { it is Kind.Suru },
        Keigo(setOf("言う", "云う", "いう"), "おっしゃる おっしゃる", "申す もうす, 申し上げる もうしあげる"),
        Keigo(setOf("見る", "観る", "視る", "みる"), "ご覧になる ごらんになる", "拝見する はいけんする") { it is Kind.Ichidan },
        Keigo(setOf("知る", "しる"), "ご存じだ ごぞんじだ", "存じる ぞんじる, 存じ上げる ぞんじあげる"),
        Keigo(setOf("寝る", "ねる"), "お休みになる おやすみになる", "") { it is Kind.Ichidan },
        Keigo(setOf("着る", "きる"), "お召しになる おめしになる", "") { it is Kind.Ichidan },
        Keigo(setOf("くれる", "呉れる"), "くださる くださる", ""),
        Keigo(setOf("もらう", "貰う"), "", "いただく いただく"),
        Keigo(setOf("会う", "逢う"), "お会いになる おあいになる", "お目にかかる おめにかかる"),
        Keigo(setOf("聞く", "聴く", "訊く"), "お聞きになる おききになる", "伺う うかがう, 拝聴する はいちょうする"),
        Keigo(setOf("訪ねる", "訪れる"), "お訪ねになる おたずねになる", "伺う うかがう"),
        Keigo(setOf("思う", "想う", "おもう"), "お思いになる おおもいになる", "存じる ぞんじる"),
        Keigo(setOf("ある", "有る", "在る"), "おありになる おありになる", "ござる ござる"),
        Keigo(setOf("分かる", "判る", "解る", "わかる"), "お分かりになる おわかりになる", "かしこまる かしこまる, 承知する しょうちする"),
        Keigo(setOf("死ぬ"), "お亡くなりになる おなくなりになる", ""),
        Keigo(setOf("読む"), "お読みになる およみになる", "拝読する はいどくする"),
        Keigo(setOf("見せる"), "お見せになる おみせになる", "お目にかける おめにかける, ご覧に入れる ごらんにいれる"),
        Keigo(setOf("借りる"), "お借りになる おかりになる", "拝借する はいしゃくする"),
    )

    /** What each row's form is for, shown when its name is tapped */
    private val DESCRIPTIONS = mapOf(
        "Present" to "The plain form, for now, habits and the future: 毎日食べる \"I eat every day\", 明日行く \"I'll go tomorrow\". Under it the polite form (ます, です).",
        "Past" to "Something that happened or was so: 食べた \"ate\", 高かった \"was expensive\".",
        "て-form" to "Joins it to what comes next (食べて寝る \"eat and sleep\") and is the base of ている, てください, てもいい… The negative ないで is \"without doing\" or \"please don't\"; なくて is \"not, and so\".",
        "Volitional" to "\"Let's\" or \"I'll\": 食べよう \"let's eat\"; with と思う, \"I'm thinking of doing\". Polite: ましょう.",
        "Imperative" to "A blunt order (食べろ \"eat!\"), and な for \"don't!\". Mostly in manga, signs and from superiors; under it てください, the polite request.",
        "ば-conditional" to "\"If\", as a condition for what follows: 食べれば分かる \"if you eat it you'll see\". なければ: \"if not\"; なければならない is \"must\".",
        "たら-conditional" to "\"If\" or \"when\", the commonest in speech, also \"once it's done\": 食べたら行こう \"let's go once we've eaten\".",
        "Want to (たい)" to "\"I want to\" (食べたい). It goes like an い-adjective (食べたくない, 食べたかった). For others' wishes Japanese uses たがる.",
        "Potential" to "\"Can\": 食べられる \"can eat\". It's an ichidan verb itself; what can be done takes が: 寿司が食べられる. For ichidan verbs it looks like the passive.",
        "Passive" to "Something is done to the subject (ケーキが食べられた \"the cake was eaten\"), often unwelcome (雨に降られた \"I got rained on\"). Also a polite way to speak of a superior's actions.",
        "Causative" to "\"Make\" or \"let\" someone do: 子供に野菜を食べさせる \"make the child eat vegetables\". With てください: \"let me\".",
        "Causative-passive" to "\"Be made to\", against one's will: 野菜を食べさせられた \"I was made to eat vegetables\".",
        "ます-stem" to "The base of ます, たい, ながら, そう, やすい… and of compound verbs (食べ始める). Some are nouns as they are (休み, 話).",
        "Honorific" to "Respectful (尊敬語), for what someone you look up to does: お客様が召し上がる. The regular form is お〜になる; some verbs have words of their own. Under it the polite form.",
        "Humble" to "Humble (謙譲語), for what you do for or toward someone you look up to: 私が伺います. The regular form is お〜する; some verbs have words of their own. Under it the polite form.",
        "Adverb" to "Says how something is done: 高く飛ぶ \"fly high\", 静かに話す \"speak quietly\". Also with なる and する: 高くなる \"get expensive\".",
        "Seems (そう)" to "\"Looks like\", from how it seems: 美味しそう \"looks tasty\". いい and ない are よさそう and なさそう.",
        "Noun (さ)" to "The noun of the quality: 高さ \"height\", 寒さ \"the cold\".",
        "Before a noun" to "な joins a な-adjective to a noun: 静かな部屋 \"a quiet room\". い-adjectives go before nouns as they are.",
        "Progressive (ている)" to "Doing it now (食べている \"is eating\"), or a state that's resulted (結婚している \"is married\", 来ている \"has come\").",
        "Progressive, casual (てる)" to "ている in speech, without い: 食べてる, 何してるの.",
        "Completed (てしまう)" to "Done completely, or done to one's regret: 食べてしまった \"ate it all\" or \"ate it, oops\". ちゃう (じゃう) in speech, ちまう (じまう) rougher.",
        "In advance (ておく)" to "Done for later, or left as it is: ビールを冷やしておく \"chill the beer (for later)\". とく (どく) in speech.",
        "Try (てみる)" to "Do to see how it is: 食べてみる \"try eating it\".",
        "After (てから)" to "\"After doing\": 食べてから寝る \"sleep after eating\".",
        "Ask someone to (てほしい)" to "\"I want you (someone) to\": 来てほしい \"I want you to come\"; ないでほしい, \"I don't want you to\".",
        "May (てもいい)" to "\"May\", \"it's all right to\": 食べてもいい？ \"can I eat it?\"; てもかまわない is more formal. なくてもいい (なくていい): \"don't have to\".",
        "Mustn't (てはいけない)" to "\"Must not\": 食べてはいけない. てはならない is firmer, for rules; てはだめ and ちゃだめ (じゃだめ) in speech.",
        "Must (なければならない)" to "\"Must\", \"have to\": 行かなければならない. ならない for duties from outside (rules), いけない for what one feels one must; なくては is a little more casual. なきゃ and なくちゃ in speech, the rest left unsaid.",
        "Without (ずに)" to "\"Without doing\", more written than ないで: 何も食べずに寝た \"went to bed without eating anything\". する: せずに.",
        "While (ながら)" to "Doing two things at once, by the same person: 音楽を聴きながら勉強する \"study while listening to music\".",
        "Listing (たり)" to "Some things among others: 食べたり飲んだりする \"eat and drink and so on\".",
        "About to (そう)" to "\"Looks like it will\": 雨が降りそう \"looks like rain\". Not the そう of hearsay, which comes after the plain form (降るそう \"I hear it will\").",
        "Easy to (やすい)" to "\"Easy to\": 読みやすい \"easy to read\". Goes like an い-adjective.",
        "Hard to (にくい)" to "\"Hard to\": 読みにくい \"hard to read\". Goes like an い-adjective.",
        "Too much (すぎる)" to "\"Too much\": 食べすぎる \"overeat\". An ichidan verb itself (食べすぎた).",
        "Wants to, of others (たがる)" to "Someone else wants to, as it shows: 子供が外に出たがる \"the child wants to go out\". A godan verb itself.",
        "Won't (まい)" to "Written: \"won't\" or \"surely won't\": 二度と行くまい \"I'll never go again\".",
        "Potential, casual (ら抜き)" to "The potential without ら (食べれる, 来れる), common in speech, frowned on in writing.",
        "Causative, short" to "A shorter causative, in speech: 書かす, 食べさす. It's a godan verb itself.",
        "Too (すぎる)" to "\"Too\": 高すぎる \"too expensive\", 静かすぎる. An ichidan verb itself. いい: よすぎる.",
        "Become (なる)" to "\"Become\", \"get\": 高くなる \"get expensive\", 静かになる \"get quiet\".",
        "Make (する)" to "\"Make it so\": 部屋を暖かくする \"warm the room\", 静かにする \"be quiet\".",
        "Even if (ても)" to "\"Even if\", \"however\": 雨が降っても行く \"I'll go even if it rains\", 高くても買う \"buy it even if it's expensive\".",
        "Done and so (てある)" to "Done by someone, and left that way, for a transitive verb: 窓が開けてある \"the window has been opened (and is open)\". What was done takes が.",
        "For someone (てあげる)" to "Doing it for someone else: 友達に本を読んであげる \"read a book to a friend\". Polite: てさしあげる; to those below: てやる.",
        "For me (てくれる)" to "Someone does it for me or us: 母が作ってくれた \"Mom made it for me\". With ない as a request: 手伝ってくれない？ \"won't you help me?\". Polite: てくださる.",
        "Get it done (てもらう)" to "Having someone do it, or getting it done for one: 友達に手伝ってもらった \"I got a friend to help me\". Polite: ていただく.",
        "Going on (ていく)" to "Going away while doing it, or going on from now: 持っていく \"take it along\", 増えていく \"keep increasing\". Also ってく in speech.",
        "Coming (てくる)" to "Coming here while doing it, or doing it and coming back, or up to now: 持ってくる \"bring it\", 買ってくる \"go and buy it\", 寒くなってきた \"it's got cold\".",
        "Just did (たばかり)" to "\"Just did\": 来たばかり \"has just come\".",
        "Had better (たほうがいい)" to "\"You'd better\": 休んだほうがいい \"you'd better rest\". ないほうがいい: \"you'd better not\".",
        "Negative, classical (ず・ぬ)" to "The written negative: 食べず \"without eating\", 知らぬ \"not knowing\". Common in set phrases (思わず, 知らぬ間に). する: せず, せぬ.",
        "Negative, casual (ん)" to "ない in speech, rougher and often older-sounding or western Japanese: 分からん \"don't get it\", 知らん. する: せん.",
        "Probably not (なかろう)" to "Written: \"probably not\", \"surely not\": そう簡単ではなかろう \"it's surely not that easy\".",
        "Can (ことができる)" to "\"Can\", \"be able to\", more formal than the potential: 泳ぐことができる.",
        "Decide to (ことにする)" to "\"Decide to\": 行くことにした \"I've decided to go\".",
        "It's decided (ことになる)" to "\"It's been decided that\", \"it turns out that\", by others or circumstances: 転勤することになった \"I'm being transferred\".",
        "Before (前に)" to "\"Before doing\", always with the dictionary form, even for the past: 寝る前に歯を磨いた.",
        "Should (べき)" to "\"Should\", \"ought to\": 行くべきだ. する: するべき or すべき.",
        "Command, polite (なさい)" to "A firm but polite order, from parents or teachers: 早く寝なさい \"go to bed now\"; also in exam instructions.",
        "Command, written (よ)" to "The written imperative of ichidan verbs and する: 答えよ \"answer\", 注意せよ \"take care\" (exam questions, signs, old texts).",
        "Glad (てよかった)" to "\"I'm glad\", \"it's good that\": 来てよかった \"I'm glad I came\". なくてよかった: \"glad I didn't\" or \"glad it didn't\".",
        "Sorry for (てすみません)" to "Apologising for having done it: 遅れてすみません \"sorry I'm late\". Politer: て申し訳ありません.",
        "Won't at all (はしない)" to "A strong \"won't\", \"doesn't at all\": 誰も信じはしない \"no one will believe it\". やしない in speech.",
        "Tends to (がち)" to "\"Tends to\", \"prone to\", mostly of something unwelcome: 忘れがち \"forgetful\", 遅れがちだ. Goes like a な-adjective.",
        "Way of (方)" to "\"The way of doing\", a noun: 食べ方 \"how to eat\", 書き方 \"how to write\". Its object takes の: 漢字の書き方. する nouns: 勉強の仕方.",
        "Go to (に行く)" to "Going somewhere to do it: 昼ご飯を食べに行く \"go (out) to eat lunch\".",
        "Come to (に来る)" to "Coming here to do it: 遊びに来る \"come over (to hang out)\".",
        "Rude (やがる)" to "Scorn for what someone does, very rude: 笑いやがって \"(the nerve,) laughing at me\". Mostly in manga, from villains and toughs.",
        "Polite て-form (まして)" to "The て-form in polite speech, mostly in set phrases and formal talk: 初めまして, 遅れまして申し訳ありません.",
        "Polite conditional (ましたら)" to "たら and ば in very polite speech, as from shop staff: ご不明な点がございましたら \"should you have any questions\". ますれば is old-fashioned.",
        "How about (たらどう)" to "A suggestion, \"why don't you\": 休んだらどう？ \"why don't you rest?\". ては(どう) is more formal, and often the どう is left unsaid.",
        "Have done (たことがある)" to "\"Have done it before\", by experience: 日本に行ったことがある \"I've been to Japan\". たことがない: \"have never\".",
        "Nominalized (の・こと)" to "Makes the verb a noun, \"doing\": 食べるのが好き \"I like eating\", 趣味は読むことです. の for what's seen, heard or felt, こと for abstract facts and in set phrases.",
        "When (と)" to "\"When\", \"whenever\", for what always or naturally follows: 春になると暖かくなる \"it gets warm when spring comes\". ないと: \"if not\", also \"I have to\" with the rest unsaid (行かないと).",
        "If it's so (なら)" to "\"If (that's the case)\", taking up what was said or a plan: 行くならお土産を買ってきて \"if you're going, bring me something back\".",
        "Because (から)" to "\"Because\", the reason first: 雨が降るから行かない \"it's going to rain, so I won't go\". ので is softer and more polite, for reasons as facts.",
        "I hear (そうだ)" to "Hearsay, \"I hear that\": 雨が降るそうだ \"I hear it'll rain\". After the plain form, unlike the そう of \"looks like\" (降りそう).",
        "Seems like (みたい)" to "\"Seems\", \"looks like\", from what one sees or hears, in speech: 雨が降るみたい. ようだ is the more formal one.",
        "Apparently (らしい)" to "\"Apparently\", from what one's heard or gathered: 彼は来ないらしい \"apparently he isn't coming\".",
        "Sometimes (ことがある)" to "\"Sometimes\", \"there are times when\": 朝ご飯を食べないことがある \"sometimes I skip breakfast\". After the past (たことがある) it's \"have done\".",
        "As soon as (が早いか)" to "Written: \"no sooner than\", \"the moment\": ベルが鳴るが早いか教室を飛び出した \"no sooner did the bell ring than he dashed out\".",
        "Without meaning to (ともなく)" to "Written: doing it idly, without meaning to: 見るともなく窓の外を見ていた \"was gazing out the window absently\".",
        "Command, casual (な)" to "Short for なさい, friendly, from parents or older people: 早く食べな \"eat up\". Not the な after the dictionary form, which is \"don't\" (食べるな).",
        "Should have (ばよかった)" to "Regret, \"I should have\": もっと勉強すればよかった \"I should have studied more\". なければよかった: \"I shouldn't have\".",
        "Even if (でも)" to "\"Even if\": 下手でもいい \"it's fine even if you're bad at it\".",
    )
}
