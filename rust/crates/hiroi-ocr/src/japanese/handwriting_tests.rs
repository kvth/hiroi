use std::time::Instant;

use super::*;

/// The pad's side, as on a phone (px)
const PAD: f32 = 900.0;

/// `kanji`'s strokes as KanjiVG has them, written in the pad: a little smaller than it and off its middle
fn written(kanji: &str) -> Vec<Vec<Point>> {
    KanjiStrokes::app()
        .get(kanji)
        .unwrap()
        .strokes
        .iter()
        .map(|d| polyline(d).into_iter().map(|(x, y)| (x * 6.5 + 60.0, y * 6.5 + 110.0)).collect())
        .collect()
}

/// A little random number generator, so the tests write the same each time
struct Wobble(u64);

impl Wobble {
    /// -1 to 1
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as f32 / (1u64 << 31) as f32) * 2.0 - 1.0
    }
}

/// `strokes` written by a less steady hand: each stroke moved and stretched a little (by up to
/// `amount` of the pad), its points wobbling, as a finger writes
fn shaky(strokes: &[Vec<Point>], amount: f32, seed: u64) -> Vec<Vec<Point>> {
    let mut w = Wobble(seed);
    let a = amount * PAD;
    strokes
        .iter()
        .map(|s| {
            let (dx, dy, stretch) = (w.next() * a, w.next() * a, 1.0 + w.next() * amount * 2.0);
            let (mx, my) = (
                s.iter().map(|p| p.0).sum::<f32>() / s.len() as f32,
                s.iter().map(|p| p.1).sum::<f32>() / s.len() as f32,
            );
            s.iter()
                .map(|&(x, y)| {
                    (
                        mx + (x - mx) * stretch + dx + w.next() * a * 0.3,
                        my + (y - my) * stretch + dy + w.next() * a * 0.3,
                    )
                })
                .collect()
        })
        .collect()
}

fn recognize(strokes: &[Vec<Point>], strict: bool) -> Vec<String> {
    Templates::app().recognize(strokes, PAD, PAD, strict, 10)
}

fn rank(kanji: &str, strokes: &[Vec<Point>], strict: bool) -> Option<usize> {
    recognize(strokes, strict).iter().position(|k| k == kanji)
}

#[test]
fn reads_kanjivgs_paths() {
    // Lines, absolute and relative, H and V
    assert_eq!(
        vec![(10.0, 20.0), (30.0, 20.0), (30.0, 25.0), (40.0, 25.0)],
        polyline("M10,20L30,20v5h10")
    );
    // A curve ends where it says, through points between
    let curve = polyline("M0,0c10,0,20,10,20,20");
    assert_eq!(1 + CURVE_STEPS, curve.len());
    assert_eq!((20.0, 20.0), *curve.last().unwrap());
    // S mirrors the last control point: the curve goes on smoothly
    let smooth = polyline("M0,0C0,10,10,10,10,0S20,-10,20,0");
    assert_eq!((20.0, 0.0), *smooth.last().unwrap());
    assert!(smooth[CURVE_STEPS + CURVE_STEPS / 2].1 < 0.0);
    // Numbers after a Z don't loop forever; letters it doesn't know are nothing
    assert_eq!(vec![(0.0, 0.0), (5.0, 0.0), (0.0, 0.0)], polyline("M0,0L5,0Z3,3"));
    assert!(polyline("M0,0A5,5,0,0,1,10,10").is_empty());
}

#[test]
fn takes_points_evenly_along_a_stroke() {
    let shape = resample(&[(0.0, 0.0), (1.0, 0.0), (1.0, 0.5)]);
    assert_eq!(1.5, shape.length);
    assert_eq!((0.0, 0.0), shape.points[0]);
    assert_eq!((1.0, 0.5), shape.points[POINTS - 1]);
    assert!((shape.points[10].0 - 1.0).abs() < 1e-5 && (shape.points[10].1 - 0.0).abs() < 1e-5);
    // A dot is its point all along
    assert_eq!([(3.0, 4.0); POINTS], resample(&[(3.0, 4.0)]).points);
}

#[test]
fn pairs_rows_and_columns_as_cheaply_as_can_be() {
    let cost = [4.0, 1.0, 3.0, 2.0, 0.0, 5.0, 3.0, 2.0, 2.0];
    assert_eq!(vec![1, 0, 2], assignment(&cost, 3));
    let cost = [1.0, 9.0, 9.0, 1.0];
    assert_eq!(vec![0, 1], assignment(&cost, 2));
}

