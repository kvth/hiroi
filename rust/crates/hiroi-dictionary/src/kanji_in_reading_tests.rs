use super::*;

/// (character, on, kun), as KANJIDIC has them
const KANJI: &[(char, &str, &str)] = &[
    ('勉', "ベン", "つと.める"),
    ('強', "キョウ ゴウ", "つよ.い つよ.まる し.いる"),
    ('学', "ガク", "まな.ぶ"),
    ('校', "コウ キョウ", ""),
    ('人', "ジン ニン", "ひと -り -と"),
    ('間', "カン ケン", "あいだ ま あい"),
    ('引', "イン", "ひ.く ひ.ける"),
    ('取', "シュ", "と.る と.り"),
    ('建', "ケン コン", "た.てる た.つ"),
    ('物', "ブツ モツ", "もの もの-"),
    ('食', "ショク ジキ", "く.う た.べる"),
    ('反', "ハン ホン", "そ.る"),
    ('応', "オウ ヨウ", "こた.える"),
    ('発', "ハツ ホツ", "た.つ"),
    ('一', "イチ イツ", "ひと- ひと.つ"),
    ('日', "ニチ ジツ", "ひ -び -か"),
    ('今', "コン キン", "いま"),
    ('明', "メイ ミョウ", "あ.かり あか.るい"),
    ('時', "ジ", "とき -どき"),
    ('計', "ケイ", "はか.る"),
    ('大', "ダイ タイ", "おお-"),
];

fn readings_of(c: char) -> Vec<String> {
    let entries: Vec<KanjiEntry> = KANJI.iter().filter(|k| k.0 == c).map(|k| KanjiEntry::new(c.to_string(), k.1, k.2, "", Vec::new())).collect();
    readings(&entries)
}

/// `reading` with the parts read as `kanji` in brackets
fn marked(word: &str, reading: &str, kanji: char) -> String {
    let found = find(word, reading, kanji, readings_of);
    let mut out = String::new();
    for (i, c) in reading.chars().chain(['\0']).enumerate() {
        out.extend(found.iter().filter(|f| f.1 == i).map(|_| ']'));
        out.extend(found.iter().filter(|f| f.0 == i).map(|_| '['));
        out.push(c);
    }
    out.trim_end_matches('\0').to_string()
}

#[test]
fn finds_a_kanjis_part_of_a_words_reading() {
    assert_eq!("[べん]きょう", marked("勉強", "べんきょう", '勉'));
    assert_eq!("べん[きょう]", marked("勉強", "べんきょう", '強'));
    assert_eq!("にん[げん]", marked("人間", "にんげん", '間'));
    assert_eq!("[た]べる", marked("食べる", "たべる", '食'));
    assert_eq!("[タ]ベモノ", marked("食べ物", "タベモノ", '食'));
    // Okurigana left out
    assert_eq!("とり[ひき]", marked("取引", "とりひき", '引'));
    assert_eq!("[たて]もの", marked("建物", "たてもの", '建'));
}

#[test]
fn a_reading_changed_by_the_one_beside_it_is_found() {
    assert_eq!("[がっ]こう", marked("学校", "がっこう", '学'));
    assert_eq!("はん[のう]", marked("反応", "はんのう", '応'));
    assert_eq!("いっ[ぱつ]", marked("一発", "いっぱつ", '発'));
    assert_eq!("さん[にん]", marked("３人", "さんにん", '人'));
    assert_eq!("[ひと][びと]", marked("人々", "ひとびと", '人'));
}

#[test]
fn a_reading_no_dictionary_has_is_found_from_the_others() {
    assert_eq!("と[けい]", marked("時計", "とけい", '計'));
    assert_eq!("[かあ]さん", marked("母さん", "かあさん", '母'));
    assert_eq!("[と]けい", marked("時計", "とけい", '時'));
    // 勤 isn't in a dictionary at all
    assert_eq!("[つと]める", marked("勤める", "つとめる", '勤'));
    assert_eq!("[きん]べん", marked("勤勉", "きんべん", '勤'));
}

#[test]
fn a_word_read_as_a_whole_has_no_part() {
    for (word, reading, kanji) in [("今日", "きょう", '日'), ("明日", "あした", '日'), ("明日", "あした", '明'), ("大人", "おとな", '人'), ("風邪", "かぜ", '風'), ("勤務", "きんむ", '勤')] {
        assert_eq!(reading, marked(word, reading, kanji), "{word}");
    }
}

#[test]
fn readings_found_in_words_are_used_only_without_others_and_not_the_rare_ones() {
    let jpdb = KanjiEntry::new("日", "", "にち(26%) ち(13%) した(3%) やひ", "", Vec::new());
    assert_eq!(vec!["ち", "にち"], readings(std::slice::from_ref(&jpdb)));
    let kanjidic = KanjiEntry::new("日", "ニチ", "-び", "", Vec::new());
    assert_eq!(vec!["にち", "び"], readings(&[jpdb, kanjidic]));
}
