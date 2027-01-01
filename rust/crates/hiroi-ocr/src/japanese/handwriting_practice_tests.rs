use super::*;

/// The pad's side, as on a phone (px)
const PAD: f32 = 900.0;

/// `character`'s strokes in its form `form`, written in the pad `scale` times KanjiVG's size, moved by `offset`
fn written_as(character: &str, form: &str, scale: f32, offset: Point) -> Vec<Vec<Point>> {
    StrokeForms::app()
        .of(character)
        .into_iter()
        .find(|f| f.name == form)
        .unwrap()
        .strokes
        .iter()
        .map(|d| polyline(d).into_iter().map(|(x, y)| (x * scale + offset.0, y * scale + offset.1)).collect())
        .collect()
}

/// Its main form, about as big as the pad
fn written(character: &str) -> Vec<Vec<Point>> {
    written_as(character, "", 7.5, (40.0, 30.0))
}

/// Each stroke of `strokes` checked as it's written, the ones before it as they are
fn each(strokes: &[Vec<Point>], character: &str) -> Vec<StrokeChecked> {
    (1..=strokes.len()).map(|n| check_stroke(&strokes[..n], PAD, PAD, character).unwrap()).collect()
}

fn verdicts(strokes: &[Vec<Point>], character: &str) -> Vec<Verdict> {
    each(strokes, character).into_iter().map(|c| c.verdict).collect()
}

/// A finger's strokes: each moved and stretched a little (up to `amount` of the pad), wobbling
fn shaky(strokes: &[Vec<Point>], amount: f32, seed: u64) -> Vec<Vec<Point>> {
    let mut state = seed;
    let mut next = move || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((state >> 33) as f32 / (1u64 << 31) as f32) * 2.0 - 1.0
    };
    let a = amount * PAD;
    strokes
        .iter()
        .map(|s| {
            let (dx, dy, stretch) = (next() * a, next() * a, 1.0 + next() * amount * 2.0);
            let n = s.len() as f32;
            let (mx, my) = (s.iter().map(|p| p.0).sum::<f32>() / n, s.iter().map(|p| p.1).sum::<f32>() / n);
            s.iter()
                .map(|&(x, y)| (mx + (x - mx) * stretch + dx + next() * a * 0.3, my + (y - my) * stretch + dy + next() * a * 0.3))
                .collect()
        })
        .collect()
}

#[test]
fn each_stroke_written_as_meant_is_right_and_the_last_says_its_done() {
    let checked = each(&written("右"), "右");
    assert_eq!(vec![Verdict::Right; 5], checked.iter().map(|c| c.verdict).collect::<Vec<_>>());
    assert_eq!(vec![false, false, false, false, true], checked.iter().map(|c| c.done).collect::<Vec<_>>());
    assert!(checked.iter().all(|c| c.total == 5 && c.form.is_empty()));
    assert_eq!((0..5).collect::<Vec<_>>(), checked.iter().map(|c| c.stroke).collect::<Vec<_>>());
    // Where the stroke meant goes: where it was written
    let first = written("右")[1][0];
    let meant = checked[1].meant[0];
    assert!((first.0 - meant.0).abs() < 25.0 && (first.1 - meant.1).abs() < 25.0, "{first:?} {meant:?}");
    // Nothing written, or a character it doesn't know
    assert_eq!(None, check_stroke(&[], PAD, PAD, "右"));
    assert_eq!(None, check_stroke(&written("右"), PAD, PAD, "a"));
}

