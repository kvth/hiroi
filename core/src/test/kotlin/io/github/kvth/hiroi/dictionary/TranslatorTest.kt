package io.github.kvth.hiroi.dictionary

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TranslatorTest {
    private fun term(expression: String, reading: String, rules: String, score: Int = 0) =
        TermEntry(expression, reading, "", rules, score, """["$expression"]""", 0, "", "Test", 1)

    private val store = object : DictionaryStore {
        val terms = listOf(
            term("食べる", "たべる", "v1"),
            term("食べ物", "たべもの", ""),
            term("書く", "かく", "v5"),
            term("書", "しょ", ""),
            term("勉強", "べんきょう", "vs"),
            term("猫", "ねこ", ""),
            term("ネコ", "ねこ", ""),
        )
        val meta = listOf(TermMeta("食べる", "freq", "[300]", "Freq", 2))
        val kanji = listOf(KanjiEntry("書", "ショ", "か.く", "", listOf("write"), "Kanji"))

        override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }
        override fun findTermMeta(expressions: Collection<String>) = meta.filter { it.expression in expressions }
        override fun findKanji(character: String) = kanji.filter { it.character == character }
        override fun findTermsByAffix(affix: String, suffix: Boolean, limit: Int) =
            terms.filter { t -> listOf(t.expression, t.reading).any { if (suffix) it.endsWith(affix) else it.startsWith(affix) } }
                .sortedBy { it.expression.length }.take(limit)

        override fun findTermsMatching(wildcard: Wildcard, limit: Int) =
            terms.filter { t -> wildcard.matches(t.expression) || wildcard.matches(t.reading) }.sortedBy { it.expression.length }.take(limit)
    }
    private val translator = Translator(store)

    /** A store that can be searched by meaning: "eat", "water" */
    private val latin = object : DictionaryStore by store {
        val meanings = mapOf("eat" to listOf("食べる"), "water" to listOf("勉強"), "taberu" to listOf("書く"), "neko" to listOf("書く"))

        override fun findTermsByMeaning(query: String, limit: Int) =
            meanings[Meanings.words(query).joinToString(" ")].orEmpty().flatMap { e -> store.terms.filter { it.expression == e } }.map { it to 32 }

        override fun meaningWordCounts(words: Collection<String>) = words.filter { it in meanings }.associateWith { 1 }

        override fun existingForms(forms: Collection<String>) =
            forms.filterTo(HashSet()) { f -> store.terms.any { it.expression == f || it.reading == f } }
    }
    private val titles = Translator.SectionTitles({ "Japanese: $it" }, "Meaning", { "Did you mean $it?" })

    private fun sections(result: LookupResult) = result.sections.map { s ->
        val end = result.sections.firstOrNull { it.first > s.first }?.first ?: result.terms.size
        s.title to result.terms.subList(s.first, end).map { it.expression }
    }

    /** A store with words written other ways in texts */
    private val variants = object : DictionaryStore by store {
        val terms = listOf(
            term("清掃", "せいそう", "vs"),
            term("株式会社", "かぶしきがいしゃ", ""),
            term("学校", "がっこう", ""),
            term("人々", "ひとびと", ""),
            term("こころ", "こころ", ""),
            term("ゴミ", "ゴミ", ""),
            term("凄い", "すごい", "adj-i"),
            term("Ｔシャツ", "ティーシャツ", ""),
            term("ＣＤ", "シーディー", ""),
            term("改竄", "かいざん", "vs"),
            term("改正", "かいせい", "vs"),
            term("膨大", "ぼうだい", ""),
            term("棒", "ぼう", ""),
            term("覚醒剤", "かくせいざい", ""),
            term("覚", "かく", ""),
            term("クソガキ", "くそがき", ""),
            term("死ぬ", "しぬ", "v5"),
            term("本", "ほん", ""),
            term("本屋", "ほんや", ""),
        )

        override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }

        override fun findKeys(affix: String, suffix: Boolean, limit: Int, accepts: (String) -> Boolean) =
            terms.flatMap { listOf(it.expression, it.reading) }.distinct().sorted()
                .filter { (if (suffix) it.endsWith(affix) else it.startsWith(affix)) && accepts(it) }.take(limit)
    }

    @Test
    fun textWrittenOtherWaysFindsItsWord() {
        val translator = Translator(variants)
        fun first(text: String) = translator.lookUp(text, 0)?.terms?.firstOrNull()
        assertEquals("清掃", first("セーソーした")?.expression)
        assertEquals("セーソーした", first("セーソーした")?.source)
        assertEquals("せいそうした", first("セーソーした")?.transformed)
        assertEquals("清掃", first("セ〜ソ〜")?.expression)
        assertEquals("株式会社", first("㍿です")?.expression)
        assertEquals("㍿", first("㍿です")?.source)
        assertEquals("学校", first("ｶﾞｯｺｳ")?.expression)
        assertEquals("ｶﾞｯｺｳ", first("ｶﾞｯｺｳ")?.source)
        assertEquals("人々", first("人〻")?.expression)
        assertEquals("人々", first("人人")?.expression)
        assertEquals("こころ", first("こゝろ")?.expression)
        // As written, nothing transformed
        assertEquals("学校", first("学校")?.transformed)
    }

    @Test
    fun aLookupUntilASelectionsEndFindsNoLongerWord() {
        // 食べ物 is the longest from 食; a selection of 食べ finds 食べる, not past it
        assertEquals("食べ物", translator.lookUp("食べ物を食べる", 0)!!.terms.first().expression)
        val selected = translator.lookUp("食べ物を食べる", 0, until = 2)!!
        assertEquals("食べる", selected.terms.first().expression)
        assertEquals(2, selected.end)
        assertTrue(selected.terms.none { it.expression == "食べ物" })
        // Past the text, as without
        assertEquals("食べ物", translator.lookUp("食べ物", 0, until = 10)!!.terms.first().expression)
    }

    @Test
    fun kanaInTheOtherScriptAndEmphasis() {
        val translator = Translator(variants)
        assertEquals("ゴミ", translator.lookUp("ごみを", 0)?.terms?.first()?.expression)
        val emphatic = translator.lookUp("すっごーーい！", 0)!!
        assertEquals("凄い", emphatic.terms.first().expression)
        assertEquals(6, emphatic.end)
    }

    @Test
    fun mixedSpellingsFindTheirWord() {
        val translator = Translator(variants)
        val tampered = translator.lookUp("改ざんされた。", 0)!!
        assertEquals("改竄", tampered.terms.first().expression)
        assertEquals(6, tampered.end)
        assertEquals("改竄", translator.lookUp("改ざん", 0)?.terms?.map { it.expression }?.single { it != "改正" && it != "改" })
        assertEquals("膨大", translator.lookUp("ぼう大な", 0)?.terms?.first()?.expression)
        assertEquals("覚醒剤", translator.lookUp("覚せい剤を", 0)?.terms?.first()?.expression)
        // Kana that aren't another kanji's
        assertEquals(listOf("本"), translator.lookUp("本を読む", 0)?.terms?.map { it.expression })
    }

    @Test
    fun censoredCharactersFindTheirWord() {
        val translator = Translator(variants)
        val brat = translator.lookUp("ク○ガキが", 0)!!
        assertEquals("クソガキ", brat.terms.first().expression)
        assertEquals(4, brat.end)
        // Starting with one, and conjugated
        assertEquals("死ぬ", translator.lookUp("○ねよ", 0)?.terms?.first()?.expression)
    }

    @Test
    fun lookupsStartOnLatinLettersWithJapaneseNear() {
        val translator = Translator(variants)
        val shirt = translator.lookUp("Tシャツを買った", 0)!!
        assertEquals("Ｔシャツ", shirt.terms.first().expression)
        assertEquals(4, shirt.end)
        assertEquals("ＣＤ", translator.lookUp("CDを", 0)?.terms?.first()?.expression)
        // English text: nothing Japanese near, or no word there
        assertNull(translator.lookUp("Hello world", 0))
        assertNull(translator.lookUp("Helloです", 0))
    }

    @Test
    fun latinTextIsSearchedInSections() {
        val translator = Translator(latin)
        // By meaning
        assertEquals(listOf("Meaning" to listOf("食べる")), sections(translator.lookUpLatin("eat", null, true, titles)))
        // Romaji read as kana, all of it a word; then what has it in its definitions
        assertEquals(listOf("Japanese: たべる" to listOf("食べる"), "Meaning" to listOf("書く")), sections(translator.lookUpLatin("taberu", "たべる", true, titles)))
        // Nothing as typed: a spelling one letter away, by meaning and as romaji
        assertEquals(listOf("Did you mean water?" to listOf("勉強")), sections(translator.lookUpLatin("wter", null, true, titles)))
        // tbaeru doesn't read as kana: a spelling by meaning first ("taberu" is in definitions here, as in Wadoku's)
        assertEquals(
            listOf("Did you mean taberu?" to listOf("書く"), "Did you mean たべる?" to listOf("食べる")),
            sections(translator.lookUpLatin("tbaeru", null, true, titles)),
        )
        assertEquals(listOf("Did you mean taberu?" to listOf("書く")), sections(translator.lookUpLatin("tbaeru", null, false, titles)))
        // Romaji that reads as kana but isn't a word: romaji one edit away first
        assertEquals(listOf("Did you mean たべもの?" to listOf("食べ物")), sections(translator.lookUpLatin("tabemonoo", "たべものお", true, titles)))
    }

    @Test
    fun aCommonJapaneseWordComesBeforeTheMeaningARareOneAfter() {
        val translator = Translator(latin, frequencySort = { FrequencySort("Freq", true) })
        // 食べる is ranked 300
        assertEquals(listOf("Japanese: たべる", "Meaning"), translator.lookUpLatin("taberu", "たべる", true, titles).sections.map { it.title })
        // 猫 has no rank
        assertEquals(listOf("Meaning", "Japanese: ねこ"), translator.lookUpLatin("neko", "ねこ", true, titles).sections.map { it.title })
    }

    @Test
    fun aWordNoDefinitionHasIsSpelledAsTheMostCommonOneEditAway() {
        val counts = object : DictionaryStore by store {
            override fun meaningWordCounts(words: Collection<String>) = mapOf("water" to 50, "wader" to 2, "eat" to 9).filterKeys { it in words }
        }
        val translator = Translator(counts)
        assertEquals("water", translator.correctMeaning("wter"))
        assertEquals("eat water", translator.correctMeaning("eat watr"))
        assertEquals(null, translator.correctMeaning("eat"))
        // Too short to tell
        assertEquals(null, translator.correctMeaning("wa"))
    }

    @Test
    fun aWordSeveralDictionariesAgreeOnComesBeforeOneThatFitsBetterInOne() {
        val agreeing = object : DictionaryStore by store {
            override fun findTermsByMeaning(query: String, limit: Int) = listOf(
                term("食う", "くう", "v5") to 32,
                term("食べる", "たべる", "v1").copy(dictionary = "A") to 48,
                term("食べる", "たべる", "v1").copy(dictionary = "B") to 48,
                term("食べる", "たべる", "v1").copy(dictionary = "C") to 64,
                // Too far off to agree
                term("食べる", "たべる", "v1").copy(dictionary = "D") to 200,
            )
        }
        // 食べる: 48, and two more dictionaries about as good: as good as 16
        assertEquals(listOf("食べる", "食う"), Translator(agreeing).lookUpMeaning("eat").terms.map { it.expression })
    }

    @Test
    fun aResultHasTheKanjiOfItsWord() {
        val result = translator.lookUp("書いた", 0)!!
        assertEquals(listOf("書"), result.terms.first { it.expression == "書く" }.kanji.map { it.character })
        assertEquals(emptyList<KanjiEntry>(), translator.lookUp("ねこ", 0)!!.terms.first { it.expression == "ネコ" }.kanji)
    }

    @Test
    fun searchByMeaningPutsTheBestFittingFirstThenTheMoreCommon() {
        val meanings = object : DictionaryStore by store {
            override fun findTermsByMeaning(query: String, limit: Int) = listOf(
                term("食事", "しょくじ", "") to 65,
                term("食う", "くう", "v5") to 32,
                term("食べる", "たべる", "v1") to 32,
            )
        }
        val result = Translator(meanings, frequencySort = { FrequencySort("Freq", true) }).lookUpMeaning("eat")
        // 食べる and 食う fit as well; 食べる is the more common
        assertEquals(listOf("食べる", "食う", "食事"), result.terms.map { it.expression })
        assertEquals(0 to 3, result.start to result.end)
    }

    @Test
    fun aWordFoundByMeaningHasItsOtherEntriesFolded() {
        fun entry(dictionary: String, glossary: String, reading: String = "やね", priority: Int = 1) =
            TermEntry("屋根", reading, "", "", 0, """["$glossary"]""", 0, "", dictionary, priority)
        val german = entry("JMdict German", "Dach", priority = 2)
        val roof = object : DictionaryStore by store {
            val terms = listOf(
                entry("Jitendex", "roof"),
                german,
                entry("JMdict German", "Bedachung", priority = 2),
                // Another word written the same
                entry("Jitendex", "roofer", reading = "やねや"),
                entry("JMnedict", "Yane (surname)"),
            )

            override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }
            override fun findTermsByMeaning(query: String, limit: Int) = listOf(german to 32)
        }
        val kinds = mapOf("JMnedict" to DictionaryKind.NAMES)
        val term = Translator(roof, kinds = { kinds }).lookUpMeaning("dach").terms.single()
        // What the meaning was found in, then the rest of the word's entry, by dictionary priority
        assertEquals(listOf("[\"Dach\"]"), term.entries.map { it.glossary })
        assertEquals(listOf("[\"roof\"]", "[\"Bedachung\"]"), term.more.map { it.glossary })
        assertEquals(listOf("[\"Dach\"]", "[\"roof\"]", "[\"Bedachung\"]"), term.full().entries.map { it.glossary })
        // Not for a lookup of the word itself, which has them all anyway
        assertTrue(Translator(roof, kinds = { kinds }).lookUp("屋根", 0)!!.terms.all { it.more.isEmpty() })
    }

    @Test
    fun wildcardSearchFindsWordsStartingWithTheText() {
        val result = translator.lookUpWildcard("食べ", suffix = false)
        assertEquals(setOf("食べる", "食べ物"), result.terms.mapTo(HashSet()) { it.expression })
        assertTrue(result.terms.all { it.source == "食べ" && it.inflections.isEmpty() })
        assertEquals(0 to 2, result.start to result.end)
        // By reading too
        assertEquals(setOf("猫", "ネコ"), translator.lookUpWildcard("ね", suffix = false).terms.mapTo(HashSet()) { it.expression })
    }

    @Test
    fun wildcardSearchFindsWordsEndingWithTheTextAsWritten() {
        assertEquals(listOf("書く"), translator.lookUpWildcard("く", suffix = true).terms.map { it.expression })
        // Not deinflected: 食べた doesn't end in る
        assertTrue(translator.lookUpWildcard("べた", suffix = true).terms.isEmpty())
    }

    @Test
    fun aSearchShowsTheWordsItsTextIsTheStartOfFirst() {
        // 食べ: 食べる (its stem, the result) and, starting with it, 食べ物
        val result = translator.lookUpCompleting("食べ", 0) { typed, itself -> "Starting with $typed $itself" }!!
        assertEquals(listOf("食べる", "食べ物"), result.terms.map { it.expression })
        assertEquals(
            listOf(ResultSection(1, "Starting with 食べ true", count = 1, results = listOf(0)), ResultSection(0, "", count = 1, tiles = false)),
            result.sections,
        )
        // A word with nothing more found: no sections
        assertTrue(translator.lookUpCompleting("食べ物", 0) { typed, _ -> typed }!!.sections.isEmpty())
        // One kanji is enough, one kana isn't; a sentence is no word's start
        val kanji = translator.lookUpCompleting("書", 0) { typed, _ -> typed }!!
        assertEquals(listOf("書", "書く"), kanji.terms.map { it.expression })
        assertEquals(2, kanji.sections.size)
        // 書 is a word too, a tile of its own among them
        assertEquals(listOf(0), kanji.sections.first().results)
        assertTrue(translator.lookUpCompleting("ね", 0) { typed, _ -> typed }?.sections.isNullOrEmpty())
        assertTrue(translator.lookUpCompleting("猫は食べ物を食べるか", 0) { typed, _ -> typed }!!.sections.isEmpty())
        // The start of a word that isn't one yet: what it finds, and the word
        val start = translator.lookUpCompleting("たべも", 0) { typed, _ -> typed }!!
        assertEquals(listOf("食べる", "食べ物"), start.terms.map { it.expression })
        assertEquals(listOf(ResultSection(1, "たべも", count = 1), ResultSection(0, "", count = 1, tiles = false)), start.sections)
    }

    @Test
    fun findsTheWordsAWordStartsEndsOrIsInside() {
        val store = object : DictionaryStore by store {
            val terms = listOf(
                term("勉強", "べんきょう", "vs"),
                term("勉強会", "べんきょうかい", ""),
                term("勉強家", "べんきょうか", "", score = 5),
                term("不勉強", "ふべんきょう", ""),
                term("猛勉強", "もうべんきょう", ""),
                term("不勉強者", "ふべんきょうしゃ", ""),
                term("勉強勉強", "べんきょうべんきょう", ""),
                term("試験勉強会", "しけんべんきょうかい", ""),
                term("勉", "べん", ""),
            )

            override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }
            override fun findTermsByAffix(affix: String, suffix: Boolean, limit: Int) =
                terms.filter { t -> listOf(t.expression, t.reading).any { if (suffix) it.endsWith(affix) else it.startsWith(affix) } }
                    .sortedBy { it.expression.length }.take(limit)
            override fun findTermsMatching(wildcard: Wildcard, limit: Int) =
                terms.filter { t -> wildcard.matches(t.expression) || wildcard.matches(t.reading) }.sortedBy { it.expression.length }.take(limit)
        }
        val words = Translator(store).wordsWith("勉強", 2)
        // The commonest first (★, then the one with the most to say), one more than asked for when there are more; not the word itself
        assertEquals(listOf("勉強家", "勉強勉強", "勉強会"), words.starting.map { it.expression })
        assertEquals("べんきょうか", words.starting.first().reading)
        // A word once, where it's first: 勉強勉強 starts with it and ends with it
        assertEquals(setOf("不勉強", "猛勉強"), words.ending.mapTo(HashSet()) { it.expression })
        // Neither at the start nor the end
        assertEquals(setOf("不勉強者", "試験勉強会"), words.inside.mapTo(HashSet()) { it.expression })
        // As written, not by reading
        assertTrue(Translator(store).wordsWith("ふべん", 5).starting.isEmpty())
        // Nothing for one kana, which too many words have
        assertTrue(Translator(store).wordsWith("べ", 5).starting.isEmpty())
        assertEquals(2, Translator(store).wordsWith("勉", 1).starting.size)
    }

    @Test
    fun findsAKanjisCommonestWords() {
        val store = object : DictionaryStore by store {
            val terms = listOf(
                term("損", "そん", ""), term("損傷", "そんしょう", ""), term("損害", "そんがい", ""), term("損害", "そこない", ""),
                term("大損", "おおぞん", ""), term("欠損", "けっそん", ""), term("損得勘定", "そんとくかんじょう", ""),
            )
            override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms }
            override fun findTermsByAffix(affix: String, suffix: Boolean, limit: Int) =
                terms.filter { t -> listOf(t.expression, t.reading).any { if (suffix) it.endsWith(affix) else it.startsWith(affix) } }.sortedBy { it.expression.length }
            override fun findTermMeta(expressions: Collection<String>) = listOf(
                TermMeta("損害", "freq", """[{"reading":"そんがい","frequency":800}]""", "Freq", 2), TermMeta("欠損", "freq", "[3000]", "Freq", 2),
                TermMeta("損得勘定", "freq", "[20000]", "Freq", 2), TermMeta("損傷", "freq", "[9000]", "Freq", 2), TermMeta("損傷", "freq", "[2000]", "Other", 3),
            ).filter { it.expression in expressions }
        }
        val translator = Translator(store, { FrequencySort("Freq", ascending = true) })
        // Those it starts and those it ends as one list, the commonest first by the frequency list, each once; not the kanji itself
        assertEquals(listOf("損害", "欠損", "損傷", "損得勘定", "大損"), translator.commonWordsWith("損", 10).map { it.expression })
        assertEquals("そんがい", translator.commonWordsWith("損", 10).first().reading)
        assertEquals(listOf("損害", "欠損"), translator.commonWordsWith("損", 2).map { it.expression })

        // Words alone: by the best rank of any reading, the unranked after them as they were; as they were without a frequency list
        assertEquals(listOf("損害", "欠損", "損傷", "大損", "損"), translator.commonestFirst(listOf("大損", "損傷", "損", "欠損", "損害")))
        assertEquals(listOf("大損", "損傷", "欠損"), Translator(store).commonestFirst(listOf("大損", "損傷", "欠損")))
        // Occurrence counts: the highest first
        assertEquals(listOf("損得勘定", "損傷", "欠損"), Translator(store, { FrequencySort("Freq", ascending = false) }).commonestFirst(listOf("欠損", "損傷", "損得勘定")))
    }

    @Test
    fun theListsAverageIsTheHarmonicMeanOfTheirRanks() {
        val store = object : DictionaryStore by store {
            override fun findTermMeta(expressions: Collection<String>) = listOf(
                // 大事: 100 and 10000, 198 on average; 大切: 300 in both; 大分: only B's 150; 大工: in neither
                TermMeta("大事", "freq", "[100]", "A", 2), TermMeta("大事", "freq", "[10000]", "B", 3),
                TermMeta("大切", "freq", "[300]", "A", 2), TermMeta("大切", "freq", "[300]", "B", 3),
                TermMeta("大分", "freq", "[150]", "B", 3),
                // Each list's lowest value counts, whatever the reading, for words alone
                TermMeta("大切", "freq", """[{"reading":"たいせつ","frequency":{"value":5000,"displayValue":"5000㋕"}}]""", "A", 2),
            ).filter { it.expression in expressions }
        }
        val words = listOf("大工", "大切", "大分", "大事")
        // By A alone, 大分 and 大工 unranked, as they were
        assertEquals(listOf("大事", "大切", "大工", "大分"), Translator(store, { FrequencySort("A", ascending = true) }).commonestFirst(words))
        val average = FrequencySort(listOf("A", "B"), ascending = true, average = true)
        assertEquals(listOf("大分", "大事", "大切", "大工"), Translator(store, { average }).commonestFirst(words))
        assertEquals(198, average.rank(store.findTermMeta(listOf("大事")), null))
        assertNull(average.rank(store.findTermMeta(listOf("大工")), null))
    }

    @Test
    fun wordListsGoByTheirSpellingsRanksNotThoseInKana() {
        val store = object : DictionaryStore by store {
            override fun findTermMeta(expressions: Collection<String>) = listOf(
                // 上手い: 3055 as written, 740㋕ as うまい; 上がる: 900
                TermMeta("上手い", "freq", """[{"reading":"うまい","frequency":3055}]""", "A", 2),
                TermMeta("上手い", "freq", """[{"reading":"うまい","frequency":{"value":740,"displayValue":"740㋕"}}]""", "A", 2),
                TermMeta("上がる", "freq", "[900]", "A", 2),
            ).filter { it.expression in expressions }
        }
        val words = listOf("上手い", "上がる")
        assertEquals(listOf("上がる", "上手い"), Translator(store, { FrequencySort("A", ascending = true) }).commonestFirst(words))
        // Counting those in kana too, as you can choose
        assertEquals(listOf("上手い", "上がる"), Translator(store, { FrequencySort(listOf("A"), ascending = true, kanaInWordLists = true) }).commonestFirst(words))
        val meta = store.findTermMeta(listOf("上手い"))
        assertEquals(3055, FrequencySort("A", ascending = true).rank(meta, "うまい", written = true))
        assertEquals(740, FrequencySort("A", ascending = true).rank(meta, "うまい"))
        // Text with kanji is that spelling; text in kana the word in kana too
        assertTrue(FrequencySort.written("上手い"))
        assertFalse(FrequencySort.written("うまい"))
    }

    @Test
    fun resultsSortByTheListsAverage() {
        // にち: Ranks 100; ひ: Ranks 900 and Counts 7000 (a list of counts, not averaged here, so 900); か: Counts only
        assertEquals(listOf("にち", "ひ", "か"), readings(FrequencySort(listOf("Ranks"), ascending = true, average = true)))
        // Both averaged as ranks: か 50, にち 100, ひ 2/(1/900 + 1/7000) = 1594
        assertEquals(listOf("か", "にち", "ひ"), readings(FrequencySort(listOf("Ranks", "Counts"), ascending = true, average = true)))
    }

    @Test
    fun theCommonestCompletionsComeFirst() {
        // Without a frequency list, by score (★), then by how much a word's definitions say, then the shortest; with one, by its ranks
        val store = object : DictionaryStore by store {
            val terms = listOf(
                term("十", "じゅう", ""), term("十字架", "じゅうじか", "", 200), term("十年", "じゅうねん", "", 0),
                term("十一", "じゅういち", "", 200), term("十分", "じゅうぶん", "", 200).copy(glossary = """["enough", "sufficient", "plenty"]"""),
            )
            override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms }
            override fun findTermsByAffix(affix: String, suffix: Boolean, limit: Int) = terms.filter { it.expression.startsWith(affix) }
            override fun findTermMeta(expressions: Collection<String>) =
                listOf(TermMeta("十年", "freq", "[50]", "Freq", 2), TermMeta("十字架", "freq", "[9000]", "Freq", 2)).filter { it.expression in expressions }
        }
        fun completions(translator: Translator) = translator.lookUpCompleting("十", 0) { typed, _ -> typed }!!.let { r -> r.terms.drop(r.sections.last().count).map { it.expression } }
        // 十分 says more than 十一, both ★
        assertEquals(listOf("十分", "十字架", "十一", "十年"), completions(Translator(store)))
        assertEquals(listOf("十年", "十字架", "十分", "十一"), completions(Translator(store, { FrequencySort("Freq", ascending = true) })))
    }

    @Test
    fun aLinkToAWordFindsJustThatWord() {
        assertEquals(listOf("猫"), translator.lookUpWord("猫", "ねこ")!!.terms.map { it.expression })
        assertEquals(listOf("食べる"), translator.lookUpWord("食べる", null)!!.terms.map { it.expression })
        // A word no dictionary has any more: what a lookup of it finds
        assertEquals(listOf("書く", "書"), translator.lookUpWord("書く", "しょく")!!.terms.map { it.expression })
    }

    @Test
    fun wildcardsStandForAnyCharactersOrOne() {
        fun matches(query: String, vararg texts: String) = texts.map { Wildcard.parse(query)!!.matches(it) }
        // * any number, ? exactly one, in either width
        assertEquals(listOf(true, true, false), matches("食べ*", "食べ", "食べ物", "食う"))
        assertEquals(listOf(true, false), matches("＊べる", "食べる", "食べた"))
        assertEquals(listOf(true, true, false), matches("*感謝*", "感謝", "大感謝祭", "感激"))
        assertEquals(listOf(true, true, false, false), matches("食?る", "食べる", "食える", "食る", "食べさせる"))
        assertEquals(listOf(false, true), matches("食？", "食", "食う"))
        // ** one or more, *** two or more
        assertEquals(listOf(false, true, true), matches("食**", "食", "食う", "食べる"))
        assertEquals(listOf(false, true), matches("食***", "食う", "食べる"))
        // A character beyond 16 bits is one
        assertEquals(listOf(true), matches("?る", "𠮟る"))
        assertNull(Wildcard.parse("食べる"))
    }

    @Test
    fun aWildcardSearchSpansItsLongestText() {
        val wildcard = Wildcard.parse("?べ*物")!!
        assertEquals("", wildcard.prefix)
        assertEquals("物", wildcard.suffix)
        assertEquals("べ", wildcard.literal)
        assertEquals(1, wildcard.start)
        assertTrue(Wildcard.parse("食べ*")!!.prefixOnly)
        assertTrue(Wildcard.parse("*べる")!!.suffixOnly)
        assertEquals(false, Wildcard.parse("*べ*")!!.suffixOnly)
        assertEquals("", Wildcard.parse("*")!!.literal)
    }

    @Test
    fun questionMarksAreNoWildcardsInTextFromAnotherApp() {
        assertNull(Wildcard.parse("本当？", questionMarks = false))
        assertEquals("本当*", Wildcard.parse("本当*", questionMarks = false)?.query)
        assertEquals(false, Wildcard.parse("本当*？", questionMarks = false)!!.matches("本当です"))
    }

    @Test
    fun wildcardSearchFindsWordsWithTheTextAnywhere() {
        // 勉強 by its reading, べんきょう
        val result = translator.lookUpWildcard(Wildcard.parse("*べ*")!!)
        assertEquals(setOf("食べる", "食べ物", "勉強"), result.terms.mapTo(HashSet()) { it.expression })
        // The shortest match first: べんきょう is longer than 食べる and 食べ物
        assertEquals("勉強", result.terms.last().expression)
        assertTrue(result.terms.all { it.source == "べ" })
        assertEquals(0 to 1, result.start to result.end)
        // One character for each ?, by reading too
        assertEquals(setOf("猫", "ネコ"), translator.lookUpWildcard(Wildcard.parse("ね?")!!).terms.mapTo(HashSet()) { it.expression })
        assertEquals(listOf("書く"), translator.lookUpWildcard(Wildcard.parse("?く")!!).terms.map { it.expression })
        // At either end only, as before
        assertEquals(setOf("食べる", "食べ物"), translator.lookUpWildcard(Wildcard.parse("食べ＊")!!).terms.mapTo(HashSet()) { it.expression })
    }

    @Test
    fun findsTheDictionaryFormOfAConjugatedVerb() {
        val result = translator.lookUp("ケーキを食べさせられた。", 4)!!
        val first = result.terms.first()
        assertEquals("食べる", first.expression)
        assertEquals("食べさせられた", first.source)
        assertEquals(listOf("causative", "potential or passive", "-た"), first.inflections)
        assertEquals(4 to 11, result.start to result.end)
        assertEquals("300", Yomitan.frequency(first.meta.single(), first.reading)?.display)
    }

    /** Two readings of 日 and a kanji frequency, with a rank list (Ranks) and a count list (Counts). */
    private val sortStore = object : DictionaryStore {
        val terms = listOf(term("日", "ひ", "", score = 5), term("日", "にち", ""), term("日", "か", ""))
        val meta = listOf(
            TermMeta("日", "freq", """[{"reading":"にち","frequency":100}]""", "Ranks", 2),
            TermMeta("日", "freq", """[{"reading":"ひ","frequency":900}]""", "Ranks", 2),
            TermMeta("日", "freq", """[{"reading":"か","frequency":50}]""", "Counts", 3),
            TermMeta("日", "freq", """[{"reading":"ひ","frequency":7000}]""", "Counts", 3),
        )

        override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }
        override fun findTermMeta(expressions: Collection<String>) = meta.filter { it.expression in expressions }
        override fun findKanji(character: String) = listOf(KanjiEntry("日", "ニチ", "ひ", "", listOf("day"), "Kanji"))
        override fun findKanjiMeta(character: String) = listOf(TermMeta("日", "freq", "[12]", "Ranks", 2))
    }

    private fun readings(sort: FrequencySort?) = Translator(sortStore, { sort }).lookUp("日", 0)!!.terms.map { it.reading }

    @Test
    fun sortsByTheChosenFrequencyDictionaryLikeYomitan() {
        // Lowest rank first; without a value, last.
        assertEquals(listOf("にち", "ひ", "か"), readings(FrequencySort("Ranks", ascending = true)))
        // Highest count first; without a value, after those with one.
        assertEquals(listOf("ひ", "か", "にち"), readings(FrequencySort("Counts", ascending = false)))
        // Without a frequency dictionary: score, then as found.
        assertEquals("ひ", readings(null).first())
    }

    @Test
    fun givesKanjiTheirFrequencies() {
        val kanji = Translator(sortStore).lookUp("日", 0)!!.kanji.single()
        assertEquals(listOf("Ranks" to Yomitan.Frequency(12, "12")), kanji.frequencies)
    }

    @Test
    fun prefersTheLongestMatch() {
        val result = translator.lookUp("食べ物が好き", 0)!!
        assertEquals("食べ物", result.terms.first().expression)
    }

    @Test
    fun onlyDeinflectsToWordsOfTheRightType() {
        // 書かれた can be 書く (godan) but must not end up at the noun 書.
        val result = translator.lookUp("書かれた", 0)!!
        assertEquals("書く", result.terms.first().expression)
        assertTrue(result.terms.none { it.expression == "書" && it.inflections.isNotEmpty() })
        assertEquals("write", result.kanji.single().meanings.single())
    }

    @Test
    fun matchesReadingsAndKatakana() {
        assertEquals("食べる", translator.lookUp("たべた", 0)!!.terms.first().expression)
        val cat = translator.lookUp("ネコ", 0)!!
        assertEquals(setOf("ネコ", "猫"), cat.terms.map { it.expression }.toSet())
        assertEquals("ネコ", cat.terms.first().expression) // as written first
    }

    @Test
    fun suruNounsMatchTheirSuruForms() {
        val result = translator.lookUp("勉強しました。", 0)!!
        assertEquals("勉強", result.terms.first().expression)
        assertEquals("勉強しました", result.terms.first().source)
    }

    @Test
    fun ignoresNonJapaneseText() {
        assertNull(translator.lookUp("Hello 猫", 0))
        assertNull(translator.lookUp("「猫」", 0))
        assertEquals("猫", translator.lookUp("「猫」", 1)!!.terms.first().expression)
    }

    /**
     * A JMdict-like main dictionary (JM) whose entries share a sequence number per word, and
     * another one (Other) without sequences.
     */
    private val groupingStore = object : DictionaryStore {
        fun entry(expression: String, reading: String, gloss: String, dictionary: String, priority: Int, sequence: Long) =
            TermEntry(expression, reading, "", "v1", 0, """["$gloss"]""", sequence, "", dictionary, priority)
        val terms = listOf(
            entry("見る", "みる", "to see", "JM", 1, 100),
            entry("観る", "みる", "to see", "JM", 1, 100),
            entry("診る", "みる", "to examine", "JM", 1, 101),
            entry("見る", "みる", "to look", "Other", 2, -1),
            entry("観る", "みる", "to watch", "Other", 2, -1),
            entry("日", "ひ", "sun", "JM", 1, 200).copy(rules = ""),
            entry("日", "にち", "day", "JM", 1, 201).copy(rules = ""),
        )

        override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }
        override fun findTermMeta(expressions: Collection<String>) = emptyList<TermMeta>()
        override fun findKanji(character: String) = emptyList<KanjiEntry>()
        override fun findTermsBySequence(dictionary: String, sequences: Collection<Long>) =
            terms.filter { it.dictionary == dictionary && it.sequence in sequences }
        override fun termDictionaryTitles() = listOf("JM", "Other")
    }

    private fun lookUp(text: String, grouping: Grouping) = Translator(groupingStore, { null }, { grouping }).lookUp(text, 0)!!.terms

    private fun TermGroup.glosses() = definitions.map { it.entry.glossary.removeSurrounding("[\"", "\"]") to it.headwordIndices }

    @Test
    fun groupsAsYomitansResultGroupingModes() {
        // Term-reading pairs (the default): both dictionaries' 見る together, then its spelling 観る's
        val grouped = lookUp("見る", Grouping("group"))
        assertEquals(listOf("見る" to null, "観る" to "見る"), grouped.map { it.expression to it.spellingOf?.expression })
        assertEquals(listOf("to see" to listOf(0), "to look" to listOf(0)), grouped.first().glosses())
        // No grouping: each definition its own entry
        assertEquals(2, lookUp("見る", Grouping("split")).count { it.spellingOf == null })
        // By term: 日's readings together, as two headwords
        val day = lookUp("日", Grouping("term")).single()
        assertEquals(listOf("ひ", "にち"), day.headwords.map { it.reading })
        assertEquals(listOf("sun" to listOf(0), "day" to listOf(1)), day.glosses())
        assertEquals(2, lookUp("日", Grouping("group")).size)
    }

    @Test
    fun groupsRelatedTermsByTheMainDictionarysSequences() {
        // 観る shares 見る's sequence: a related headword; its identical definition comes once, for both.
        // Other's 見る joins by headword; its 観る only comes from a secondary search.
        val related = lookUp("見る", Grouping("merge", "JM", setOf("Other"))).single()
        assertEquals(listOf("見る" to true, "観る" to false), related.headwords.map { it.expression to it.primary })
        assertEquals(listOf("to see" to listOf(0, 1), "to look" to listOf(0), "to watch" to listOf(1)), related.glosses())
        val noSecondary = lookUp("見る", Grouping("merge", "JM")).single()
        assertEquals(listOf("to see" to listOf(0, 1), "to look" to listOf(0)), noSecondary.glosses())
        // Without a main dictionary, it groups term-reading pairs
        assertEquals(listOf("見る"), lookUp("見る", Grouping("merge")).single().headwords.map { it.expression })
    }

    @Test
    fun anEntryWithoutAReadingJoinsItsWord() {
        // Bunpro gives ざるを得ない its term as its reading, and 余り none; 生's two readings are two words in JM, 以下's one
        val store = object : DictionaryStore {
            fun entry(expression: String, reading: String, gloss: String, dictionary: String, sequence: Long, score: Int = 0) =
                TermEntry(expression, reading, "", "", score, """["$gloss"]""", sequence, "", dictionary, if (dictionary == "JM") 1 else 2)
            val terms = listOf(
                entry("ざるを得ない", "ざるをえない", "cannot help but", "JM", 300),
                entry("ざるを得ない", "ざるを得ない", "have no choice but", "Bunpro", -1),
                entry("余り", "あまり", "remainder", "JM", 301),
                entry("余り", "余り", "not very", "Bunpro", -1),
                entry("生", "なま", "raw", "JM", 302),
                entry("生", "せい", "life", "JM", 303),
                entry("生", "生", "a grammar point", "Bunpro", -1),
                entry("以下", "いげ", "below (rare)", "JM", 304),
                entry("以下", "いか", "below", "JM", 304, score = 1),
                entry("以下", "以下", "below or less", "Bunpro", -1),
            )
            override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }
            override fun findTermMeta(expressions: Collection<String>) = emptyList<TermMeta>()
            override fun findKanji(character: String) = emptyList<KanjiEntry>()
            override fun findTermsBySequence(dictionary: String, sequences: Collection<Long>) =
                terms.filter { it.dictionary == dictionary && it.sequence in sequences }
        }
        fun lookUp(text: String, grouping: Grouping) = Translator(store, { null }, { grouping }).lookUp(text, 0)!!.terms
        for (grouping in listOf(Grouping("group"), Grouping("merge", "JM"))) {
            val word = lookUp("ざるを得ない", grouping).single()
            assertEquals(listOf(Headword("ざるを得ない", "ざるをえない")), word.headwords)
            assertEquals(listOf("cannot help but" to listOf(0), "have no choice but" to listOf(0)), word.glosses())
            assertEquals(listOf("remainder", "not very"), lookUp("余り", grouping).single().glosses().map { it.first })
            // Which of 生's words Bunpro's is can't be told: a result of its own
            assertEquals(setOf("なま", "せい", "生"), lookUp("生", grouping).mapTo(HashSet()) { it.reading })
            // Readings of one word: the one scored highest (related terms, both are the result's headwords)
            val below = lookUp("以下", grouping).filter { "below or less" in it.glosses().map { g -> g.first } }.single()
            assertEquals(if (grouping.mode == "merge") setOf("いか", "いげ") else setOf("いか"), below.headwords.mapTo(HashSet()) { it.reading })
        }
        // By term, 生's Bunpro entry stays a headword of its own, ざるを得ない's doesn't
        assertEquals(listOf("なま", "せい", "生"), lookUp("生", Grouping("term")).single().headwords.map { it.reading })
        assertEquals(listOf("ざるをえない"), lookUp("ざるを得ない", Grouping("term")).single().headwords.map { it.reading })
    }

    @Test
    fun otherSpellingsFollowTheirWord() {
        // いつ finds 五 (another word) and 何時 (いつ's rare spelling, same sequence): 何時 moves up after いつ
        val store = object : DictionaryStore {
            fun entry(expression: String, gloss: String, score: Int, sequence: Long) =
                TermEntry(expression, "いつ", "", "", score, """["$gloss"]""", sequence, "", "JM", 1)
            val terms = listOf(entry("いつ", "when", 2, 300), entry("五", "five", 1, 301), entry("何時", "when", 0, 300))
            override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }
            override fun findTermMeta(expressions: Collection<String>) = emptyList<TermMeta>()
            override fun findKanji(character: String) = emptyList<KanjiEntry>()
            override fun termDictionaryTitles() = listOf("JM")
        }
        val terms = Translator(store).lookUp("いつ", 0)!!.terms
        assertEquals(listOf("いつ" to null, "何時" to "いつ", "五" to null), terms.map { it.expression to it.spellingOf?.expression })
    }

    @Test
    fun spellingsTheTextDoesNotMatchFollowTheirWord() {
        // Jitendex lists 足が付く as a form of 足がつく, with its sequence: 足がついた finds it after
        // 足がつく, as found the same way, with Other's 足が付く too; not 足 (another reading)
        val store = object : DictionaryStore {
            fun entry(expression: String, reading: String, sequence: Long, dictionary: String = "JM") =
                TermEntry(expression, reading, "", "v5", 0, """["$expression $dictionary"]""", sequence, "", dictionary, if (dictionary == "JM") 1 else 2)
            val terms = listOf(
                entry("足がつく", "あしがつく", 7), entry("足が付く", "あしがつく", 7), entry("足", "あし", 7),
                entry("足が付く", "あしがつく", 1, "Other"), entry("足", "あし", 8),
            )
            override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }
            override fun findTermsBySequence(dictionary: String, sequences: Collection<Long>) = terms.filter { it.dictionary == dictionary && it.sequence in sequences }
            override fun findTermMeta(expressions: Collection<String>) = emptyList<TermMeta>()
            override fun findKanji(character: String) = emptyList<KanjiEntry>()
            override fun termDictionaryTitles() = listOf("JM", "Other")
        }
        val terms = Translator(store).lookUp("足がついた", 0)!!.terms
        assertEquals(listOf("足がつく" to null, "足が付く" to "足がつく", "足" to null), terms.map { it.expression to it.spellingOf?.expression })
        val spelling = terms[1]
        assertEquals("足がついた", spelling.source)
        assertEquals(terms[0].inflections, spelling.inflections)
        assertEquals(listOf("JM", "Other"), spelling.entries.map { it.dictionary })
        // Grouping related terms makes it a headword instead
        val related = Translator(store, grouping = { Grouping("merge", "JM") }).lookUp("足がついた", 0)!!.terms
        assertTrue("足が付く" in related.first().headwords.map { it.expression })
        assertTrue(related.all { it.spellingOf == null })
    }

    @Test
    fun onlyTheSpellingsDictionarysEntriesAreSpellings() {
        // Jitendex has 撒く alone and 蒔く, 播く as one word; 漢検 gives its まく entry of 撒く, 蒔く, 播く one
        // sequence, as homophones, which aren't spellings of 撒く. Babylon's entries have no readings.
        val store = object : DictionaryStore {
            fun entry(expression: String, reading: String, sequence: Long, dictionary: String) =
                TermEntry(expression, reading, "", "v5", 0, """["$expression $dictionary"]""", sequence, "", dictionary, listOf("Kanken", "Jitendex", "Babylon").indexOf(dictionary))
            val terms = listOf(
                entry("撒く", "まく", 582300000, "Kanken"), entry("蒔く", "まく", 582300000, "Kanken"), entry("播く", "まく", 582300000, "Kanken"),
                entry("撒く", "まく", 1303400, "Jitendex"), entry("蒔く", "まく", 2611890, "Jitendex"), entry("播く", "まく", 2611890, "Jitendex"),
                entry("撒く", "撒く", 164766, "Babylon").copy(rules = ""), entry("蒔く", "蒔く", 195082, "Babylon").copy(rules = ""),
            )
            override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }
            override fun findTermsBySequence(dictionary: String, sequences: Collection<Long>) = terms.filter { it.dictionary == dictionary && it.sequence in sequences }
            override fun findTermMeta(expressions: Collection<String>) = emptyList<TermMeta>()
            override fun findKanji(character: String) = emptyList<KanjiEntry>()
            // 漢検 comes first, but it isn't a word dictionary: Jitendex tells spellings
            override fun termDictionaryTitles() = listOf("Kanken", "Jitendex", "Babylon")
        }
        val kinds = mapOf("Kanken" to DictionaryKind.GRAMMAR)
        fun lookUp(text: String, grouping: Grouping = Grouping()) = Translator(store, { null }, { grouping }, { kinds }).lookUp(text, 0)!!
        // 撒く: one result, every dictionary's 撒く in it, Babylon's once; no other forms
        val scatter = lookUp("撒く")
        assertEquals(listOf("撒く"), scatter.terms.map { it.expression })
        assertEquals(listOf("Kanken", "Jitendex", "Babylon"), scatter.terms.single().entries.map { it.dictionary })
        assertEquals(emptyList<String>(), scatter.otherForms(0))
        // 蒔く: 播く follows it, Jitendex's spelling of it, with its 漢検 entry
        val sow = lookUp("蒔く")
        assertEquals(listOf("蒔く" to null, "播く" to "蒔く"), sow.terms.map { it.expression to it.spellingOf?.expression })
        assertEquals(listOf("播く"), sow.otherForms(0))
        assertEquals(listOf("Kanken", "Jitendex"), sow.terms[1].entries.map { it.dictionary })
        // The main dictionary tells them if one is set: 漢検 makes 撒く's homophones its spellings then
        assertEquals(listOf("蒔く", "播く"), lookUp("撒く", Grouping("group", "Kanken")).otherForms(0))
        // None if no dictionary says what its terms are
        assertTrue(Translator(object : DictionaryStore by store { override fun termDictionaryTitles() = emptyList<String>() }).lookUp("蒔く", 0)!!.terms.size == 1)
    }

    @Test
    fun anEntryWithoutAReadingJoinsTheReadingItsDefinitionGives() {
        // Babylon's 迫る says it's read せまる; JM has 迫る as せまる and as せる, two words here, and 上 as うえ and かみ
        val store = object : DictionaryStore {
            fun entry(expression: String, reading: String, gloss: String, dictionary: String, sequence: Long) =
                TermEntry(expression, reading, "", "", 0, """["$gloss"]""", sequence, "", dictionary, if (dictionary == "JM") 1 else 2, id = sequence)
            val terms = listOf(
                entry("迫る", "せまる", "to approach", "JM", 1),
                entry("迫る", "せる", "to compete", "JM", 2),
                entry("迫る", "迫る", "v. (Alt=逼る, Hira=せまる) draw near", "Babylon", 10),
                entry("上", "うえ", "above", "JM", 3),
                entry("上", "かみ", "upper part", "JM", 4),
                entry("上", "上", "n. upper", "Babylon", 11),
            )
            override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }.map { it.copy(glossary = "") }
            override fun withGlossaries(entries: List<TermEntry>) = entries.map { e -> terms.first { it.id == e.id } }
            override fun findTermMeta(expressions: Collection<String>) = emptyList<TermMeta>()
            override fun findKanji(character: String) = emptyList<KanjiEntry>()
            override fun termDictionaryTitles() = listOf("JM", "Babylon")
        }
        val near = Translator(store).lookUp("迫る", 0)!!.terms
        assertEquals(listOf("to approach", "v. (Alt=逼る, Hira=せまる) draw near"), near.single { it.reading == "せまる" }.glosses().map { it.first })
        assertEquals(setOf("せまる", "せる"), near.mapTo(HashSet()) { it.reading })
        // Without a hint, which word it is can't be told: a result of its own
        assertEquals(setOf("うえ", "かみ", "上"), Translator(store).lookUp("上", 0)!!.terms.mapTo(HashSet()) { it.reading })
    }

    @Test
    fun aReadingInKatakanaJoinsTheSameInHiraganaUnlessJitendexHasBoth() {
        // Babylon reads 寿司 スシ, Jitendex すし; Jitendex has 煙草 as たばこ and as タバコ, Babylon as タバコ too
        val store = object : DictionaryStore {
            fun entry(expression: String, reading: String, dictionary: String, sequence: Long) =
                TermEntry(expression, reading, "", "", 0, """["$expression $reading $dictionary"]""", sequence, "", dictionary, if (dictionary == "Jitendex") 1 else 2)
            val terms = listOf(
                entry("寿司", "すし", "Jitendex", 1), entry("寿司", "スシ", "Babylon", 10),
                entry("煙草", "たばこ", "Jitendex", 2), entry("煙草", "タバコ", "Jitendex", 2), entry("煙草", "タバコ", "Babylon", 11),
            )
            override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }
            override fun findTermsBySequence(dictionary: String, sequences: Collection<Long>) = terms.filter { it.dictionary == dictionary && it.sequence in sequences }
            override fun findTermMeta(expressions: Collection<String>) = emptyList<TermMeta>()
            override fun findKanji(character: String) = emptyList<KanjiEntry>()
            override fun termDictionaryTitles() = listOf("Jitendex", "Babylon")
        }
        for (grouping in listOf(Grouping("group"), Grouping("term"), Grouping("merge", "Jitendex"))) {
            val sushi = Translator(store, { null }, { grouping }).lookUp("寿司", 0)!!.terms.single()
            assertEquals(grouping.mode, listOf(Headword("寿司", "すし")), sushi.headwords)
            assertEquals(grouping.mode, listOf("Jitendex", "Babylon"), sushi.entries.map { it.dictionary })
        }
        // Jitendex's readings stay as they were: two results by term and reading, Babylon's with タバコ
        val tobacco = Translator(store).lookUp("煙草", 0)!!.terms
        assertEquals(setOf("たばこ" to listOf("Jitendex"), "タバコ" to listOf("Jitendex", "Babylon")), tobacco.mapTo(HashSet()) { it.reading to it.entries.map { e -> e.dictionary } })
        assertEquals(listOf("たばこ", "タバコ"), Translator(store, { null }, { Grouping("term") }).lookUp("煙草", 0)!!.terms.single().headwords.map { it.reading })
    }

    @Test
    fun readsTheReadingsBabylonsDefinitionsGive() {
        assertEquals(setOf("せまる"), Yomitan.readingHints("""["v. (Alt=逼る, Hira=せまる) draw near, get near"]"""))
        assertEquals(setOf("うえかわ", "かみかわ"), Yomitan.readingHints("""["n. (Alt=カミカワ, Hira=うえかわ,かみかわ, Kanji=上川) Uekawa"]"""))
        assertEquals(setOf("あかつめくさ"), Yomitan.readingHints("""["n. (Hira=あかつめくさ, Kata=アカツメクサ) clover"]"""))
        assertEquals(emptySet<String>(), Yomitan.readingHints("""["adv. (Hira=2れつじゅうたいで) in double file"]"""))
        assertEquals(emptySet<String>(), Yomitan.readingHints("""["n. (Medicine) hepatitis B"]"""))
    }

    @Test
    fun aDictionaryNumberingAllItsTermsTheSameDoesNotMakeThemSpellings() {
        // 和独辞典 gives every term sequence 0 (and no parts of speech): 擦る and 知る aren't other
        // spellings of する for it, so they're results of their own, sorted as such
        val store = object : DictionaryStore {
            fun entry(expression: String, reading: String) = TermEntry(expression, reading, "", "", 0, """["$expression"]""", 0, "", "Wadoku", 1)
            val terms = listOf(entry("擦る", "する"), entry("する", "する"), entry("知る", "しる"))
            override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }
            override fun findTermMeta(expressions: Collection<String>) = emptyList<TermMeta>()
            override fun findKanji(character: String) = emptyList<KanjiEntry>()
            override fun unnumberedDictionaries() = setOf("Wadoku")
        }
        val options = DictionaryOptions(partsOfSpeechFilterOff = setOf("Wadoku"))
        val terms = Translator(store, { null }, { Grouping() }) { options }.lookUp("しました", 0)!!.terms
        assertEquals("する", terms.first().expression)
        assertEquals(setOf("する", "擦る", "知る"), terms.mapTo(HashSet()) { it.expression })
        assertTrue(terms.all { it.spellingOf == null })
    }

    @Test
    fun partOfSpeechFilteringCanBeTurnedOffPerDictionary() {
        // A dictionary without parts of speech: 食べた deinflects to 食べる, which it doesn't say is a verb
        val store = object : DictionaryStore {
            val terms = listOf(TermEntry("食べる", "たべる", "", "", 0, """["to eat"]""", 0, "", "NoPos", 1))
            override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }
            override fun findTermMeta(expressions: Collection<String>) = emptyList<TermMeta>()
            override fun findKanji(character: String) = emptyList<KanjiEntry>()
        }
        assertTrue(Translator(store).lookUp("食べた", 0)!!.terms.none { it.expression == "食べる" })
        val unfiltered = Translator(store, { null }, { Grouping() }) { DictionaryOptions(partsOfSpeechFilterOff = setOf("NoPos")) }.lookUp("食べた", 0)!!
        assertEquals("食べる", unfiltered.terms.first().expression)
        assertEquals("食べた", unfiltered.terms.first().source)
    }

    @Test
    fun readsTheGlossariesOfTheShownResultsOnly() {
        // Two entries alike but for their glossaries (and rows): both stay, each with its own glossary.
        val store = object : DictionaryStore {
            val glossaries = mapOf(1L to """["cat"]""", 2L to """["kitty"]""", 3L to """["to write"]""")
            val terms = listOf(
                TermEntry("猫", "ねこ", "", "", 0, "", 0, "", "Lazy", 1, id = 1),
                TermEntry("猫", "ねこ", "", "", 0, "", 0, "", "Lazy", 1, id = 2),
                TermEntry("書く", "かく", "", "v5", 0, "", 0, "", "Lazy", 1, id = 3),
            )
            val asked = mutableListOf<Long>()
            override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }
            override fun findTermMeta(expressions: Collection<String>) = emptyList<TermMeta>()
            override fun findKanji(character: String) = emptyList<KanjiEntry>()
            override fun withGlossaries(entries: List<TermEntry>) = entries.map { e ->
                asked += e.id
                e.copy(glossary = glossaries.getValue(e.id))
            }
        }
        val cat = Translator(store).lookUp("猫", 0)!!.terms.single()
        assertEquals(listOf("cat", "kitty"), cat.definitions.flatMap { Yomitan.glossaryItems(it.entry.glossary) })
        // 書く wasn't matched, so its glossary wasn't read
        assertEquals(listOf(1L, 2L), store.asked)
        store.asked.clear()
        assertEquals("猫", Translator(store).lookUp("猫", 0, definitions = false)!!.terms.single().expression)
        assertTrue(store.asked.isEmpty())
    }

    /** A dictionary with forms of other words, as wty's (their glossaries read only when asked for) */
    private val withForms = object : DictionaryStore {
        val full = listOf(
            TermEntry("痛い", "いたい", "", "adj-i", 0, """["painful"]""", 1, "", "Wty", 1, id = 1),
            TermEntry("痛く", "痛く", "non-lemma", "adj-i", 0, """[["痛い", ["adverbial"]], ["痛い", ["continuative stem"]]]""", 2, "", "Wty", 1, id = 2),
            TermEntry("國", "くに", "non-lemma", "", 0, """[["国", ["alternative kanji kyūjitai"]], "country (old spelling)"]""", 3, "", "Wty", 1, id = 3),
            TermEntry("国", "くに", "", "", 0, """["country"]""", 4, "", "Wty", 1, id = 4),
            TermEntry("国", "くに", "", "", 0, """["country (Other)"]""", 5, "", "Other", 2, id = 5),
        )
        val asked = mutableListOf<Long>()
        override fun findTerms(forms: Collection<String>) = full.filter { it.expression in forms || it.reading in forms }.map { it.copy(glossary = "") }
        override fun findTermMeta(expressions: Collection<String>) = emptyList<TermMeta>()
        override fun findKanji(character: String) = emptyList<KanjiEntry>()
        override fun dictionariesWithForms() = setOf("Wty")
        override fun withGlossaries(entries: List<TermEntry>) = entries.map { e ->
            if (e.glossary.isNotEmpty()) e else full.first { it.id == e.id }.also { asked += it.id }
        }
    }

    @Test
    fun formsOfOtherWordsFindThoseWords() {
        val terms = Translator(withForms).lookUp("國", 0)!!.terms
        // 國 with its own definition only; 国 found through it, after it, with how
        assertEquals(listOf("國", "国"), terms.map { it.expression })
        assertEquals(listOf("""["country (old spelling)"]"""), terms[0].entries.map { it.glossary })
        assertEquals(listOf("alternative kanji kyūjitai"), terms[1].inflections)
        assertEquals(listOf("""["country"]""", """["country (Other)"]"""), terms[1].entries.map { it.glossary })
        // To tell forms apart, only the glossaries of the dictionary that has them are read
        withForms.asked.clear()
        Translator(withForms).lookUp("國", 0, definitions = false)
        assertEquals(listOf(3L, 4L), withForms.asked)
    }

    @Test
    fun anEntryThatIsOnlyFormsIsNoResult() {
        val terms = Translator(withForms).lookUp("痛く", 0)!!.terms
        assertEquals(listOf("痛い"), terms.map { it.expression })
        // Deinflected by Hiroi first (痛く → 痛い), which has fewer steps than the dictionary's two forms
        assertEquals(listOf("""["painful"]"""), terms.single().entries.map { it.glossary })
    }

    @Test
    fun aFormFindsOnlyTheWordItIsAFormOf() {
        val store = object : DictionaryStore {
            val terms = listOf(
                TermEntry("して", "して", "non-lemma", "v", 0, """[["する", ["conjunctive form"]]]""", 1, "", "Wty", 2),
                TermEntry("すれば", "すれば", "non-lemma", "v", 0, """[["する", ["provisional"]]]""", 2, "", "Wty", 2),
                TermEntry("する", "する", "", "vs", 0, """["to do"]""", 3, "", "Words", 1),
                TermEntry("刷る", "する", "", "v5", 0, """["to print"]""", 4, "", "Words", 1),
                // 大辞泉's 擦る, under its reading; 和独辞典's, without rules
                TermEntry("する", "", "", "v5", 0, """["こする"]""", 5, "", "Kokugo", 3),
                TermEntry("する", "する", "", "", 0, """["reiben"]""", 6, "", "Rules", 4),
            )
            override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }
            override fun findTermMeta(expressions: Collection<String>) = emptyList<TermMeta>()
            override fun findKanji(character: String) = emptyList<KanjiEntry>()
            override fun dictionariesWithForms() = setOf("Wty")
        }
        fun results(text: String) = Translator(store).lookUp(text, 0)!!.terms.map { t -> t.expression to t.entries.map { it.glossary } }
        // して is a form of the verb する: 刷る, 擦る and する without rules aren't, though read the same
        val doing = listOf("する" to listOf("""["to do"]"""))
        assertEquals(doing, results("してる"))
        assertEquals(doing, results("して"))
        // すれば can be 刷る's and 擦る's too
        assertEquals(listOf("する", "する", "刷る"), results("すれば").map { it.first })
    }

    @Test
    fun formsAreLeftAloneWithUseDeinflectionsOff() {
        val translator = Translator(withForms, options = { DictionaryOptions(deinflectionsOff = setOf("Wty")) })
        assertEquals(listOf("國"), translator.lookUp("國", 0)!!.terms.map { it.expression })
    }

    /** A store with a word dictionary and a name dictionary (JMnedict) */
    private val withNames = object : DictionaryStore by store {
        val terms = listOf(
            term("春", "はる", ""),
            term("田", "た", ""),
            TermEntry("春", "はる", "fem", "", 0, """["Haru"]""", 0, "", "Names", 2),
            TermEntry("田中", "たなか", "surname", "", 0, """["Tanaka"]""", 0, "", "Names", 2),
        )

        override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }
    }

    @Test
    fun namesShowOnlyWhereNoWordMatchesAsMuch() {
        val translator = Translator(withNames, kinds = { mapOf("Names" to DictionaryKind.NAMES) })
        // 春 is a word, not the name Haru
        assertEquals(listOf("Test"), translator.lookUp("春が", 0)!!.terms.flatMap { t -> t.entries.map { it.dictionary } })
        // No word is 田中: the name comes first, the word 田 after it
        assertEquals(listOf("田中", "田"), translator.lookUp("田中さん", 0)!!.terms.map { it.expression })
        // As words, names are results as any other
        assertEquals(setOf("Test", "Names"), Translator(withNames).lookUp("春が", 0)!!.terms.flatMap { t -> t.entries.map { it.dictionary } }.toSet())
    }

    @Test
    fun readsAsManyCharactersAsTheScanLengthSays() {
        fun first(length: Int) = Translator(store, options = { DictionaryOptions(scanLength = length) }).lookUp("食べ物を", 0)?.terms?.first()?.expression
        assertEquals("食べ物", first(3))
        // 食べ alone deinflects to 食べる
        assertEquals("食べる", first(2))
        assertNull(Translator(store, options = { DictionaryOptions(scanLength = 1) }).lookUp("食べ物", 0)?.terms?.firstOrNull())
        // A word longer than it isn't found
        assertEquals("Ｔシャツ", Translator(variants, options = { DictionaryOptions(scanLength = 4) }).lookUp("Tシャツ", 0)?.terms?.first()?.expression)
        assertNull(Translator(variants, options = { DictionaryOptions(scanLength = 3) }).lookUp("Tシャツ", 0))
    }

    @Test
    fun showsAtMostTheMaximumNumberOfResults() {
        fun count(max: Int) = Translator(store, options = { DictionaryOptions(maxResults = max) }).lookUp("書く", 0)!!.terms.size
        assertEquals(2, count(32))
        assertEquals(1, count(1))
    }

    @Test
    fun archaicVerbsFormsFindThem() {
        // As Jitendex has them: 死す with a する verb's rules, おじゃる and 恐る without rules
        val archaic = object : DictionaryStore by store {
            val terms = listOf(
                term("死す", "しす", "vs"),
                term("死ぬ", "しぬ", "v5"),
                term("おじゃる", "おじゃる", ""),
                term("恐る", "おそる", ""),
                term("或る", "ある", ""),
                term("在る", "ある", "v5"),
            )

            override fun findTerms(forms: Collection<String>) = terms.filter { it.expression in forms || it.reading in forms }
        }
        val translator = Translator(archaic)
        fun first(text: String) = translator.lookUp(text, 0)?.terms?.firstOrNull()
        assertEquals("死す", first("死せず")?.expression)
        assertEquals(listOf("-ず"), first("死せず")?.inflections)
        assertEquals("死す", first("死すれば")?.expression)
        assertEquals("おじゃる", first("おじゃらぬ")?.expression)
        assertEquals("恐る", first("恐らず")?.expression)
        // ある's past is 在る's, not the pre-noun 或る's
        assertEquals(listOf("在る"), translator.lookUp("あった", 0)!!.terms.map { it.expression })
    }
}
