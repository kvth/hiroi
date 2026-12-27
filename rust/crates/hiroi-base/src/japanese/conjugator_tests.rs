use std::collections::HashMap;

use super::*;
use crate::japanese::deinflector;

fn table_with(expression: &str, reading: &str, rules: &str, parts_of_speech: &str, suru: bool) -> Conjugations {
    let mut tables = conjugate(expression, reading, &[rules], &[parts_of_speech], suru);
    assert_eq!(1, tables.len(), "{expression}");
    tables.remove(0)
}

fn table(expression: &str, reading: &str, rules: &str) -> Conjugations {
    table_with(expression, reading, rules, "", false)
}

fn texts(cell: &[Form]) -> String {
    cell.iter().map(|f| f.text.as_str()).collect::<Vec<_>>().join("・")
}

/// Each row's cells as text: "Past: 書いた | 書かなかった | 書きました | 書きませんでした"
fn lines(c: &Conjugations) -> Vec<String> {
    c.rows
        .iter()
        .map(|row| {
            let cells = [&row.affirmative, &row.negative, &row.polite_affirmative, &row.polite_negative]
                .map(|cell| texts(cell))
                .join(" | ");
            format!("{}: {}", row.name, cells.trim_end_matches([' ', '|']))
        })
        .collect()
}

fn row(c: &Conjugations, name: &str) -> String {
    let prefix = format!("{name}: ");
    lines(c)
        .into_iter()
        .find(|l| l.starts_with(&prefix))
        .unwrap()
        .strip_prefix(&prefix)
        .unwrap()
        .to_string()
}

fn before_bar(s: &str) -> &str {
    s.split(" |").next().unwrap()
}

#[test]
fn conjugates_a_godan_verb() {
    let kaku = table("書く", "かく", "v5");
    assert_eq!("godan verb", kaku.kind);
    assert_eq!(
        vec![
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
        ],
        lines(&kaku),
    );
    // Each form in kana too
    assert_eq!(
        vec!["かいた"],
        kaku.rows[1].affirmative.iter().map(|f| f.kana.as_str()).collect::<Vec<_>>()
    );
}

#[test]
fn conjugates_each_godan_ending() {
    let past = [
        ("買う", "買った"),
        ("泳ぐ", "泳いだ"),
        ("話す", "話した"),
        ("待つ", "待った"),
        ("死ぬ", "死んだ"),
        ("遊ぶ", "遊んだ"),
        ("読む", "読んだ"),
        ("帰る", "帰った"),
    ];
    for (verb, ta) in past {
        assert_eq!(ta, before_bar(&row(&table(verb, verb, "v5"), "Past")), "{verb}");
    }
    assert_eq!(
        "買わない",
        row(&table("買う", "かう", "v5"), "Present").split(" | ").nth(1).unwrap()
    );
    // す verbs: 話させられる, not 話さされる
    assert_eq!(
        "話させられる",
        before_bar(&row(&table("話す", "はなす", "v5"), "Causative-passive"))
    );
}

#[test]
fn conjugates_an_ichidan_verb() {
    let taberu = table("食べる", "たべる", "v1");
    assert_eq!("ichidan verb", taberu.kind);
    assert_eq!("食べた | 食べなかった | 食べました | 食べませんでした", row(&taberu, "Past"));
    assert_eq!(
        "食べろ | 食べるな | 食べてください | 食べないでください",
        row(&taberu, "Imperative")
    );
    assert_eq!(
        "食べられる | 食べられない | 食べられます | 食べられません",
        row(&taberu, "Potential")
    );
    assert_eq!(
        "食べさせられる | 食べさせられない | 食べさせられます | 食べさせられません",
        row(&taberu, "Causative-passive")
    );
    assert_eq!(
        "くれ | くれるな | くれてください | くれないでください",
        row(&table("くれる", "くれる", "v1"), "Imperative")
    );
}