#[test]
fn only_kanji_and_radicals_are_found() {
    let templates = Templates::app();
    assert!(templates.len() > 6000, "{}", templates.len());
    assert!(
        templates
            .templates
            .iter()
            .filter(|t| t.found)
            .all(|t| written_kanji::of(&t.kanji).as_deref() == Some(t.kanji.as_str()))
    );
    // Kana are there to check, not to find
    assert!(templates.has("あ") && templates.has("ア"));
    assert!(templates.templates.iter().filter(|t| t.kanji == "あ").all(|t| !t.found));
    assert!(!recognize(&kana("あ"), false).contains(&"あ".to_string()));
    // Each kanji once among the candidates, as its nearest form
    let found = recognize(&written("主"), false);
    assert_eq!(found.len(), found.iter().collect::<HashSet<_>>().len(), "{found:?}");
}

/// A kana's strokes, written as [written] writes a kanji's
fn kana(character: &str) -> Vec<Vec<Point>> {
    StrokeForms::app().of(character)[0]
        .strokes
        .iter()
        .map(|d| polyline(d).into_iter().map(|(x, y)| (x * 6.5 + 60.0, y * 6.5 + 110.0)).collect())
        .collect()
}

#[test]
fn a_kanjis_other_forms_are_found_and_checked_as_it() {
    // 主 with its vertical stroke last
    let form = &StrokeForms::app().of("主").into_iter().find(|f| f.name == "VtLst").unwrap();
    let strokes: Vec<Vec<Point>> = form
        .strokes
        .iter()
        .map(|d| polyline(d).into_iter().map(|(x, y)| (x * 6.5 + 60.0, y * 6.5 + 110.0)).collect())
        .collect();
    assert_eq!(Some(0), rank("主", &strokes, true));
    let checked = Templates::app().check(&strokes, PAD, PAD, "主").unwrap();
    assert_eq!((Vec::<Mistake>::new(), "VtLst"), (checked.mistakes, checked.form.as_str()));
    // As its main form: that form
    assert_eq!("", Templates::app().check(&written("主"), PAD, PAD, "主").unwrap().form);
    // A kana is checked too
    assert_eq!(Vec::<Mistake>::new(), Templates::app().check(&kana("あ"), PAD, PAD, "あ").unwrap().mistakes);
}

#[test]
fn each_kanji_written_as_kanjivg_has_it_is_found_first() {
    let started = Instant::now();
    let templates = Templates::app();
    println!("templates: {} in {:?}", templates.len(), started.elapsed());
    // Every 20th kanji, strict and not (every 80th unoptimized, which is ten times slower)
    let (mut first, mut tried) = (0, 0);
    for t in templates.templates.iter().filter(|t| t.found && t.form == 0).step_by(if cfg!(debug_assertions) { 80 } else { 20 }) {
        let strokes = written(&t.kanji);
        tried += 1;
        let found = recognize(&strokes, false);
        if found.first() == Some(&t.kanji) {
            first += 1;
        } else {
            println!("{} found as {:?}", t.kanji, &found[..found.len().min(3)]);
        }
        assert!(found.contains(&t.kanji), "{} not among {:?}", t.kanji, found);
        assert_eq!(
            Some(0),
            rank(&t.kanji, &strokes, true).map(|r| r.min(found.iter().position(|k| *k == t.kanji).unwrap()))
        );
    }
    println!("first {first} of {tried}");
    assert!(first as f32 >= 0.97 * tried as f32, "first {first} of {tried}");
}

#[test]
fn a_shaky_hand_still_finds_it() {
    let kanji = [
        "日", "本", "語", "字", "書", "右", "左", "雨", "電", "話", "東", "京", "駅", "食", "飲", "見", "聞", "読", "強", "勉",
    ];
    let (mut first, mut five) = (0, 0);
    for (i, k) in kanji.iter().enumerate() {
        let strokes = shaky(&written(k), 0.02, i as u64 + 1);
        match rank(k, &strokes, false) {
            Some(0) => first += 1,
            Some(r) if r < 5 => five += 1,
            other => println!("{k}: {other:?} {:?}", recognize(&strokes, false)),
        }
    }
    println!("first {first}, in the first five {} of {}", first + five, kanji.len());
    assert!(first >= 17 && first + five >= 19, "first {first}, five {five}");
}

