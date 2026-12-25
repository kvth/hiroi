use super::*;

#[test]
fn a_hole_in_a_gradient_is_filled_with_the_gradient() {
    // Red rising from left to right, blue from top to bottom; text taken out of the middle
    let (w, h) = (200, 100);
    let picture = Picture::new(w, h, (0..w * h).map(|i| (0xff << 24) | ((i % w * 255 / (w - 1)) << 16) | (i / w * 255 / (h - 1))).collect());
    let hole: Vec<bool> = (0..w * h).map(|i| (60..140).contains(&(i % w)) && (30..70).contains(&(i / w))).collect();
    let filled = fill(&picture, &hole);
    for i in 0..(w * h) as usize {
        if !hole[i] {
            assert_eq!(picture.pixels[i], filled.pixels[i]);
        } else {
            let at = i as i32;
            let red = (filled.pixels[i] >> 16) & 0xff;
            let blue = filled.pixels[i] & 0xff;
            assert!((red - at % w * 255 / (w - 1)).abs() <= 40, "{i}: red {red}");
            assert!((blue - at / w * 255 / (h - 1)).abs() <= 40, "{i}: blue {blue}");
        }
    }
}

#[test]
fn a_flat_background_stays_flat() {
    let picture = Picture::new(
        50,
        50,
        (0..2500).map(|i| if (20..=30).contains(&(i % 50)) && (20..=30).contains(&(i / 50)) { 0xff000000u32 as i32 } else { 0xff336699u32 as i32 }).collect(),
    );
    let filled = fill(&picture, &(0..2500).map(|i| (18..=32).contains(&(i % 50)) && (18..=32).contains(&(i / 50))).collect::<Vec<_>>());
    assert!(filled.pixels.iter().all(|&p| p == 0xff336699u32 as i32));
}

#[test]
fn a_turned_glyph_covers_its_turned_box() {
    // A glyph 40 by 10 at (50, 50), turned 90°: 10 wide and 40 high on the screen
    let covered = covered(100, 100, 0, 0, &[BoxF::new(30.0, 45.0, 70.0, 55.0)], 90.0, 0.0);
    assert!(covered[30 * 100 + 50]);
    assert!(covered[68 * 100 + 50]);
    assert!(!covered[50 * 100 + 35]);
    assert!(!covered[50 * 100 + 65]);
}
