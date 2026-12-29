//! The kana by rows, as they're learnt (あ行, か行…), for writing practice: the plain ones, those
//! with dakuten and handakuten, the small ones, and kana that look alike, each with its romaji
//! (Hepburn, as textbooks teach it).

/// What a row is
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// The gojūon, あ to ん
    Plain,
    /// With dakuten or handakuten (が, ぱ)
    Voiced,
    /// The small ones (ゃ, っ)
    Small,
    /// Kana easily mixed up (シ and ツ), one row for each script
    LookAlike,
}

/// A row: its `id` (its romaji: "ka", "ga", "small", "alike"), what it is, and its kana in each
/// script, in order (a row of look-alikes has the script's own)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: &'static str,
    pub group: Group,
    pub hiragana: Vec<&'static str>,
    pub katakana: Vec<&'static str>,
}

/// Each kana: hiragana, katakana, romaji
#[rustfmt::skip]
const KANA: &[(&str, &str, &str)] = &[
    ("あ", "ア", "a"), ("い", "イ", "i"), ("う", "ウ", "u"), ("え", "エ", "e"), ("お", "オ", "o"),
    ("か", "カ", "ka"), ("き", "キ", "ki"), ("く", "ク", "ku"), ("け", "ケ", "ke"), ("こ", "コ", "ko"),
    ("さ", "サ", "sa"), ("し", "シ", "shi"), ("す", "ス", "su"), ("せ", "セ", "se"), ("そ", "ソ", "so"),
    ("た", "タ", "ta"), ("ち", "チ", "chi"), ("つ", "ツ", "tsu"), ("て", "テ", "te"), ("と", "ト", "to"),
    ("な", "ナ", "na"), ("に", "ニ", "ni"), ("ぬ", "ヌ", "nu"), ("ね", "ネ", "ne"), ("の", "ノ", "no"),
    ("は", "ハ", "ha"), ("ひ", "ヒ", "hi"), ("ふ", "フ", "fu"), ("へ", "ヘ", "he"), ("ほ", "ホ", "ho"),
    ("ま", "マ", "ma"), ("み", "ミ", "mi"), ("む", "ム", "mu"), ("め", "メ", "me"), ("も", "モ", "mo"),
    ("や", "ヤ", "ya"), ("ゆ", "ユ", "yu"), ("よ", "ヨ", "yo"),
    ("ら", "ラ", "ra"), ("り", "リ", "ri"), ("る", "ル", "ru"), ("れ", "レ", "re"), ("ろ", "ロ", "ro"),
    ("わ", "ワ", "wa"), ("を", "ヲ", "wo"), ("ん", "ン", "n"),
    ("が", "ガ", "ga"), ("ぎ", "ギ", "gi"), ("ぐ", "グ", "gu"), ("げ", "ゲ", "ge"), ("ご", "ゴ", "go"),
    ("ざ", "ザ", "za"), ("じ", "ジ", "ji"), ("ず", "ズ", "zu"), ("ぜ", "ゼ", "ze"), ("ぞ", "ゾ", "zo"),
    ("だ", "ダ", "da"), ("ぢ", "ヂ", "ji"), ("づ", "ヅ", "zu"), ("で", "デ", "de"), ("ど", "ド", "do"),
    ("ば", "バ", "ba"), ("び", "ビ", "bi"), ("ぶ", "ブ", "bu"), ("べ", "ベ", "be"), ("ぼ", "ボ", "bo"),
    ("ぱ", "パ", "pa"), ("ぴ", "ピ", "pi"), ("ぷ", "プ", "pu"), ("ぺ", "ペ", "pe"), ("ぽ", "ポ", "po"),
    ("ゃ", "ャ", "ya"), ("ゅ", "ュ", "yu"), ("ょ", "ョ", "yo"), ("っ", "ッ", "tsu"),
    ("ぁ", "ァ", "a"), ("ぃ", "ィ", "i"), ("ぅ", "ゥ", "u"), ("ぇ", "ェ", "e"), ("ぉ", "ォ", "o"),
];

/// The rows, each by its id, in hiragana
#[rustfmt::skip]
const ROWS: &[(&str, Group, &[&str])] = &[
    ("a", Group::Plain, &["あ", "い", "う", "え", "お"]),
    ("ka", Group::Plain, &["か", "き", "く", "け", "こ"]),
    ("sa", Group::Plain, &["さ", "し", "す", "せ", "そ"]),
    ("ta", Group::Plain, &["た", "ち", "つ", "て", "と"]),
    ("na", Group::Plain, &["な", "に", "ぬ", "ね", "の"]),
    ("ha", Group::Plain, &["は", "ひ", "ふ", "へ", "ほ"]),
    ("ma", Group::Plain, &["ま", "み", "む", "め", "も"]),
    ("ya", Group::Plain, &["や", "ゆ", "よ"]),
    ("ra", Group::Plain, &["ら", "り", "る", "れ", "ろ"]),
    ("wa", Group::Plain, &["わ", "を", "ん"]),
    ("ga", Group::Voiced, &["が", "ぎ", "ぐ", "げ", "ご"]),
    ("za", Group::Voiced, &["ざ", "じ", "ず", "ぜ", "ぞ"]),
    ("da", Group::Voiced, &["だ", "ぢ", "づ", "で", "ど"]),
    ("ba", Group::Voiced, &["ば", "び", "ぶ", "べ", "ぼ"]),
    ("pa", Group::Voiced, &["ぱ", "ぴ", "ぷ", "ぺ", "ぽ"]),
    ("small", Group::Small, &["ゃ", "ゅ", "ょ", "っ", "ぁ", "ぃ", "ぅ", "ぇ", "ぉ"]),
];

/// Kana easily mixed up, in each script
const HIRAGANA_ALIKE: &[&str] = &["ぬ", "め", "ね", "れ", "わ", "さ", "ち", "る", "ろ", "は", "ほ", "い", "り"];
const KATAKANA_ALIKE: &[&str] = &["シ", "ツ", "ソ", "ン", "ク", "ケ", "タ", "ウ", "ワ", "フ", "コ", "ユ", "チ", "テ"];

/// The rows, as practice offers them: the plain ones, with dakuten, the small ones, the look-alikes
pub fn rows() -> Vec<Row> {
    let mut rows: Vec<Row> = ROWS
        .iter()
        .map(|&(id, group, kana)| Row {
            id,
            group,
            hiragana: kana.to_vec(),
            katakana: kana.iter().filter_map(|k| other_script(k)).collect(),
        })
        .collect();
    rows.push(Row {
        id: "alike",
        group: Group::LookAlike,
        hiragana: HIRAGANA_ALIKE.to_vec(),
        katakana: KATAKANA_ALIKE.to_vec(),
    });
    rows
}

/// `kana`'s romaji; None for one that isn't in the table
pub fn romaji(kana: &str) -> Option<&'static str> {
    KANA.iter().find(|k| k.0 == kana || k.1 == kana).map(|k| k.2)
}

/// `kana` in the other script: ア for あ, あ for ア; None for one that isn't in the table
pub fn other_script(kana: &str) -> Option<&'static str> {
    KANA.iter().find_map(|k| {
        if k.0 == kana {
            Some(k.1)
        } else if k.1 == kana {
            Some(k.0)
        } else {
            None
        }
    })
}

#[cfg(test)]
#[path = "kana_table_tests.rs"]
mod tests;