#[test]
fn the_order_and_way_round_dont_matter_unless_strict() {
    // 右 is written ノ then 一, 左 一 then ノ: written in 左's order, 右 is still found first, but
    // strictly 左's way loses to kanji written in their order
    let strokes = written("右");
    let mut swapped = strokes.clone();
    swapped.swap(0, 1);
    assert_eq!(Some(0), rank("右", &swapped, false));
    // Strictly it comes second, the kanji the strokes look most like, marked as written wrongly
    let strict = Templates::app().candidates(&swapped, PAD, PAD, true, 10);
    assert_eq!(
        Candidate {
            kanji: "右".into(),
            mistakes: 1
        },
        strict[1]
    );
    assert_eq!(0, strict[0].mistakes);
    // Written wrongly twice over, it's still there to check
    let mut twice = swapped.clone();
    twice[4].reverse();
    assert_eq!(
        Candidate {
            kanji: "右".into(),
            mistakes: 2
        },
        Templates::app().candidates(&twice, PAD, PAD, true, 10)[1]
    );
    assert!(
        Templates::app()
            .candidates(&swapped, PAD, PAD, false, 10)
            .iter()
            .take(1)
            .all(|c| c.kanji == "右")
    );
    // A stroke written the other way round: strictly, kanji that look like it (晝, 畫) have that
    // stroke too, written as wrongly, so it's still first, and check says which stroke it was
    let mut reversed = written("書");
    reversed[5].reverse();
    assert_eq!(Some(0), rank("書", &reversed, false));
    assert_eq!(Some(0), rank("書", &reversed, true));
    let checked = Templates::app().check(&reversed, PAD, PAD, "書").unwrap();
    assert_eq!(vec![Mistake::Direction { written: 5, stroke: 5 }], checked.mistakes);
    // Written as it's meant to be, it's first either way
    assert_eq!(Some(0), rank("書", &written("書"), true));
}

#[test]
fn says_which_strokes_were_written_wrongly() {
    let templates = Templates::app();
    let check = |strokes: &[Vec<Point>], kanji: &str| templates.check(strokes, PAD, PAD, kanji).unwrap();
    // As meant: nothing, and the kanji's strokes where they were written
    let right = check(&written("右"), "右");
    assert_eq!(Vec::<Mistake>::new(), right.mistakes);
    assert_eq!(5, right.strokes.len());
    let first = written("右")[0][0];
    let shown = right.strokes[0][0];
    assert!(
        (first.0 - shown.0).abs() < 2.0 && (first.1 - shown.1).abs() < 2.0,
        "{first:?} {shown:?}"
    );
    // Out of order: one of the two swapped (the first in the kanji's order is kept)
    let mut swapped = written("右");
    swapped.swap(0, 1);
    let found = check(&swapped, "右").mistakes;
    assert_eq!(1, found.len(), "{found:?}");
    assert!(
        matches!(
            found[0],
            Mistake::Order { written: 0, stroke: 1 } | Mistake::Order { written: 1, stroke: 0 }
        ),
        "{found:?}"
    );
    // The other way round
    let mut reversed = written("右");
    reversed[1].reverse();
    assert_eq!(vec![Mistake::Direction { written: 1, stroke: 1 }], check(&reversed, "右").mistakes);
    // Missing, and one too many
    let mut missing = written("右");
    missing.remove(3);
    assert_eq!(vec![Mistake::Missing { stroke: 3 }], check(&missing, "右").mistakes);
    let mut extra = written("右");
    extra.push(vec![(800.0, 100.0), (850.0, 150.0)]);
    assert_eq!(vec![Mistake::Extra { written: 5 }], check(&extra, "右").mistakes);
    // A shaky hand writing it right makes no mistakes
    assert_eq!(Vec::<Mistake>::new(), check(&shaky(&written("書"), 0.015, 7), "書").mistakes);
    // A stroke that isn't the one it's paired with
    let mut odd = written("右");
    odd[2] = vec![(100.0, 800.0), (800.0, 120.0)];
    assert_eq!(vec![Mistake::Shape { written: 2, stroke: 2 }], check(&odd, "右").mistakes);
    // A character it doesn't know; nothing written
    assert_eq!(None, templates.check(&written("右"), PAD, PAD, "a"));
    assert_eq!(Vec::<Mistake>::new(), check(&[], "右").mistakes);
}

#[test]
fn quick_enough() {
    let templates = Templates::app();
    let strokes = shaky(&written("議"), 0.02, 3);
    let started = Instant::now();
    for _ in 0..5 {
        templates.recognize(&strokes, PAD, PAD, true, 10);
    }
    let each = started.elapsed() / 5;
    println!("議 (20 strokes) in {each:?}");
    // Optimized, as the app is (27 ms on a desktop); unoptimized it's ten times slower
    if !cfg!(debug_assertions) {
        assert!(each.as_millis() < 150, "{each:?}");
    }
}

#[test]
fn draws_what_was_written_for_ocr() {
    let line = picture(&[vec![(100.0, 450.0), (800.0, 450.0)]], PAD, PAD, 48);
    assert_eq!((48, 48), (line.width, line.height));
    let grey = |x: i32, y: i32| line.get(x, y) & 0xff;
    // The line across the middle is black, the rest white
    assert_eq!(0, grey(24, 24));
    assert_eq!(255, grey(24, 4));
    assert_eq!(255, grey(2, 24));
    // Nothing written: all white
    let empty = picture(&[], PAD, PAD, 48);
    assert!(empty.pixels.iter().all(|&p| p == -1));
}
