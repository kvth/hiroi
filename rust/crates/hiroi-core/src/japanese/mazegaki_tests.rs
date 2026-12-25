use super::*;

#[test]
fn kanji_written_in_kana() {
    assert!(matches("改ざん", "改竄", "かいざん"));
    assert!(matches("ぼう大", "膨大", "ぼうだい"));
    assert!(matches("覚せい剤", "覚醒剤", "かくせいざい"));
    assert!(matches("取りあつかい", "取り扱い", "とりあつかい"));
    // Several kanji of a run in kana
    assert!(matches("処ほうせん", "処方箋", "しょほうせん"));
    // In katakana too
    assert!(matches("改ザン", "改竄", "かいざん"));
}

#[test]
fn not_a_mixed_spelling() {
    // The same spelling, or the reading alone
    assert!(!matches("改竄", "改竄", "かいざん"));
    assert!(!matches("かいざん", "改竄", "かいざん"));
    // Kana that aren't the reading
    assert!(!matches("改ざん", "改正", "かいせい"));
    // A kanji of the text the spelling doesn't have
    assert!(!matches("改ざん", "変竄", "へんざん"));
    // Kana the spelling has differently
    assert!(!matches("食べる", "食う", "くう"));
}