#[test]
fn conjugates_the_irregular_verbs() {
    assert_eq!(
        "行った | 行かなかった | 行きました | 行きませんでした",
        row(&table("行く", "いく", "v5"), "Past")
    );
    assert_eq!("行って | 行かないで・行かなくて", row(&table("行く", "ゆく", "v5"), "て-form"));
    assert_eq!("godan verb, irregular", table("行く", "いく", "v5").kind);
    // 引く isn't 行く
    assert_eq!("引いた", before_bar(&row(&table("引く", "ひく", "v5"), "Past")));
    let aru = table("ある", "ある", "v5");
    assert_eq!("ある | ない | あります | ありません", row(&aru, "Present"));
    assert_eq!("あった | なかった | ありました | ありませんでした", row(&aru, "Past"));
    assert!(lines(&aru).iter().all(|l| !l.starts_with("Potential") && !l.starts_with("Passive")));
    assert_eq!(
        "ください | くださるな | くださってください | くださらないでください",
        row(&table("くださる", "くださる", "v5"), "Imperative")
    );
    assert_eq!(
        "いらっしゃる | いらっしゃらない | いらっしゃいます | いらっしゃいません",
        row(&table("いらっしゃる", "いらっしゃる", "v5"), "Present")
    );
    assert_eq!(
        "いらっしゃりたい | いらっしゃりたくない",
        row(&table("いらっしゃる", "いらっしゃる", "v5"), "Want to (たい)")
    );
    assert_eq!(
        "問うた | 問わなかった | 問いました | 問いませんでした",
        row(&table("問う", "とう", "v5"), "Past")
    );

    let kuru = table("来る", "くる", "vk");
    assert_eq!("来る | 来ない | 来ます | 来ません", row(&kuru, "Present"));
    assert_eq!(
        vec!["くる", "こない", "きます", "きません"],
        kuru.rows[0].forms().into_iter().map(|f| f.kana).collect::<Vec<_>>()
    );
    assert_eq!("来い | 来るな | 来てください | 来ないでください", row(&kuru, "Imperative"));
    assert_eq!("くれば | こなければ", row(&table("くる", "くる", "vk"), "ば-conditional"));
    // 来る read きたる is a godan verb
    assert_eq!("来った", before_bar(&row(&table("来る", "きたる", "v5"), "Past")));

    assert_eq!(
        "信じた | 信じなかった | 信じました | 信じませんでした",
        row(&table("信ずる", "しんずる", "vz"), "Past")
    );
    assert_eq!("信ずれば | 信じなければ", row(&table("信ずる", "しんずる", "vz"), "ば-conditional"));
}

#[test]
fn conjugates_suru_verbs_and_nouns() {
    let suru = table("する", "する", "vs");
    assert_eq!("する | しない | します | しません", row(&suru, "Present"));
    assert_eq!("できる | できない | できます | できません", row(&suru, "Potential"));
    assert_eq!("しろ | するな | してください | しないでください", row(&suru, "Imperative"));
    // The noun, by Jitendex's part of speech, JMdict's tag, or because it was found as 勉強した
    for benkyou in [
        table_with("勉強", "べんきょう", "", "noun or participle which takes the aux. verb suru", false),
        table_with("勉強", "べんきょう", "", "n vs vt", false),
        table_with("勉強", "べんきょう", "", "", true),
    ] {
        assert_eq!("する verb", benkyou.kind);
        assert_eq!("勉強する | 勉強しない | 勉強します | 勉強しません", row(&benkyou, "Present"));
        assert_eq!(
            "勉強できる | 勉強できない | 勉強できます | 勉強できません",
            row(&benkyou, "Potential")
        );
    }
    // 愛する goes like 愛す
    let aisuru = table_with("愛する", "あいする", "vs", "suru verb - special class", false);
    assert_eq!("する verb, special", aisuru.kind);
    assert_eq!("愛する | 愛さない | 愛します | 愛しません", row(&aisuru, "Present"));
    assert_eq!("愛せる | 愛せない | 愛せます | 愛せません", row(&aisuru, "Potential"));
    assert_eq!("愛すれば | 愛さなければ", row(&aisuru, "ば-conditional"));
}

