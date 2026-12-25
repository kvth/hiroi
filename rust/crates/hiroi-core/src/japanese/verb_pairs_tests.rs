use super::*;

fn partners(written: &str, reading: &str) -> Vec<(String, bool)> {
    of(written, reading).into_iter().map(|p| (p.written, p.transitive)).collect()
}

fn pair(written: &str, transitive: bool) -> Vec<(String, bool)> {
    vec![(written.to_string(), transitive)]
}

#[test]
fn finds_a_verbs_partner_either_way() {
    assert_eq!(pair("開ける", true), partners("開く", "あく"));
    assert_eq!(pair("開く", false), partners("開ける", "あける"));
    assert_eq!(pair("上げる", true), partners("上がる", "あがる"));
    assert_eq!(pair("壊す", true), partners("壊れる", "こわれる"));
    // The kanji read differently in each
    assert_eq!(pair("出す", true), partners("出る", "でる"));
    assert_eq!(pair("消す", true), partners("消える", "きえる"));
    // By reading too: 開く read ひらく has a pair of its own
    assert!(partners("開く", "ひらく").iter().all(|p| p.0 != "開ける"));
}

#[test]
fn leaves_out_potentials_and_passives() {
    assert!(partners("頂ける", "いただける").is_empty());
    assert!(partners("飲まれる", "のまれる").is_empty());
    assert!(partners("眠れる", "ねむれる").is_empty());
    // A verb without a pair
    assert!(partners("食べる", "たべる").is_empty());
}
