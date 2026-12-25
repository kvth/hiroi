use super::*;

fn pitch(position: i32) -> Pitch {
    Pitch::new(position, None, &[], &[], &[])
}

fn meta(mode: &str, data: &str, dictionary: &str) -> TermMeta {
    TermMeta { dictionary: dictionary.to_string(), ..TermMeta::new("鏡", mode, data) }
}

fn term(meta: Vec<TermMeta>) -> TermGroup {
    TermGroup::new("鏡", "かがみ", "鏡", Vec::new(), Vec::new(), meta)
}

fn dictionaries(groups: &[Group]) -> Vec<&str> {
    groups.iter().map(|g| g.dictionary.as_str()).collect()
}

#[test]
fn groups_the_pitch_accents_of_the_reading_by_dictionary() {
    let groups = groups(
        &term(vec![
            meta("pitch", r#"[{"reading":"かがみ","pitches":[{"position":3,"nasal":2,"tags":["名"]}]}]"#, "NHK"),
            meta("pitch", r#"[{"reading":"きょう","pitches":[{"position":1}]}]"#, "NHK"),
            meta("pitch", r#"[{"reading":"かがみ","pitches":[{"position":3},{"position":"LHH"}]}]"#, "Kanjium"),
            meta("freq", "[100]", "JPDB"),
        ]),
        true,
    );
    assert_eq!(vec!["NHK", "Kanjium"], dictionaries(&groups));
    assert_eq!(vec![Pronunciation::Pitch(Pitch::new(3, None, &[2], &[], &["名"]))], groups[0].pronunciations);
    assert_eq!(
        vec![Pronunciation::Pitch(pitch(3)), Pronunciation::Pitch(Pitch::new(0, Some("LHH"), &[], &[], &[]))],
        groups[1].pronunciations
    );
}

#[test]
fn takes_the_ipa_of_the_reading_with_the_pitch_accents() {
    let ipa = meta("ipa", r#"[{"reading":"かがみ","transcriptions":[{"ipa":"[ka̠ɡa̠mʲi]","tags":["東京"]},{"ipa":""}]}]"#, "IPA");
    let other = meta("ipa", r#"[{"reading":"きょう","transcriptions":[{"ipa":"[kʲoː]"}]}]"#, "IPA");
    let pitch = meta("pitch", r#"[{"reading":"かがみ","pitches":[{"position":3}]}]"#, "NHK");
    let all = groups(&term(vec![pitch.clone(), ipa.clone(), other]), true);
    assert_eq!(vec!["NHK", "IPA"], dictionaries(&all));
    assert_eq!(
        vec![Pronunciation::Transcription { ipa: "[ka̠ɡa̠mʲi]".to_string(), tags: vec!["東京".to_string()] }],
        all[1].pronunciations
    );
    // Without pitch accents (all their forms off), the IPA stays, as in Yomitan
    assert_eq!(vec!["IPA"], dictionaries(&groups(&term(vec![pitch, ipa]), false)));
}

#[test]
fn draws_the_line_over_the_high_morae_as_yomitan() {
    let t = text("とどく", &pitch(2));
    assert!(t.contains("data-position=\"0\" data-pitch=\"low\" data-pitch-next=\"high\"><span class=\"pronunciation-character\">と</span>"), "{t}");
    assert!(t.contains("data-position=\"1\" data-pitch=\"high\" data-pitch-next=\"low\"><span class=\"pronunciation-character\">ど</span>"), "{t}");
    assert!(t.contains("data-position=\"2\" data-pitch=\"low\" data-pitch-next=\"low\">"), "{t}");
    // Small kana belong to the mora before them
    assert_eq!(2, text("きょう", &pitch(1)).matches("pronunciation-mora\"").count());
}

#[test]
fn marks_nasal_and_devoiced_morae() {
    let nasal = text("かがみ", &Pitch::new(3, None, &[2], &[], &[]));
    assert!(
        nasal.contains(
            "data-nasal=\"true\"><span class=\"pronunciation-character-group\"><span class=\"pronunciation-character\">か</span><span class=\"pronunciation-nasal-diacritic\">\u{309A}</span><span class=\"pronunciation-nasal-indicator\"></span></span>"
        ),
        "{nasal}"
    );
    let devoiced = text("すき", &Pitch::new(2, None, &[], &[1], &[]));
    assert!(
        devoiced.contains("data-devoice=\"true\"><span class=\"pronunciation-character\">す</span><span class=\"pronunciation-devoice-indicator\"></span>"),
        "{devoiced}"
    );
}

#[test]
fn graphs_the_pitch_with_the_particle_after_the_word() {
    let g = graph("とどく", &pitch(2));
    assert!(g.contains("viewBox=\"0 0 200 100\""), "{g}");
    assert!(g.contains("<path class=\"pronunciation-graph-line\" d=\"M25 75 L75 25 L125 75\"/>"), "{g}");
    assert!(g.contains("<path class=\"pronunciation-graph-line-tail\" d=\"M125 75 L175 75\"/>"), "{g}");
    assert!(g.contains("<circle class=\"pronunciation-graph-dot-downstep1\" cx=\"75\" cy=\"25\" r=\"15\"/>"), "the last high mora is ringed");
    assert!(g.contains("transform=\"translate(175,75)\""), "{g}");
    // Heiban: the particle stays high
    assert!(graph("とどく", &pitch(0)).contains("translate(175,25)"));
}

#[test]
fn writes_the_downstep_position() {
    assert!(position(&pitch(2)).contains("<span class=\"pronunciation-downstep-notation-number\">2</span>"));
    assert_eq!("2", Pitch::new(0, Some("LHL"), &[], &[], &[]).position_text());
    assert_eq!("0", Pitch::new(0, Some("LHH"), &[], &[], &[]).position_text());
}

#[test]
fn shows_the_forms_asked() {
    let both = html("とどく", &pitch(2), PitchForms::default());
    let text_at = both.find("pronunciation-text").unwrap();
    assert!(text_at < both.find("pronunciation-downstep-notation").unwrap());
    assert!(!both.contains("<svg"), "{both}");
    let graph = html("とどく", &pitch(2), PitchForms { text: false, position: false, graph: true });
    assert!(graph.starts_with("<svg"));
}
