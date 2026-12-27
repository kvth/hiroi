use super::*;

fn sample() -> KanjiStrokes {
    KanjiStrokes::new(
        "# comment\n人\t人:1-2\tM54.5,15.5c0,8-3,20-40,40|M48,45c10,10,20,20,30,30\t47,15 57,48\n林\t林:1-8(木:1-4,木:5-8)\tM1,1|M2,2|M3,3|M4,4|M5,5|M6,6|M7,7|M8,8"
            .as_bytes()
            .to_vec(),
    )
}

fn part_k(text: &str, strokes: std::ops::RangeInclusive<i32>, parts: Vec<Part>, kanji: Option<&str>) -> Part {
    Part {
        text: text.to_string(),
        kanji: kanji.map(str::to_string),
        strokes: strokes.collect(),
        parts,
    }
}

fn part(text: &str, strokes: std::ops::RangeInclusive<i32>, parts: Vec<Part>) -> Part {
    part_k(text, strokes, parts, Some(text))
}

fn part_of(text: &str, strokes: &[i32], parts: Vec<Part>) -> Part {
    Part {
        text: text.to_string(),
        kanji: Some(text.to_string()),
        strokes: strokes.to_vec(),
        parts,
    }
}

#[test]
fn reads_a_kanjis_strokes_where_their_numbers_go_and_its_tree() {
    let sample = sample();
    let person = sample.get("人").unwrap();
    assert_eq!(vec!["M54.5,15.5c0,8-3,20-40,40", "M48,45c10,10,20,20,30,30"], person.strokes);
    assert_eq!(vec![Some((47f32, 15f32)), Some((57f32, 48f32))], person.numbers);
    assert_eq!(part("人", 1..=2, vec![]), person.tree);
    // Without the numbers' places, none
    assert_eq!(vec![None; 8], sample.get("林").unwrap().numbers);
    assert_eq!(
        part("林", 1..=8, vec![part("木", 1..=4, vec![]), part("木", 5..=8, vec![])]),
        sample.get("林").unwrap().tree
    );
    assert!(sample.has("林"));
    assert!(!sample.has("木"));
    assert_eq!(None, sample.get("木"));
}

#[test]
fn reads_trees_with_forms_and_parts_in_pieces() {
    assert_eq!(
        part(
            "働",
            1..=13,
            vec![
                part_k("亻", 1..=2, vec![], Some("人")),
                part(
                    "動",
                    3..=13,
                    vec![
                        // 千 is in pieces: strokes 3, 4 and 9
                        part_of(
                            "重",
                            &[3, 4, 5, 6, 7, 8, 9, 10, 11],
                            vec![
                                part_of("千", &[3, 4, 9], vec![part("丿", 3..=3, vec![]), part_of("十", &[4, 9], vec![])]),
                                part_of("里", &[5, 6, 7, 8, 10, 11], vec![]),
                            ]
                        ),
                        part("力", 12..=13, vec![]),
                    ]
                ),
            ]
        ),
        parse_tree("働:1-13(亻=人:1-2,動:3-13(重:3-11(千:3-4.9(丿:3,十:4.9),里:5-8.10-11),力:12-13))"),
    );
    // A part fonts may not have, and one that isn't a character
    assert_eq!(
        part(
            "原",
            1..=10,
            vec![part_k("", 1..=2, vec![], Some("勹")), part_k("", 3..=10, vec![], None)]
        ),
        parse_tree("原:1-10(=勹:1-2,:3-10)"),
    );
}

#[test]
fn lays_trees_out_with_the_leaves_in_the_bottom_row_and_each_part_over_those_under_it() {
    let tree = parse_tree("働:1-13(亻=人:1-2,動:3-13(重:3-11(丿:3,里:4-11),力:12-13))");
    let placed = layout(&tree);
    assert_eq!(
        vec!["働", "亻", "動", "重", "丿", "里", "力"],
        placed.iter().map(|p| p.part.text.as_str()).collect::<Vec<_>>()
    );
    let at = |text: &str| placed.iter().find(|p| p.part.text == text).map(|p| (p.column, p.row)).unwrap();
    // 亻 丿 里 力 in the bottom row, though 亻 and 力 are less deep
    assert_eq!((0.0, 3), at("亻"));
    assert_eq!((1.0, 3), at("丿"));
    assert_eq!((2.0, 3), at("里"));
    assert_eq!((3.0, 3), at("力"));
    // Each part over the leaves under it
    assert_eq!((1.5, 2), at("重"));
    assert_eq!((2.0, 1), at("動"));
    assert_eq!((1.5, 0), at("働"));
    assert_eq!(
        vec![None, Some("働"), Some("働"), Some("動"), Some("重"), Some("重"), Some("動")],
        placed
            .iter()
            .map(|p| p.parent.map(|i| placed[i].part.text.as_str()))
            .collect::<Vec<_>>()
    );
    // Two equal parts each in their place
    assert_eq!(
        vec![0.5, 0.0, 1.0],
        layout(&parse_tree("林:1-8(木:1-4,木:5-8)"))
            .iter()
            .map(|p| p.column)
            .collect::<Vec<_>>()
    );
}

#[test]
fn the_apps_data() {
    let strokes = KanjiStrokes::app();
    let work = strokes.get("働").unwrap();
    assert_eq!(13, work.strokes.len());
    assert_eq!(13, work.numbers.iter().flatten().count());
    assert_eq!(
        vec!["亻", "動"],
        work.tree.parts.iter().map(|p| p.text.as_str()).collect::<Vec<_>>()
    );
    assert_eq!(Some("人".to_string()), work.tree.parts[0].kanji);
    assert_eq!(
        vec!["重", "力"],
        work.tree.parts[1].parts.iter().map(|p| p.text.as_str()).collect::<Vec<_>>()
    );
    // Each stroke in the root, once
    assert_eq!((1..=13).collect::<Vec<_>>(), work.tree.strokes);
    assert!(strokes.has("鬱"));
    // 乘's 禾 is only its 丿: one part, the 丿
    assert_eq!(
        vec!["丿", "木", "北"],
        strokes
            .get("乘")
            .unwrap()
            .tree
            .parts
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>()
    );
    // Kana aren't kanji
    assert!(!strokes.has("あ"));
}
