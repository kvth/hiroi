use super::*;

fn check(cases: &[(&str, &str)]) {
    for (romaji, kana) in cases {
        assert_eq!(*kana, to_kana(romaji), "{romaji}");
    }
}

#[test]
fn converts_hepburn_and_kunrei_spellings() {
    check(&[
        ("taberu", "たべる"),
        ("tabesaserareta", "たべさせられた"),
        ("benkyou", "べんきょう"),
        ("shinbun", "しんぶん"),
        ("sinbun", "しんぶん"),
        ("tsukau", "つかう"),
        ("tukau", "つかう"),
        ("chiisai", "ちいさい"),
        ("tiisai", "ちいさい"),
        ("jisho", "じしょ"),
        ("zyouzu", "じょうず"),
        ("fuji", "ふじ"),
        ("wo", "を"),
        ("kyaku", "きゃく"),
        ("ryokou", "りょこう"),
    ]);
}

#[test]
fn handles_n_and_double_consonants() {
    check(&[
        ("konnichiha", "こんにちは"),
        ("hon", "ほん"),
        ("kin'en", "きんえん"),
        ("kinen", "きねん"),
        ("onna", "おんな"),
        ("nnn", "んん"),
        ("minna", "みんな"),
        ("sanpo", "さんぽ"),
        ("hon'ya", "ほんや"),
        ("kitte", "きって"),
        ("matcha", "まっちゃ"),
        ("maccha", "まっちゃ"),
        ("zasshi", "ざっし"),
    ]);
}

#[test]
fn small_kana_long_vowels_and_katakana() {
    check(&[
        ("ra-men", "らーめん"),
        ("RA-MEN", "ラーメン"),
        ("KOOHII", "コオヒイ"),
        ("xtsu", "っ"),
        ("la", "ぁ"),
        ("fairu", "ふぁいる"),
        ("FAIRU", "ファイル"),
        ("thi", "てぃ"),
        ("vaiorin", "ゔぁいおりん"),
    ]);
}

#[test]
fn leaves_the_rest_alone() {
    check(&[
        ("食べru", "食べる"),
        ("tab", "たb"),
        ("日本go no hon", "日本ご の ほん"),
        ("123", "123"),
        ("k", "k"),
        ("-a", "-あ"),
    ]);
}