#[test]
fn conjugates_i_adjectives() {
    let takai = table("高い", "たかい", "adj-i");
    assert_eq!("い-adjective", takai.kind);
    assert_eq!(
        vec![
            "Present: 高い | 高くない | 高いです | 高くないです",
            "Past: 高かった | 高くなかった | 高かったです | 高くなかったです",
            "て-form: 高くて | 高くなくて",
            "Adverb: 高く",
            "ば-conditional: 高ければ | 高くなければ",
            "たら-conditional: 高かったら | 高くなかったら",
            "Seems (そう): 高そう | 高くなさそう",
            "Noun (さ): 高さ",
        ],
        lines(&takai),
    );
    // いい goes like よい; Jitendex gives it no rules, only its part of speech
    let kakkoii = table_with("格好いい", "かっこいい", "", "adjective (keiyoushi) - yoi/ii class", false);
    assert_eq!(
        "格好いい | 格好よくない | 格好いいです | 格好よくないです",
        row(&kakkoii, "Present")
    );
    assert_eq!("格好よさそう", before_bar(&row(&kakkoii, "Seems (そう)")));
    assert_eq!(
        "良かった | 良くなかった | 良かったです | 良くなかったです",
        row(&table("良い", "よい", "adj-i"), "Past")
    );
    // かわいい isn't いい
    assert_eq!(
        "かわいくない",
        row(&table("かわいい", "かわいい", "adj-i"), "Present").split(" | ").nth(1).unwrap()
    );
}

#[test]
fn conjugates_na_adjectives() {
    // Jitendex's part of speech, or JMdict's tag
    for shizuka in [
        table_with("静か", "しずか", "", "adjectival nouns or quasi-adjectives (keiyodoshi)", false),
        table_with("静か", "しずか", "", "adj-na", false),
    ] {
        assert_eq!("な-adjective", shizuka.kind);
        assert_eq!(
            vec![
                "Present: 静かだ | 静かじゃない・静かではない | 静かです | 静かじゃありません・静かではありません",
                "Past: 静かだった | 静かじゃなかった | 静かでした | 静かじゃありませんでした",
                "て-form: 静かで | 静かじゃなくて",
                "Before a noun: 静かな",
                "Adverb: 静かに",
                "ば-conditional: 静かなら | 静かじゃなければ",
                "たら-conditional: 静かだったら | 静かじゃなかったら",
                "Seems (そう): 静かそう | 静かじゃなさそう",
            ],
            lines(&shizuka),
        );
        assert_eq!(
            vec!["しずかだった"],
            shizuka.rows[1].affirmative.iter().map(|f| f.kana.as_str()).collect::<Vec<_>>()
        );
    }
}

#[test]
fn a_noun_thats_both_a_suru_verb_and_a_na_adjective_has_both_in_the_order_of_its_parts_of_speech() {
    let kinds = |parts_of_speech: &str, suru: bool| {
        conjugate("心配", "しんぱい", &[""], &[parts_of_speech], suru)
            .into_iter()
            .map(|c| c.kind)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        vec!["な-adjective", "する verb"],
        kinds(
            "adjectival nouns or quasi-adjectives (keiyodoshi), noun (common) (futsuumeishi), noun or participle which takes the aux. verb suru",
            false
        )
    );
    assert_eq!(vec!["する verb", "な-adjective"], kinds("n vs adj-na", false));
    // Found as 心配した: the する verb first
    assert_eq!(vec!["する verb", "な-adjective"], kinds("adj-na n vs", true));
}

fn more_map(c: &Conjugations, with_negative: bool) -> HashMap<String, String> {
    c.more
        .iter()
        .map(|r| {
            let forms: Vec<Form> = if with_negative {
                r.affirmative.iter().chain(&r.negative).cloned().collect()
            } else {
                r.affirmative.clone()
            };
            (r.name.clone(), texts(&forms))
        })
        .collect()
}

