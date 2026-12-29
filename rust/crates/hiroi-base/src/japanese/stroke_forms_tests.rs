use super::*;

#[test]
fn has_the_kanjis_main_form_first_then_the_others_and_the_kana() {
    let forms = StrokeForms::app();
    let shu = forms.of("主");
    assert_eq!("", shu[0].name);
    assert_eq!(KanjiStrokes::app().get("主").unwrap().strokes, shu[0].strokes);
    assert!(shu.iter().any(|f| f.name == "VtLst" && f.strokes.len() == 5), "{shu:?}");
    // 僅 printed outside the Jōyō list has a stroke less
    assert!(forms.of("僅").iter().any(|f| f.name == "Hyougai" && f.strokes.len() == 12));
    let a = forms.of("あ");
    assert_eq!(1, a.len());
    assert_eq!(("", 3), (a[0].name.as_str(), a[0].strokes.len()));
    assert_eq!(2, forms.of("ア")[0].strokes.len());
    assert!(forms.has("ヲ") && forms.has("人") && !forms.has("a"));
    assert!(forms.of("a").is_empty());
}

#[test]
fn reads_its_lines() {
    let forms = StrokeForms::new(KanjiStrokes::app(), Cow::Borrowed("# comment\nか\t\tM1,1|M2,2|M3,3\n人\tKaisho\tM1,1|M2,2\n".as_bytes()));
    assert_eq!(vec![Form { name: String::new(), strokes: vec!["M1,1".into(), "M2,2".into(), "M3,3".into()] }], forms.of("か"));
    let hito = forms.of("人");
    assert_eq!(vec!["", "Kaisho"], hito.iter().map(|f| f.name.as_str()).collect::<Vec<_>>());
    let mut others: Vec<&str> = forms.others().collect();
    others.sort();
    assert_eq!(vec!["か", "人"], others);
}
