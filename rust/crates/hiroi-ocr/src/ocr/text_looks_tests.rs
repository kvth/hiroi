use super::*;

/// Kotlin's `Random(seed)` (XorWow), for the test's leaves as the Kotlin test has them
struct Random {
    x: i32,
    y: i32,
    z: i32,
    w: i32,
    v: i32,
    addend: i32,
}

impl Random {
    fn new(seed: i32) -> Random {
        let (seed1, seed2) = (seed, seed >> 31);
        let mut random = Random { x: seed1, y: seed2, z: 0, w: 0, v: !seed1, addend: (seed1 << 10) ^ ((seed2 as u32) >> 4) as i32 };
        for _ in 0..64 {
            random.next();
        }
        random
    }

    fn next(&mut self) -> i32 {
        let mut t = self.x;
        t ^= ((t as u32) >> 2) as i32;
        self.x = self.y;
        self.y = self.z;
        self.z = self.w;
        let v0 = self.v;
        self.w = v0;
        t = (t ^ (t << 1)) ^ v0 ^ (v0 << 4);
        self.v = t;
        self.addend = self.addend.wrapping_add(362437);
        t.wrapping_add(self.addend)
    }

    /// `nextInt(until)` for an `until` that isn't a power of two
    fn next_int(&mut self, until: i32) -> usize {
        loop {
            let bits = ((self.next() as u32) >> 1) as i32;
            let v = bits % until;
            if bits.wrapping_sub(v).wrapping_add(until - 1) >= 0 {
                return v as usize;
            }
        }
    }
}

/// A row 60 pixels high of glyphs "characters" (each a ring of strokes `stroke` thick), on the picture's colours
struct Row {
    w: i32,
    h: i32,
    cells: Vec<Option<[i32; 4]>>,
    pixels: Vec<i32>,
}

impl Row {
    fn new(stroke: i32, outline: i32, fill: i32, edge: i32, ground: impl Fn(i32, i32) -> i32) -> Row {
        let (w, h) = (400, 120);
        let cells: Vec<Option<[i32; 4]>> = (0..6).map(|k| Some([20 + k * 60, 20 + k * 60 + 60, 0, h])).collect();
        let mut pixels: Vec<i32> = (0..w * h).map(|i| ground(i % w, i / w)).collect();
        for cell in cells.iter().flatten() {
            // A square glyph 40 wide in the middle of its cell, from 40 to 80 down: a ring of strokes
            let x0 = cell[0] + 10;
            for y in 40..80 {
                for x in x0..x0 + 40 {
                    if x < x0 + stroke || x >= x0 + 40 - stroke || y < 40 + stroke || y >= 80 - stroke {
                        pixels[(y * w + x) as usize] = fill;
                    }
                }
            }
        }
        // The outline: `edge` pixels around the strokes, round at the corners as a stroked outline is
        if edge > 0 {
            let strokes: Vec<bool> = pixels.iter().map(|&p| p == fill).collect();
            for y in 0..h {
                for x in 0..w {
                    if strokes[(y * w + x) as usize] {
                        continue;
                    }
                    let mut near = false;
                    for dy in -edge..=edge {
                        for dx in -edge..=edge {
                            let (xx, yy) = (x + dx, y + dy);
                            if dx * dx + dy * dy <= edge * edge && (0..w).contains(&xx) && (0..h).contains(&yy) && strokes[(yy * w + xx) as usize] {
                                near = true;
                            }
                        }
                    }
                    if near {
                        pixels[(y * w + x) as usize] = outline;
                    }
                }
            }
        }
        Row { w, h, cells, pixels }
    }

    fn look(&self) -> Option<TextLook> {
        let picture = Picture::new(self.w, self.h, self.pixels.clone());
        let background = self.pixels[0];
        let mask: Vec<bool> = self.pixels.iter().map(|&p| test_distance(p, background) > 60).collect();
        measure(&picture, &mask, &vec![false; (self.w * self.h) as usize], background, &self.cells, false)
    }
}

fn test_distance(a: i32, b: i32) -> i32 {
    (0..3).map(|k| (((a >> (8 * k)) & 0xff) - ((b >> (8 * k)) & 0xff)).abs()).max().unwrap()
}

fn near(expected: i32, actual: i32) -> bool {
    (0..3).all(|k| (((expected >> (8 * k)) & 0xff) - ((actual >> (8 * k)) & 0xff)).abs() <= 24)
}

fn hex(c: i32) -> String {
    format!("#{:06x}", c & 0xffffff)
}

fn assert_close(expected: f32, actual: f32, delta: f32) {
    assert!((expected - actual).abs() <= delta, "expected {expected}, was {actual}");
}

#[test]
fn plain_text_has_its_colour_and_strokes() {
    let look = Row::new(4, 0, 0x202020, 0, |_, _| 0xfafafa).look().unwrap();
    assert!(near(0x202020, look.ink), "{}", hex(look.ink));
    assert!(near(0xfafafa, look.background), "{}", hex(look.background));
    assert_eq!(None, look.outline);
    assert_close(4.0, look.stroke, 1.2);
    // Each glyph's ink: 40 square in its cell
    for (k, glyph) in look.glyphs.iter().enumerate() {
        let k = k as f32;
        assert_eq!(Some(BoxF::new(30.0 + k * 60.0, 40.0, 70.0 + k * 60.0, 80.0)), *glyph);
    }
}

#[test]
fn bold_text_has_thicker_strokes() {
    let look = Row::new(9, 0, 0x202020, 0, |_, _| 0xfafafa).look().unwrap();
    assert_close(9.0, look.stroke, 2.0);
}

#[test]
fn a_subtitle_on_leaves_is_white_with_its_black_outline() {
    // Leaves: greens and browns, light and dark, all over
    let mut random = Random::new(1);
    let colours = [0x2e5a1c, 0x6b8e23, 0x3b2f1e, 0x8b7d5a, 0x1c2a12, 0xa0b070];
    let leaves: Vec<i32> = (0..400 * 120).map(|_| colours[random.next_int(6)]).collect();
    let row = Row::new(5, 0x000000, 0xffffff, 4, |x, y| leaves[(y * 400 + x) as usize]);
    let look = row.look().unwrap();
    assert!(near(0xffffff, look.ink), "{}", hex(look.ink));
    assert!(look.outline.is_some_and(|o| near(0x000000, o)), "{:?}", look.outline.map(hex));
    assert_close(4.0, look.outline_width, 1.0);
    // Its glyphs' ink includes the outline
    assert_close(48.0, look.glyphs[0].unwrap().width(), 2.0);
}

#[test]
fn a_signs_blue_text_has_its_white_outline_not_the_boards_colour() {
    let look = Row::new(8, 0xf0f4f8, 0x3868a8, 6, |_, _| 0x807a70).look().unwrap();
    assert!(near(0x3868a8, look.ink), "{}", hex(look.ink));
    assert!(look.outline.is_some_and(|o| near(0xf0f4f8, o)), "{:?}", look.outline.map(hex));
    assert_close(6.0, look.outline_width, 1.5);
}

#[test]
fn a_shadow_is_the_ring_around_the_strokes() {
    // White text with a dark blur around it, on a light sky: the shadow is what makes it read
    let row = Row::new(5, 0x404040, 0xffffff, 4, |_, _| 0xc8d8f0);
    // The "outline" blurred: from dark next to the strokes to the sky further out
    let look = row.look().unwrap();
    assert!(near(0xffffff, look.ink), "{}", hex(look.ink));
    assert!(look.outline.is_some() || look.shadow.is_some(), "{:?} {:?}", look.outline, look.shadow);
}