#[test]
fn has_more_forms_folded() {
    let more = more_map(&table("読む", "よむ", "v5"), true);
    let get = |name: &str| more.get(name).map(String::as_str);
    assert_eq!(Some("読んでいる・読んでいない"), get("Progressive (ている)"));
    assert_eq!(Some("読んでしまう・読んじゃう・読んじまう"), get("Completed (てしまう)"));
    assert_eq!(Some("読んでおく・読んどく"), get("In advance (ておく)"));
    assert_eq!(
        Some("読んではいけない・読んではならない・読んではだめ・読んじゃだめ"),
        get("Mustn't (てはいけない)")
    );
    assert_eq!(
        Some("読まなければならない・読まなければいけない・読まなくてはならない・読まなくてはいけない・読まなきゃ・読まなくちゃ"),
        get("Must (なければならない)")
    );
    assert_eq!(
        Some("読んでもいい・読んでもかまわない・読まなくてもいい・読まなくていい"),
        get("May (てもいい)")
    );
    // Akebi's forms besides: the ます-stem's, the plain form's, regrets and suggestions
    assert_eq!(Some("読みはしない・読みやしない"), get("Won't at all (はしない)"));
    assert_eq!(Some("読みがち"), get("Tends to (がち)"));
    assert_eq!(Some("読み方"), get("Way of (方)"));
    assert_eq!(Some("読みに行く"), get("Go to (に行く)"));
    assert_eq!(Some("読みやがる"), get("Rude (やがる)"));
    assert_eq!(Some("読みまして"), get("Polite て-form (まして)"));
    assert_eq!(Some("読みましたら・読みますれば"), get("Polite conditional (ましたら)"));
    assert_eq!(Some("読むの・読むこと・読まないの・読まないこと"), get("Nominalized (の・こと)"));
    assert_eq!(Some("読むと・読まないと"), get("When (と)"));
    assert_eq!(Some("読むそうだ・読まないそうだ"), get("I hear (そうだ)"));
    assert_eq!(Some("読むらしい・読まないらしい"), get("Apparently (らしい)"));
    assert_eq!(Some("読むことがある・読まないことがある"), get("Sometimes (ことがある)"));
    assert_eq!(Some("読むが早いか"), get("As soon as (が早いか)"));
    assert_eq!(Some("読んだことがある・読んだことがない"), get("Have done (たことがある)"));
    assert_eq!(Some("読んだらどう・読んではどう"), get("How about (たらどう)"));
    assert_eq!(Some("読んでよかった・読まなくてよかった"), get("Glad (てよかった)"));
    assert_eq!(Some("読めばよかった・読まなければよかった"), get("Should have (ばよかった)"));
    assert_eq!(Some("読みな"), get("Command, casual (な)"));
    assert_eq!(Some("読みやすい"), get("Easy to (やすい)"));
    assert_eq!(Some("読ます"), get("Causative, short"));
    // Only ichidan verbs and 来る have it
    assert_eq!(None, get("Potential, casual (ら抜き)"));
    assert_eq!(
        Some("食べれる・食べれない".to_string()),
        more_map(&table("食べる", "たべる", "v1"), true).remove("Potential, casual (ら抜き)")
    );
    assert_eq!(
        vec!["勉強せずに"],
        table_with("勉強", "べんきょう", "", "", true)
            .more
            .iter()
            .find(|r| r.name == "Without (ずに)")
            .unwrap()
            .affirmative
            .iter()
            .map(|f| f.text.as_str())
            .collect::<Vec<_>>()
    );
    // The forms you meet reading
    assert_eq!(Some("読まず・読まぬ"), get("Negative, classical (ず・ぬ)"));
    assert_eq!(Some("読まん"), get("Negative, casual (ん)"));
    assert_eq!(Some("読みなさい"), get("Command, polite (なさい)"));
    assert_eq!(Some("読まなかろう"), get("Probably not (なかろう)"));
    assert_eq!(Some("読んであげる"), get("For someone (てあげる)"));
    assert_eq!(Some("読んでくる"), get("Coming (てくる)"));
    assert_eq!(Some("読んだばかり"), get("Just did (たばかり)"));
    assert_eq!(Some("読むべき"), get("Should (べき)"));
    // Godan verbs' written command is their imperative; ichidan verbs and する have their own
    assert_eq!(None, get("Command, written (よ)"));
    let taberu = more_map(&table("食べる", "たべる", "v1"), false);
    assert_eq!(Some("食べよ"), taberu.get("Command, written (よ)").map(String::as_str));
    let benkyou = more_map(&table_with("勉強", "べんきょう", "", "", true), false);
    assert_eq!(Some("勉強せよ"), benkyou.get("Command, written (よ)").map(String::as_str));
    assert_eq!(
        Some("勉強せず・勉強せぬ"),
        benkyou.get("Negative, classical (ず・ぬ)").map(String::as_str)
    );
    assert_eq!(Some("勉強するべき・勉強すべき"), benkyou.get("Should (べき)").map(String::as_str));
    // てある only for transitive verbs
    assert_eq!(None, get("Done and so (てある)"));
    let akeru = conjugate("開ける", "あける", &["v1"], &["vt"], false).remove(0);
    let done = akeru.more.iter().find(|r| r.name == "Done and so (てある)").unwrap();
    assert_eq!(1, done.affirmative.len());
    assert_eq!("開けてある", done.affirmative[0].text);
    assert!(
        conjugate("開く", "あく", &["v5"], &["vi"], false)
            .remove(0)
            .more
            .iter()
            .all(|r| r.name != "Done and so (てある)")
    );
    // Each under what it's made from, in that order
    let mut groups: Vec<String> = Vec::new();
    for r in &table("食べる", "たべる", "v1").more {
        if !groups.contains(&r.group) {
            groups.push(r.group.clone());
        }
    }
    assert_eq!(
        vec![
            "て-form",
            "ます-stem",
            "た-form",
            "Negative",
            "Dictionary form",
            "Commands",
            "Other"
        ],
        groups
    );
    // ある has none, but its own
    assert_eq!(Vec::<Row>::new(), table("ある", "ある", "v5").more);
    assert_eq!(
        vec!["高すぎる", "高くなる", "高くする", "高くても"],
        table("高い", "たかい", "adj-i")
            .more
            .iter()
            .map(|r| {
                assert_eq!(1, r.affirmative.len());
                r.affirmative[0].text.as_str()
            })
            .collect::<Vec<_>>()
    );
}

