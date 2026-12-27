use super::*;

fn of(text: &str, headword: &str) -> Vec<String> {
    glosses(&serde_json::to_string(&vec![text]).unwrap(), headword)
}

#[test]
fn the_head_compounds_and_examples_are_left_out() {
    let text = "ki·chō 記帳 n. die Eintragung, die Registrierung.\n△ ～係 ~gakari der Buchhalter\n～義務 ~gimu die Buchführungspflicht\n▽ 複式～ fukushiki~ der Doppeleintrag.\n◇ ～済み ~zumi eingetragen, verzeichnet.\n~ suru ～する v.t. eintragen, verzeichnen, registrieren, erfassen.";
    assert_eq!(vec!["die Eintragung"], of(text, "記帳"));
}

#[test]
fn the_first_gloss_of_each_meaning() {
    // Meanings after compounds, examples and a derived form; another word class (ii) and the sayings are another part
    let text = "inu 犬・狗 (i) n. (1) der Hund, pej. der Köter; (zool) der Haushund (Canis (lupus) familiaris).\n△ ～亜科 ~aka (zool) die Unterfamilie Echte Hunde (Caninae)\n► 犬の同伴お断り．Das Mitführen von Hunden ist untersagt.\n~ no ～の hündisch.\n(2) fig. der Spitzel, der Spion; sl. der Bulle.\n◇ 警察の～ keisatsu no ~ der Polizeispitzel; = keisatsu·ken 警察犬.\n(3) (hist) kurz f. → inu·omono, inu·ōmono 犬追物.\n(ii) {犬} präf. heruntergekommen\n★ hoeru inu wa kami·tsukanu 吠える～は噛みつかぬ → s.v. hoeru 吠える";
    assert_eq!(vec!["der Hund", "der Spitzel", "kurz f. → 犬追物"], of(text, "犬"));
}

#[test]
fn a_derived_forms_meanings_arent_the_words() {
    let text = "ki·sho 寄書 n. der Beitrag.\n~ suru ～する v.i. (1) beitragen.\n(2) einsenden.";
    assert_eq!(vec!["der Beitrag"], of(text, "寄書"));
}

#[test]
fn word_classes_conjugations_and_notes_go() {
    let text = "taberu 食べる v.t. (tabenai, tabeta) (1) essen; speisen; zu sich3 nehmen; (Tiere) fressen.\n(2) (oft in der Form tabete·iku 食べていく) sich (v. etw.3) ernähren.";
    assert_eq!(vec!["essen", "sich ernähren"], of(text, "食べる"));
    let text = "iri·me 入〔り〕目 n. 〔ugs.〕 die Ausgaben fpl, die (Un-)Kosten pl.";
    assert_eq!(vec!["die Ausgaben"], of(text, "入目"));
    // A note before the first: (Ggs.: …) (1); alternatives in ‹›
    let text = "mejā1 メジャー n. (major) (Ggs.: mainā マイナー) (1) der ‹die› Große; Groß-, Haupt-.\n(2) (musik) das Dur.";
    assert_eq!(vec!["der Große", "das Dur"], of(text, "メジャー"));
    // Numbers of notes, a bracket the dictionary didn't close
    let text = "sore de それで konj. [1] deshalb, daher.";
    assert_eq!(vec!["deshalb"], of(text, "それで"));
    let text = "gasutoronomī ガストロノミー n. (gastronomie) (die feine Kochkunst, die Haute Cuisine; auch: die Schlemmerei.";
    assert_eq!(vec!["die feine Kochkunst"], of(text, "ガストロノミー"));
    let text = "itsu made いつまで・何時迄 phr. bis wann, bis zu welchem Zeitpunkt ‹Termin› m, wie lange.";
    assert_eq!(vec!["bis wann"], of(text, "いつまで"));
    // An en space after the romaji, soft hyphens
    let text = "nenchaku·kishitsu\u{2002}粘着気質 n. (psych) das vis\u{ad}köse Temperament.";
    assert_eq!(vec!["das visköse Temperament"], of(text, "粘着気質"));
    assert_eq!(
        vec!["die Atka-Makrele Pleurogrammus azonus"],
        of("hokke 𩸽 n. (ichth) die Atka-Makrele Pleurogrammus azonus.", "𩸽")
    );
}

#[test]
fn a_reference_is_the_word_it_refers_to() {
    // Its meaning's number isn't the word's
    let text = "naga·bakama 長袴 n. (hist) der ‹die› überlange Hakama, die besonders lange Rockhose → hakama 袴 (1) (zu formellen Anlässen getragen).";
    assert_eq!(vec!["der überlange Hakama"], of(text, "長袴"));
    assert_eq!(vec!["→ 千千"], of("chiji ni 千千に → chi·ji 千千.", "千千に"));
    assert_eq!(
        vec!["= ブランデー"],
        of("buranji ブランジ n. 〔obs.〕 = burandē ブランデー.", "ブランジ")
    );
    assert_eq!(
        vec!["= 延べ払い"],
        of("nobe·kanjō 延勘定 n. = nobe·barai 延〔べ〕払〔い〕.", "延勘定")
    );
    // Its reading after it, in full-width brackets
    assert_eq!(
        vec!["→ ＯＳＩ （オー・エス・アイ）"],
        of("OSI → ō·esu·ai ＯＳＩ （オー・エス・アイ）.", "OSI")
    );
    // Spelt the same, its reading is what it says
    assert_eq!(vec!["→ gen·sai"], of("gen·satsu\u{2002}減殺 → gen·sai 減殺.", "減殺"));
    assert_eq!(vec!["→ iku"], of("yuku 行く・往く → iku 行く.", "行く"));
}

#[test]
fn not_wadokus_writing() {
    assert!(of("", "犬").is_empty());
    assert!(of("Hund", "犬").is_empty());
    assert!(glosses(r#"[{"type":"structured-content","content":"Hund"}]"#, "犬").is_empty());
    assert!(is("和独大辞典") && is("Wadoku 和独大辞典 (JA-DE)") && !is("和独辞典"));
}
