package io.github.kvth.hiroi.japanese

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ConjugatorTest {
    private fun table(expression: String, reading: String, rules: String, partsOfSpeech: String = "", suru: Boolean = false) =
        Conjugator.conjugate(expression, reading, listOf(rules), listOf(partsOfSpeech), suru).single()

    /** Each row's cells as text: "Past: 書いた | 書かなかった | 書きました | 書きませんでした" */
    private fun Conjugations.lines() = rows.map { row ->
        row.name + ": " + listOf(row.affirmative, row.negative, row.politeAffirmative, row.politeNegative)
            .joinToString(" | ") { cell -> cell.joinToString("・") { it.text } }.trimEnd(' ', '|')
    }

    private fun assertNone(tables: List<Conjugations>) = assertEquals(emptyList<Conjugations>(), tables)

    private fun Conjugations.row(name: String) = lines().first { it.startsWith("$name: ") }.removePrefix("$name: ")

    @Test
    fun conjugatesAGodanVerb() {
        val kaku = table("書く", "かく", "v5")
        assertEquals("godan verb", kaku.kind)
        assertEquals(
            listOf(
                "Present: 書く | 書かない | 書きます | 書きません",
                "Past: 書いた | 書かなかった | 書きました | 書きませんでした",
                "て-form: 書いて | 書かないで・書かなくて",
                "Volitional: 書こう |  | 書きましょう",
                "Imperative: 書け | 書くな | 書いてください | 書かないでください",
                "ば-conditional: 書けば | 書かなければ",
                "たら-conditional: 書いたら | 書かなかったら",
                "Want to (たい): 書きたい | 書きたくない",
                "Potential: 書ける | 書けない | 書けます | 書けません",
                "Passive: 書かれる | 書かれない | 書かれます | 書かれません",
                "Causative: 書かせる | 書かせない | 書かせます | 書かせません",
                "Causative-passive: 書かされる・書かせられる | 書かされない・書かせられない | 書かされます・書かせられます | 書かされません・書かせられません",
                "Honorific: お書きになる |  | お書きになります",
                "Humble: お書きする |  | お書きします",
                "ます-stem: 書き",
            ),
            kaku.lines(),
        )
        // Each form in kana too
        assertEquals(listOf("かいた"), kaku.rows[1].affirmative.map { it.kana })
    }

    @Test
    fun conjugatesEachGodanEnding() {
        val past = mapOf(
            "買う" to "買った", "泳ぐ" to "泳いだ", "話す" to "話した", "待つ" to "待った", "死ぬ" to "死んだ",
            "遊ぶ" to "遊んだ", "読む" to "読んだ", "帰る" to "帰った",
        )
        for ((verb, ta) in past) assertEquals(verb, ta, table(verb, verb, "v5").row("Past").substringBefore(" |"))
        assertEquals("買わない", table("買う", "かう", "v5").row("Present").split(" | ")[1])
        // す verbs: 話させられる, not 話さされる
        assertEquals("話させられる", table("話す", "はなす", "v5").row("Causative-passive").substringBefore(" |"))
    }

    @Test
    fun conjugatesAnIchidanVerb() {
        val taberu = table("食べる", "たべる", "v1")
        assertEquals("ichidan verb", taberu.kind)
        assertEquals("食べた | 食べなかった | 食べました | 食べませんでした", taberu.row("Past"))
        assertEquals("食べろ | 食べるな | 食べてください | 食べないでください", taberu.row("Imperative"))
        assertEquals("食べられる | 食べられない | 食べられます | 食べられません", taberu.row("Potential"))
        assertEquals("食べさせられる | 食べさせられない | 食べさせられます | 食べさせられません", taberu.row("Causative-passive"))
        assertEquals("くれ | くれるな | くれてください | くれないでください", table("くれる", "くれる", "v1").row("Imperative"))
    }

    @Test
    fun conjugatesTheIrregularVerbs() {
        assertEquals("行った | 行かなかった | 行きました | 行きませんでした", table("行く", "いく", "v5").row("Past"))
        assertEquals("行って | 行かないで・行かなくて", table("行く", "ゆく", "v5").row("て-form"))
        assertEquals("godan verb, irregular", table("行く", "いく", "v5").kind)
        // 引く isn't 行く
        assertEquals("引いた", table("引く", "ひく", "v5").row("Past").substringBefore(" |"))
        val aru = table("ある", "ある", "v5")
        assertEquals("ある | ない | あります | ありません", aru.row("Present"))
        assertEquals("あった | なかった | ありました | ありませんでした", aru.row("Past"))
        assertTrue(aru.lines().none { it.startsWith("Potential") || it.startsWith("Passive") })
        assertEquals("ください | くださるな | くださってください | くださらないでください", table("くださる", "くださる", "v5").row("Imperative"))
        assertEquals("いらっしゃる | いらっしゃらない | いらっしゃいます | いらっしゃいません", table("いらっしゃる", "いらっしゃる", "v5").row("Present"))
        assertEquals("いらっしゃりたい | いらっしゃりたくない", table("いらっしゃる", "いらっしゃる", "v5").row("Want to (たい)"))
        assertEquals("問うた | 問わなかった | 問いました | 問いませんでした", table("問う", "とう", "v5").row("Past"))

        val kuru = table("来る", "くる", "vk")
        assertEquals("来る | 来ない | 来ます | 来ません", kuru.row("Present"))
        assertEquals(listOf("くる", "こない", "きます", "きません"), kuru.rows[0].forms.map { it.kana })
        assertEquals("来い | 来るな | 来てください | 来ないでください", kuru.row("Imperative"))
        assertEquals("くれば | こなければ", table("くる", "くる", "vk").row("ば-conditional"))
        // 来る read きたる is a godan verb
        assertEquals("来った", table("来る", "きたる", "v5").row("Past").substringBefore(" |"))

        assertEquals("信じた | 信じなかった | 信じました | 信じませんでした", table("信ずる", "しんずる", "vz").row("Past"))
        assertEquals("信ずれば | 信じなければ", table("信ずる", "しんずる", "vz").row("ば-conditional"))
    }

    @Test
    fun conjugatesSuruVerbsAndNouns() {
        val suru = table("する", "する", "vs")
        assertEquals("する | しない | します | しません", suru.row("Present"))
        assertEquals("できる | できない | できます | できません", suru.row("Potential"))
        assertEquals("しろ | するな | してください | しないでください", suru.row("Imperative"))
        // The noun, by Jitendex's part of speech, JMdict's tag, or because it was found as 勉強した
        for (benkyou in listOf(
            table("勉強", "べんきょう", "", "noun or participle which takes the aux. verb suru"),
            table("勉強", "べんきょう", "", "n vs vt"),
            table("勉強", "べんきょう", "", suru = true),
        )) {
            assertEquals("する verb", benkyou.kind)
            assertEquals("勉強する | 勉強しない | 勉強します | 勉強しません", benkyou.row("Present"))
            assertEquals("勉強できる | 勉強できない | 勉強できます | 勉強できません", benkyou.row("Potential"))
        }
        // 愛する goes like 愛す
        val aisuru = table("愛する", "あいする", "vs", "suru verb - special class")
        assertEquals("する verb, special", aisuru.kind)
        assertEquals("愛する | 愛さない | 愛します | 愛しません", aisuru.row("Present"))
        assertEquals("愛せる | 愛せない | 愛せます | 愛せません", aisuru.row("Potential"))
        assertEquals("愛すれば | 愛さなければ", aisuru.row("ば-conditional"))
    }

    @Test
    fun conjugatesIAdjectives() {
        val takai = table("高い", "たかい", "adj-i")
        assertEquals("い-adjective", takai.kind)
        assertEquals(
            listOf(
                "Present: 高い | 高くない | 高いです | 高くないです",
                "Past: 高かった | 高くなかった | 高かったです | 高くなかったです",
                "て-form: 高くて | 高くなくて",
                "Adverb: 高く",
                "ば-conditional: 高ければ | 高くなければ",
                "たら-conditional: 高かったら | 高くなかったら",
                "Seems (そう): 高そう | 高くなさそう",
                "Noun (さ): 高さ",
            ),
            takai.lines(),
        )
        // いい goes like よい; Jitendex gives it no rules, only its part of speech
        val kakkoii = table("格好いい", "かっこいい", "", "adjective (keiyoushi) - yoi/ii class")
        assertEquals("格好いい | 格好よくない | 格好いいです | 格好よくないです", kakkoii.row("Present"))
        assertEquals("格好よさそう", kakkoii.row("Seems (そう)").substringBefore(" |"))
        assertEquals("良かった | 良くなかった | 良かったです | 良くなかったです", table("良い", "よい", "adj-i").row("Past"))
        // かわいい isn't いい
        assertEquals("かわいくない", table("かわいい", "かわいい", "adj-i").row("Present").split(" | ")[1])
    }

    @Test
    fun conjugatesNaAdjectives() {
        // Jitendex's part of speech, or JMdict's tag
        for (shizuka in listOf(table("静か", "しずか", "", "adjectival nouns or quasi-adjectives (keiyodoshi)"), table("静か", "しずか", "", "adj-na"))) {
            assertEquals("な-adjective", shizuka.kind)
            assertEquals(
                listOf(
                    "Present: 静かだ | 静かじゃない・静かではない | 静かです | 静かじゃありません・静かではありません",
                    "Past: 静かだった | 静かじゃなかった | 静かでした | 静かじゃありませんでした",
                    "て-form: 静かで | 静かじゃなくて",
                    "Before a noun: 静かな",
                    "Adverb: 静かに",
                    "ば-conditional: 静かなら | 静かじゃなければ",
                    "たら-conditional: 静かだったら | 静かじゃなかったら",
                    "Seems (そう): 静かそう | 静かじゃなさそう",
                ),
                shizuka.lines(),
            )
            assertEquals(listOf("しずかだった"), shizuka.rows[1].affirmative.map { it.kana })
        }
    }

    @Test
    fun aNounThatsBothASuruVerbAndANaAdjectiveHasBothInTheOrderOfItsPartsOfSpeech() {
        fun kinds(partsOfSpeech: String, suru: Boolean = false) = Conjugator.conjugate("心配", "しんぱい", listOf(""), listOf(partsOfSpeech), suru).map { it.kind }
        assertEquals(listOf("な-adjective", "する verb"), kinds("adjectival nouns or quasi-adjectives (keiyodoshi), noun (common) (futsuumeishi), noun or participle which takes the aux. verb suru"))
        assertEquals(listOf("する verb", "な-adjective"), kinds("n vs adj-na"))
        // Found as 心配した: the する verb first
        assertEquals(listOf("する verb", "な-adjective"), kinds("adj-na n vs", suru = true))
    }

    @Test
    fun hasMoreFormsFolded() {
        val more = table("読む", "よむ", "v5").more.associate { it.name to (it.affirmative + it.negative).joinToString("・") { f -> f.text } }
        assertEquals("読んでいる・読んでいない", more["Progressive (ている)"])
        assertEquals("読んでしまう・読んじゃう・読んじまう", more["Completed (てしまう)"])
        assertEquals("読んでおく・読んどく", more["In advance (ておく)"])
        assertEquals("読んではいけない・読んではならない・読んではだめ・読んじゃだめ", more["Mustn't (てはいけない)"])
        assertEquals("読まなければならない・読まなければいけない・読まなくてはならない・読まなくてはいけない・読まなきゃ・読まなくちゃ", more["Must (なければならない)"])
        assertEquals("読んでもいい・読んでもかまわない・読まなくてもいい・読まなくていい", more["May (てもいい)"])
        // Akebi's forms besides: the ます-stem's, the plain form's, regrets and suggestions
        assertEquals("読みはしない・読みやしない", more["Won't at all (はしない)"])
        assertEquals("読みがち", more["Tends to (がち)"])
        assertEquals("読み方", more["Way of (方)"])
        assertEquals("読みに行く", more["Go to (に行く)"])
        assertEquals("読みやがる", more["Rude (やがる)"])
        assertEquals("読みまして", more["Polite て-form (まして)"])
        assertEquals("読みましたら・読みますれば", more["Polite conditional (ましたら)"])
        assertEquals("読むの・読むこと・読まないの・読まないこと", more["Nominalized (の・こと)"])
        assertEquals("読むと・読まないと", more["When (と)"])
        assertEquals("読むそうだ・読まないそうだ", more["I hear (そうだ)"])
        assertEquals("読むらしい・読まないらしい", more["Apparently (らしい)"])
        assertEquals("読むことがある・読まないことがある", more["Sometimes (ことがある)"])
        assertEquals("読むが早いか", more["As soon as (が早いか)"])
        assertEquals("読んだことがある・読んだことがない", more["Have done (たことがある)"])
        assertEquals("読んだらどう・読んではどう", more["How about (たらどう)"])
        assertEquals("読んでよかった・読まなくてよかった", more["Glad (てよかった)"])
        assertEquals("読めばよかった・読まなければよかった", more["Should have (ばよかった)"])
        assertEquals("読みな", more["Command, casual (な)"])
        assertEquals("読みやすい", more["Easy to (やすい)"])
        assertEquals("読ます", more["Causative, short"])
        // Only ichidan verbs and 来る have it
        assertEquals(null, more["Potential, casual (ら抜き)"])
        assertEquals("食べれる・食べれない", table("食べる", "たべる", "v1").more.first { it.name == "Potential, casual (ら抜き)" }.let { (it.affirmative + it.negative).joinToString("・") { f -> f.text } })
        assertEquals(listOf("勉強せずに"), table("勉強", "べんきょう", "", suru = true).more.first { it.name == "Without (ずに)" }.affirmative.map { it.text })
        // The forms you meet reading
        assertEquals("読まず・読まぬ", more["Negative, classical (ず・ぬ)"])
        assertEquals("読まん", more["Negative, casual (ん)"])
        assertEquals("読みなさい", more["Command, polite (なさい)"])
        assertEquals("読まなかろう", more["Probably not (なかろう)"])
        assertEquals("読んであげる", more["For someone (てあげる)"])
        assertEquals("読んできた".dropLast(2) + "くる", more["Coming (てくる)"])
        assertEquals("読んだばかり", more["Just did (たばかり)"])
        assertEquals("読むべき", more["Should (べき)"])
        // Godan verbs' written command is their imperative; ichidan verbs and する have their own
        assertEquals(null, more["Command, written (よ)"])
        val taberu = table("食べる", "たべる", "v1").more.associate { it.name to it.affirmative.joinToString("・") { f -> f.text } }
        assertEquals("食べよ", taberu["Command, written (よ)"])
        val benkyou = table("勉強", "べんきょう", "", suru = true).more.associate { it.name to it.affirmative.joinToString("・") { f -> f.text } }
        assertEquals("勉強せよ", benkyou["Command, written (よ)"])
        assertEquals("勉強せず・勉強せぬ", benkyou["Negative, classical (ず・ぬ)"])
        assertEquals("勉強するべき・勉強すべき", benkyou["Should (べき)"])
        // てある only for transitive verbs
        assertEquals(null, more["Done and so (てある)"])
        assertEquals("開けてある・開けてない".substringBefore("・"),
            Conjugator.conjugate("開ける", "あける", listOf("v1"), listOf("vt")).single().more.first { it.name == "Done and so (てある)" }.affirmative.single().text)
        assertEquals(null, Conjugator.conjugate("開く", "あく", listOf("v5"), listOf("vi")).single().more.firstOrNull { it.name == "Done and so (てある)" })
        // Each under what it's made from, in that order
        assertEquals(listOf("て-form", "ます-stem", "た-form", "Negative", "Dictionary form", "Commands", "Other"), table("食べる", "たべる", "v1").more.map { it.group }.distinct())
        // ある has none, but its own
        assertEquals(emptyList<Conjugations.Row>(), table("ある", "ある", "v5").more)
        assertEquals(listOf("高すぎる", "高くなる", "高くする", "高くても"), table("高い", "たかい", "adj-i").more.map { it.affirmative.single().text })
    }

    @Test
    fun hasHonorificAndHumbleForms() {
        fun keigo(expression: String, reading: String, rules: String, suru: Boolean = false) =
            table(expression, reading, rules, suru = suru).rows.filter { it.name == "Honorific" || it.name == "Humble" }
                .map { it.name + ": " + it.affirmative.joinToString("・") { f -> f.text } + " / " + it.politeAffirmative.joinToString("・") { f -> f.text } }
        // Their own words
        assertEquals(listOf("Honorific: 召し上がる / 召し上がります", "Humble: いただく / いただきます"), keigo("食べる", "たべる", "v1"))
        assertEquals(listOf("Honorific: いらっしゃる・おいでになる / いらっしゃいます・おいでになります", "Humble: 参る・伺う / 参ります・伺います"), keigo("行く", "いく", "v5"))
        assertEquals(listOf("Honorific: いらっしゃる・おいでになる・見える / いらっしゃいます・おいでになります・見えます", "Humble: 参る / 参ります"), keigo("来る", "くる", "vk"))
        assertEquals(listOf("Honorific: おっしゃる / おっしゃいます", "Humble: 申す・申し上げる / 申します・申し上げます"), keigo("言う", "いう", "v5"))
        assertEquals(listOf("Honorific: ご覧になる / ご覧になります", "Humble: 拝見する / 拝見します"), keigo("見る", "みる", "v1"))
        assertEquals(listOf("Honorific: ご存じだ / ご存じです", "Humble: 存じる・存じ上げる / 存じます・存じ上げます"), keigo("知る", "しる", "v5"))
        assertEquals(listOf("Honorific: おありになる / おありになります", "Humble: ござる / ございます"), keigo("ある", "ある", "v5"))
        // 要る isn't いる "to be"
        assertEquals(listOf("Honorific: お要りになる / お要りになります", "Humble: お要りする / お要りします"), keigo("要る", "いる", "v5"))
        // The regular forms, in kana too
        assertEquals(listOf("Honorific: お待ちになる / お待ちになります", "Humble: お待ちする / お待ちします"), keigo("待つ", "まつ", "v5"))
        assertEquals(listOf("おまちになる"), table("待つ", "まつ", "v5").rows.first { it.name == "Honorific" }.affirmative.map { it.kana })
        // Those are a guess; a verb's own words aren't
        assertEquals(listOf(true, true), table("待つ", "まつ", "v5").rows.filter { it.name == "Honorific" || it.name == "Humble" }.map { it.guessed })
        assertEquals(listOf(false, false), table("食べる", "たべる", "v1").rows.filter { it.name == "Honorific" || it.name == "Humble" }.map { it.guessed })
        // する verbs: 〜なさる, 〜いたす
        assertEquals(listOf("Honorific: 勉強なさる / 勉強なさいます", "Humble: 勉強いたす / 勉強いたします"), keigo("勉強", "べんきょう", "", suru = true))
        // What happens has none (壊れる, a pair's intransitive verb), what people do has them (帰る); intransitive verbs aren't humbled
        assertEquals(emptyList<String>(), keigo("壊れる", "こわれる", "v1"))
        assertEquals(listOf("Honorific: お帰りになる / お帰りになります", "Humble: お帰りする / お帰りします"), keigo("帰る", "かえる", "v5"))
        assertEquals(listOf("Honorific: お帰りになる / お帰りになります"),
            Conjugator.conjugate("帰る", "かえる", listOf("v5"), listOf("[{\"title\": \"intransitive verb\"}]")).single().rows.filter { it.name == "Honorific" || it.name == "Humble" }
                .map { it.name + ": " + it.affirmative.single().text + " / " + it.politeAffirmative.single().text })
        // None where the regular form isn't said, nor for honorific verbs themselves
        assertEquals(emptyList<String>(), keigo("出る", "でる", "v1"))
        assertEquals(emptyList<String>(), keigo("いらっしゃる", "いらっしゃる", "v5"))
    }

    @Test
    fun saysWhatEachFormIsFor() {
        val kaku = table("書く", "かく", "v5")
        for (row in kaku.rows + kaku.more) assertTrue(row.name, row.description.isNotEmpty())
        val takai = table("高い", "たかい", "adj-i")
        for (row in takai.rows + takai.more) assertTrue(row.name, row.description.isNotEmpty())
        val shizuka = table("静か", "しずか", "", "adj-na")
        for (row in shizuka.rows + shizuka.more) assertTrue(row.name, row.description.isNotEmpty())
    }

    @Test
    fun nothingForWordsThatDontConjugate() {
        assertNone(Conjugator.conjugate("猫", "ねこ", listOf(""), listOf("noun (common) (futsuumeishi)")))
        assertNone(Conjugator.conjugate("綺麗", "きれい", listOf(""), listOf("")))
        // Rules that don't fit the word
        assertNone(Conjugator.conjugate("猫", "ねこ", listOf("v5"), listOf("")))
        // Classical す verbs, which Jitendex gives the rules of する verbs: not 宣すする
        assertNone(Conjugator.conjugate("宣す", "せんす", listOf("vs"), listOf("su verb - precursor to the modern suru")))
    }

    @Test
    fun takesTheFirstEntryWithAPartOfSpeech() {
        val kind = Conjugator.conjugate("帰る", "かえる", listOf("", "v5", "v1"), listOf("", "", "")).single().kind
        assertEquals("godan verb", kind)
    }

    /**
     * Every form Hiroi makes deinflects back to the word with Yomitan's rules, which also says
     * its part of speech fits; but those Yomitan has no rules for: -ないで, -な (don't), -です and
     * -ください, the more forms made of two words (てみる, なければならない…), 問うちゃう, and
     * 信ずる's forms as 信じる's (it has 信ぜられる).
     */
    @Test
    fun yomitansRulesTakeEveryFormBackToTheWord() {
        val words = listOf(
            Triple("書く", "かく", "v5"), Triple("買う", "かう", "v5"), Triple("泳ぐ", "およぐ", "v5"), Triple("話す", "はなす", "v5"),
            Triple("待つ", "まつ", "v5"), Triple("死ぬ", "しぬ", "v5"), Triple("遊ぶ", "あそぶ", "v5"), Triple("読む", "よむ", "v5"),
            Triple("帰る", "かえる", "v5"), Triple("行く", "いく", "v5"), Triple("問う", "とう", "v5"),
            Triple("食べる", "たべる", "v1"), Triple("する", "する", "vs"), Triple("勉強する", "べんきょうする", "vs"),
            Triple("来る", "くる", "vk"), Triple("くる", "くる", "vk"), Triple("信ずる", "しんずる", "vz"), Triple("高い", "たかい", "adj-i"),
        )
        val misses = ArrayList<String>()
        for ((expression, reading, rules) in words) {
            val conjugations = table(expression, reading, rules)
            for (row in conjugations.rows + conjugations.more) {
                // ます-stem: Yomitan's continuative is v1d/v5d only; Noun isn't a conjugation it deinflects; keigo are words of their own
                if (row.name in setOf("ます-stem", "Noun (さ)", "Honorific", "Humble") || row.name in TWO_WORDS) continue
                if (expression == "問う" && row.name.startsWith("Completed")) continue
                for (form in row.forms) {
                    val text = form.text
                    if ("ください" in text || "ないで" in text || "です" in text || text.endsWith("な") || text.endsWith("なさそう")) continue
                    val word = if (rules == "vz" && text.startsWith(expression.dropLast(2) + "じ")) expression.dropLast(2) + "じる" else expression
                    val back = Deinflector.deinflect(text).any { it.text == word && Deinflector.accepts(it.conditions, if (word == expression) rules else "v1") }
                    if (!back) misses += "${row.name} $text -> $word"
                }
            }
        }
        assertTrue(misses.joinToString("\n"), misses.isEmpty())
    }

    private companion object {
        /** The more forms that are two words or a word and a particle, which Yomitan has no rules for */
        val TWO_WORDS = setOf(
            "Try (てみる)", "After (てから)", "Ask someone to (てほしい)", "May (てもいい)", "Mustn't (てはいけない)", "Must (なければならない)",
            "Without (ずに)", "While (ながら)", "Easy to (やすい)", "Hard to (にくい)", "Become (なる)", "Make (する)", "Even if (ても)",
            "For someone (てあげる)", "For me (てくれる)", "Get it done (てもらう)", "Going on (ていく)", "Coming (てくる)", "Just did (たばかり)",
            "Had better (たほうがいい)", "Can (ことができる)", "Decide to (ことにする)", "It's decided (ことになる)", "Before (前に)", "Should (べき)",
            "Glad (てよかった)", "Sorry for (てすみません)", "Won't at all (はしない)", "Tends to (がち)", "Way of (方)", "Go to (に行く)", "Come to (に来る)",
            "How about (たらどう)", "Have done (たことがある)", "Nominalized (の・こと)", "When (と)", "If it's so (なら)", "Because (から)", "I hear (そうだ)",
            "Seems like (みたい)", "Apparently (らしい)", "Sometimes (ことがある)", "As soon as (が早いか)", "Without meaning to (ともなく)", "Should have (ばよかった)",
        )
    }
}