#[test]
fn has_honorific_and_humble_forms() {
    fn keigo_rows(c: &Conjugations) -> Vec<&Row> {
        c.rows.iter().filter(|r| r.name == "Honorific" || r.name == "Humble").collect()
    }
    fn keigo(expression: &str, reading: &str, rules: &str, suru: bool) -> Vec<String> {
        keigo_rows(&table_with(expression, reading, rules, "", suru))
            .iter()
            .map(|r| format!("{}: {} / {}", r.name, texts(&r.affirmative), texts(&r.polite_affirmative)))
            .collect()
    }
    // Their own words
    assert_eq!(
        vec!["Honorific: 召し上がる / 召し上がります", "Humble: いただく / いただきます"],
        keigo("食べる", "たべる", "v1", false)
    );
    assert_eq!(
        vec![
            "Honorific: いらっしゃる・おいでになる / いらっしゃいます・おいでになります",
            "Humble: 参る・伺う / 参ります・伺います"
        ],
        keigo("行く", "いく", "v5", false)
    );
    assert_eq!(
        vec![
            "Honorific: いらっしゃる・おいでになる・見える / いらっしゃいます・おいでになります・見えます",
            "Humble: 参る / 参ります"
        ],
        keigo("来る", "くる", "vk", false)
    );
    assert_eq!(
        vec![
            "Honorific: おっしゃる / おっしゃいます",
            "Humble: 申す・申し上げる / 申します・申し上げます"
        ],
        keigo("言う", "いう", "v5", false)
    );
    assert_eq!(
        vec!["Honorific: ご覧になる / ご覧になります", "Humble: 拝見する / 拝見します"],
        keigo("見る", "みる", "v1", false)
    );
    assert_eq!(
        vec![
            "Honorific: ご存じだ / ご存じです",
            "Humble: 存じる・存じ上げる / 存じます・存じ上げます"
        ],
        keigo("知る", "しる", "v5", false)
    );
    assert_eq!(
        vec!["Honorific: おありになる / おありになります", "Humble: ござる / ございます"],
        keigo("ある", "ある", "v5", false)
    );
    // 要る isn't いる "to be"
    assert_eq!(
        vec!["Honorific: お要りになる / お要りになります", "Humble: お要りする / お要りします"],
        keigo("要る", "いる", "v5", false)
    );
    // The regular forms, in kana too
    assert_eq!(
        vec!["Honorific: お待ちになる / お待ちになります", "Humble: お待ちする / お待ちします"],
        keigo("待つ", "まつ", "v5", false)
    );
    let matsu = table("待つ", "まつ", "v5");
    assert_eq!(
        vec!["おまちになる"],
        matsu
            .rows
            .iter()
            .find(|r| r.name == "Honorific")
            .unwrap()
            .affirmative
            .iter()
            .map(|f| f.kana.as_str())
            .collect::<Vec<_>>()
    );
    // Those are a guess; a verb's own words aren't
    assert_eq!(vec![true, true], keigo_rows(&matsu).iter().map(|r| r.guessed).collect::<Vec<_>>());
    assert_eq!(
        vec![false, false],
        keigo_rows(&table("食べる", "たべる", "v1"))
            .iter()
            .map(|r| r.guessed)
            .collect::<Vec<_>>()
    );
    // する verbs: 〜なさる, 〜いたす
    assert_eq!(
        vec!["Honorific: 勉強なさる / 勉強なさいます", "Humble: 勉強いたす / 勉強いたします"],
        keigo("勉強", "べんきょう", "", true)
    );
    // What happens has none (壊れる, a pair's intransitive verb), what people do has them (帰る); intransitive verbs aren't humbled
    assert_eq!(Vec::<String>::new(), keigo("壊れる", "こわれる", "v1", false));
    assert_eq!(
        vec!["Honorific: お帰りになる / お帰りになります", "Humble: お帰りする / お帰りします"],
        keigo("帰る", "かえる", "v5", false)
    );
    let kaeru = conjugate("帰る", "かえる", &["v5"], &["[{\"title\": \"intransitive verb\"}]"], false).remove(0);
    assert_eq!(
        vec!["Honorific: お帰りになる / お帰りになります"],
        keigo_rows(&kaeru)
            .iter()
            .map(|r| {
                assert_eq!(1, r.affirmative.len());
                assert_eq!(1, r.polite_affirmative.len());
                format!("{}: {} / {}", r.name, r.affirmative[0].text, r.polite_affirmative[0].text)
            })
            .collect::<Vec<_>>()
    );
    // None where the regular form isn't said, nor for honorific verbs themselves
    assert_eq!(Vec::<String>::new(), keigo("出る", "でる", "v1", false));
    assert_eq!(Vec::<String>::new(), keigo("いらっしゃる", "いらっしゃる", "v5", false));
}