#[test]
fn every_form_written_as_kanjivg_has_it_is_right_stroke_by_stroke() {
    let forms = StrokeForms::app();
    let mut characters: Vec<&str> = forms.characters().collect();
    characters.sort_unstable();
    characters.dedup();
    let mut wrong = Vec::new();
    let step = if cfg!(debug_assertions) { 40 } else { 7 };
    for c in characters.iter().step_by(step) {
        for form in forms.of(c) {
            let strokes = written_as(c, &form.name, 7.5, (40.0, 30.0));
            let found = verdicts(&strokes, c);
            if found.iter().any(|v| *v != Verdict::Right) {
                wrong.push(format!("{c} {}: {found:?}", form.name));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn written_smaller_elsewhere_or_by_a_shaky_hand_its_still_right() {
    for c in ["日", "本", "語", "書", "右", "電", "話", "駅", "飲", "強", "あ", "ぬ", "を", "シ", "ツ", "ン", "ソ"] {
        assert_eq!(vec![Verdict::Right; written(c).len()], verdicts(&written_as(c, "", 3.5, (380.0, 420.0)), c), "{c} small");
        for seed in 1..=3 {
            assert_eq!(vec![Verdict::Right; written(c).len()], verdicts(&shaky(&written(c), 0.02, seed), c), "{c} shaky {seed}");
        }
    }
}

#[test]
fn says_a_stroke_was_the_other_way_round_out_of_order_or_none_of_its_strokes() {
    // 右's second stroke, 一, written right to left
    let mut reversed = written("右");
    reversed[1].reverse();
    assert_eq!(Verdict::Direction, check_stroke(&reversed[..2], PAD, PAD, "右").unwrap().verdict);
    // 一 first, as 左 is written: it's 右's stroke 2
    let strokes = written("右");
    assert_eq!(Verdict::Order { stroke: 1 }, check_stroke(&strokes[1..2], PAD, PAD, "右").unwrap().verdict);
    // 口's first stroke where 右's 一 goes next
    let mut wrong = strokes[..1].to_vec();
    wrong.push(strokes[3].clone());
    assert_eq!(Verdict::Order { stroke: 3 }, check_stroke(&wrong, PAD, PAD, "右").unwrap().verdict);
    // A stroke 右 doesn't have: up and down through its middle
    let mut through = strokes[..2].to_vec();
    through.push(vec![(450.0, 100.0), (450.0, 450.0), (450.0, 800.0)]);
    assert_eq!(Verdict::Shape, check_stroke(&through, PAD, PAD, "右").unwrap().verdict);
    // In the wrong place: 二's long stroke above its short one
    let ni = written("二");
    let up = 2.0 * ni[0][0].1 - ni[1][0].1;
    let above: Vec<Point> = ni[1].iter().map(|&(x, y)| (x, y - ni[1][0].1 + up)).collect();
    assert_eq!(Verdict::Shape, check_stroke(&[ni[0].clone(), above], PAD, PAD, "二").unwrap().verdict);
    // Once it's all written, another stroke is one too many
    let mut extra = strokes.clone();
    extra.push(vec![(100.0, 100.0), (200.0, 200.0)]);
    let checked = check_stroke(&extra, PAD, PAD, "右").unwrap();
    assert_eq!((Verdict::Extra, false), (checked.verdict, checked.done));
}

#[test]
fn a_kanjis_other_forms_count() {
    // 主 with its vertical stroke last (KanjiVG's VtLst)
    let strokes = written_as("主", "VtLst", 7.5, (40.0, 30.0));
    let checked = each(&strokes, "主");
    assert_eq!(vec![Verdict::Right; 5], checked.iter().map(|c| c.verdict).collect::<Vec<_>>());
    assert_eq!("VtLst", checked[4].form);
    assert!(checked[4].done);
    // Written as its main form, it's the main form
    assert_eq!("", each(&written("主"), "主")[4].form);
    // 僅 printed outside the Jōyō list, a stroke less
    let short = written_as("僅", "Hyougai", 7.5, (40.0, 30.0));
    let last = each(&short, "僅").pop().unwrap();
    assert_eq!((Verdict::Right, true, 12), (last.verdict, last.done, last.total));
}

#[test]
fn kana_that_look_alike_are_told_apart_by_their_strokes() {
    // シ's last stroke goes up, ツ's down
    let shi = written("シ");
    let tsu = written("ツ");
    let mut mixed = tsu[..2].to_vec();
    mixed.push(shi[2].clone());
    assert_ne!(Verdict::Right, check_stroke(&mixed, PAD, PAD, "ツ").unwrap().verdict);
    // ソ's second stroke goes down from the top, ン's up from the bottom
    let so = written("ソ");
    let n = written("ン");
    let mut mixed = so[..1].to_vec();
    mixed.push(n[1].clone());
    assert_ne!(Verdict::Right, check_stroke(&mixed, PAD, PAD, "ソ").unwrap().verdict);
    // が's dakuten: small strokes with a way round
    let ga = written("が");
    let mut dot = ga.clone();
    let last = dot.len() - 1;
    dot[last].reverse();
    assert_eq!(Verdict::Direction, check_stroke(&dot, PAD, PAD, "が").unwrap().verdict);
}

#[test]
fn guides_where_the_strokes_go() {
    // Nothing written: the main form in the pad's square
    let empty = guide(&[], PAD, PAD, "右").unwrap();
    assert_eq!(("", 5), (empty.form.as_str(), empty.strokes.len()));
    let kanjivg = written_as("右", "", PAD / KANJIVG_SIDE, (0.0, 0.0));
    assert!((empty.strokes[0][0].0 - kanjivg[0][0].0).abs() < 0.5);
    // A wide pad: the square in its middle
    let wide = guide(&[], 1200.0, 600.0, "右").unwrap();
    let in_square = written_as("右", "", 600.0 / KANJIVG_SIDE, (300.0, 0.0));
    assert!((wide.strokes[0][0].0 - in_square[0][0].0).abs() < 0.5);
    // Written small elsewhere: the strokes still to come go there too
    let small = written_as("右", "", 3.5, (380.0, 420.0));
    let placed = guide(&small[..3], PAD, PAD, "右").unwrap();
    let (meant, shown) = (small[3][0], placed.strokes[3][0]);
    assert!((meant.0 - shown.0).abs() < 20.0 && (meant.1 - shown.1).abs() < 20.0, "{meant:?} {shown:?}");
    // In the form the strokes so far are written in
    let shu = written_as("主", "VtLst", 7.5, (40.0, 30.0));
    assert_eq!("VtLst", guide(&shu[..3], PAD, PAD, "主").unwrap().form);
    assert_eq!(None, guide(&[], PAD, PAD, "a"));
}

#[test]
fn a_stroke_that_leaves_no_room_for_the_rest_is_wrong() {
    let moved = |c: &str, dx: f32, dy: f32| written_as(c, "", 7.5, (40.0 + dx, 30.0 + dy));
    // 休's first stroke, big enough to say how big 休 is, at the right edge: 木 doesn't fit
    let right = moved("休", 400.0, 0.0);
    let checked = check_stroke(&right[..1], PAD, PAD, "休").unwrap();
    assert_eq!((Verdict::NoRoom { side: Side::Right }, 0, false), (checked.verdict, checked.stroke, checked.done));
    // The stroke to write again, where it goes in the square
    assert_eq!(guide(&[], PAD, PAD, "休").unwrap().strokes[0], checked.meant);
    // 三's first stroke at the bottom
    let low = moved("三", 0.0, 550.0);
    assert_eq!(Verdict::NoRoom { side: Side::Bottom }, check_stroke(&low[..1], PAD, PAD, "三").unwrap().verdict);
    // A little off is fine
    for (dx, dy) in [(60.0, 0.0), (-60.0, 0.0), (0.0, 60.0), (0.0, -60.0)] {
        for c in ["休", "三", "語", "川", "国"] {
            assert_eq!(vec![Verdict::Right; written(c).len()], verdicts(&moved(c, dx, dy), c), "{c} {dx} {dy}");
        }
    }
    // The last one leaves nothing to fit
    assert_eq!(Verdict::Right, check_stroke(&moved("一", 100.0, 350.0), PAD, PAD, "一").unwrap().verdict);
    // A wide pad: the square in its middle counts
    let wide: Vec<Vec<Point>> = written("休").iter().map(|s| s.iter().map(|&(x, y)| (x + 700.0, y)).collect()).collect();
    assert_eq!(Verdict::NoRoom { side: Side::Right }, check_stroke(&wide[..1], 1500.0, PAD, "休").unwrap().verdict);
}

#[test]
fn a_shaky_hand_leaves_room() {
    let forms = StrokeForms::app();
    let mut characters: Vec<&str> = forms.characters().collect();
    characters.sort_unstable();
    characters.dedup();
    let (mut strokes, mut found) = (0, Vec::new());
    for (i, c) in characters.iter().step_by(if cfg!(debug_assertions) { 40 } else { 7 }).enumerate() {
        for scale in [5.0, 7.5, 8.2] {
            let offset = (PAD - KANJIVG_SIDE * scale) / 2.0;
            let shaky = shaky(&written_as(c, "", scale, (offset, offset)), 0.03, i as u64);
            for (k, v) in verdicts(&shaky, c).into_iter().enumerate() {
                strokes += 1;
                if matches!(v, Verdict::NoRoom { .. }) {
                    found.push(format!("{c} {scale} {k} {v:?}"));
                }
            }
        }
    }
    assert!(found.is_empty(), "{} of {strokes}: {found:?}", found.len());
}