#[test]
fn says_what_each_form_is_for() {
    for c in [
        table("書く", "かく", "v5"),
        table("高い", "たかい", "adj-i"),
        table_with("静か", "しずか", "", "adj-na", false),
    ] {
        for row in c.rows.iter().chain(&c.more) {
            assert!(!row.description.is_empty(), "{}", row.name);
        }
    }
}

#[test]
fn nothing_for_words_that_dont_conjugate() {
    assert!(conjugate("猫", "ねこ", &[""], &["noun (common) (futsuumeishi)"], false).is_empty());
    assert!(conjugate("綺麗", "きれい", &[""], &[""], false).is_empty());
    // Rules that don't fit the word
    assert!(conjugate("猫", "ねこ", &["v5"], &[""], false).is_empty());
    // Classical す verbs, which Jitendex gives the rules of する verbs: not 宣すする
    assert!(conjugate("宣す", "せんす", &["vs"], &["su verb - precursor to the modern suru"], false).is_empty());
}

#[test]
fn takes_the_first_entry_with_a_part_of_speech() {
    let tables = conjugate("帰る", "かえる", &["", "v5", "v1"], &["", "", ""], false);
    assert_eq!(1, tables.len());
    assert_eq!("godan verb", tables[0].kind);
}

/// The more forms that are two words or a word and a particle, which Yomitan has no rules for
const TWO_WORDS: [&str; 45] = [
    "Try (てみる)",
    "After (てから)",
    "Ask someone to (てほしい)",
    "May (てもいい)",
    "Mustn't (てはいけない)",
    "Must (なければならない)",
    "Without (ずに)",
    "While (ながら)",
    "Easy to (やすい)",
    "Hard to (にくい)",
    "Become (なる)",
    "Make (する)",
    "Even if (ても)",
    "For someone (てあげる)",
    "For me (てくれる)",
    "Get it done (てもらう)",
    "Going on (ていく)",
    "Coming (てくる)",
    "Just did (たばかり)",
    "Had better (たほうがいい)",
    "Can (ことができる)",
    "Decide to (ことにする)",
    "It's decided (ことになる)",
    "Before (前に)",
    "Should (べき)",
    "Glad (てよかった)",
    "Sorry for (てすみません)",
    "Won't at all (はしない)",
    "Tends to (がち)",
    "Way of (方)",
    "Go to (に行く)",
    "Come to (に来る)",
    "How about (たらどう)",
    "Have done (たことがある)",
    "Nominalized (の・こと)",
    "When (と)",
    "If it's so (なら)",
    "Because (から)",
    "I hear (そうだ)",
    "Seems like (みたい)",
    "Apparently (らしい)",
    "Sometimes (ことがある)",
    "As soon as (が早いか)",
    "Without meaning to (ともなく)",
    "Should have (ばよかった)",
];

/// Every form Hiroi makes deinflects back to the word with Yomitan's rules, which also says
/// its part of speech fits; but those Yomitan has no rules for: -ないで, -な (don't), -です and
/// -ください, the more forms made of two words (てみる, なければならない…), 問うちゃう, and
/// 信ずる's forms as 信じる's (it has 信ぜられる).
#[test]
fn yomitans_rules_take_every_form_back_to_the_word() {
    let words = [
        ("書く", "かく", "v5"),
        ("買う", "かう", "v5"),
        ("泳ぐ", "およぐ", "v5"),
        ("話す", "はなす", "v5"),
        ("待つ", "まつ", "v5"),
        ("死ぬ", "しぬ", "v5"),
        ("遊ぶ", "あそぶ", "v5"),
        ("読む", "よむ", "v5"),
        ("帰る", "かえる", "v5"),
        ("行く", "いく", "v5"),
        ("問う", "とう", "v5"),
        ("食べる", "たべる", "v1"),
        ("する", "する", "vs"),
        ("勉強する", "べんきょうする", "vs"),
        ("来る", "くる", "vk"),
        ("くる", "くる", "vk"),
        ("信ずる", "しんずる", "vz"),
        ("高い", "たかい", "adj-i"),
    ];
    let mut misses = Vec::new();
    for (expression, reading, rules) in words {
        let conjugations = table(expression, reading, rules);
        for row in conjugations.rows.iter().chain(&conjugations.more) {
            // ます-stem: Yomitan's continuative is v1d/v5d only; Noun isn't a conjugation it deinflects; keigo are words of their own
            if ["ます-stem", "Noun (さ)", "Honorific", "Humble"].contains(&row.name.as_str()) || TWO_WORDS.contains(&row.name.as_str()) {
                continue;
            }
            if expression == "問う" && row.name.starts_with("Completed") {
                continue;
            }
            for form in row.forms() {
                let text = &form.text;
                if text.contains("ください")
                    || text.contains("ないで")
                    || text.contains("です")
                    || text.ends_with('な')
                    || text.ends_with("なさそう")
                {
                    continue;
                }
                let stem = drop_last(expression, 2);
                let word = if rules == "vz" && text.starts_with(&format!("{stem}じ")) {
                    format!("{stem}じる")
                } else {
                    expression.to_string()
                };
                let back = deinflector::deinflect(text)
                    .iter()
                    .any(|d| d.text == word && deinflector::accepts(d.conditions, if word == expression { rules } else { "v1" }));
                if !back {
                    misses.push(format!("{} {text} -> {word}", row.name));
                }
            }
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

#[test]
fn drops_the_last_characters() {
    assert_eq!("食", drop_last("食べる", 2));
    assert_eq!("食べる", drop_last("食べる", 0));
    assert_eq!("", drop_last("る", 3));
}
