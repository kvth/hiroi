//! A box's translation laid out over its text, as the app's TranslatedText and Google Lens draw
//! one: on the text's background, in its colour, as big as its characters at most, filling the
//! room the text took, smaller (to half their size) where it doesn't fit. A translation that
//! doesn't fit even small gets more room: a column of vertical text wider, the rest taller, within
//! the picture. The Kotlin app's TranslatedText.kt (JavaFX's text measured there, Pango's here);
//! the overlay's page draws it.

use gtk::pango;
use gtk::prelude::*;
use hiroi_core::screen_source::BoxF;
use hiroi_core::screen_text::ScreenBlock;

use crate::screen_decor;

/// In the picture's pixels: `lines` of `size` pixels from `area`'s top, centred in a column's
/// area, else from its left
#[derive(Debug, Clone, PartialEq)]
pub struct TranslatedText {
    pub area: BoxF,
    pub lines: Vec<String>,
    pub size: f64,
    pub line_height: f64,
    pub centred: bool,
    pub ink: i32,
    pub background: i32,
}

/// Its size, of its characters': at most this (Latin letters look bigger than kana as big), at least half that
const MAX_SIZE: f64 = 0.85;
const MIN_SIZE: f64 = 0.5;
const SMALLEST: f64 = 7.0;

/// Its lines closer together than the font's, for more of them in the room
const LINE_SPACING: f64 = 1.08;

/// A box without character places: its text at most this big
const MAX_WITHOUT_CHARACTERS: f64 = 22.0;

const GROW_TIMES: usize = 8;
const GROWTH: f64 = 0.25;

const DEFAULT_BACKGROUND: i32 = 0xFFFFFFFF_u32 as i32;
const DEFAULT_INK: i32 = 0xFF1A1A1A_u32 as i32;
const OPAQUE: i32 = 0xFF000000_u32 as i32;
const MIN_CONTRAST: i32 = 90;

/// The family the translations are measured and drawn in (the page draws them in it too)
pub const FONT: &str = "sans-serif";

impl TranslatedText {
    /// `translation` over `parts` (a box, or boxes joined that touch), within `room` (the
    /// picture); `measure`: how wide a text is at a size
    pub fn of(parts: &[ScreenBlock], translation: &str, room: BoxF, measure: &dyn Fn(&str, f64) -> f64) -> TranslatedText {
        let area = parts.iter().map(text_area).reduce(|a, b| BoxF::new(a.left.min(b.left), a.top.min(b.top), a.right.max(b.right), a.bottom.max(b.bottom))).unwrap_or_default();
        let look = parts.iter().find_map(|it| it.look.as_ref());
        let background = look.map_or(DEFAULT_BACKGROUND, |it| it.background | OPAQUE);
        let ink = look.map_or(DEFAULT_INK, |it| readable(it.ink, it.background));
        let vertical = parts.first().is_some_and(screen_decor::is_vertical);
        let characters: Vec<BoxF> = parts.iter().flat_map(own_characters).collect();
        let biggest = if characters.is_empty() {
            (f64::from(area.height()) * MAX_SIZE).min(MAX_WITHOUT_CHARACTERS)
        } else {
            median(characters.iter().map(|it| f64::from(if vertical { it.width() } else { it.height() })).collect()) * MAX_SIZE
        };
        let min = (biggest * MIN_SIZE / MAX_SIZE).max(SMALLEST);
        let max = biggest.max(min);
        let pad = 2f64.max(min * 0.15);
        // Chinese has no spaces: its lines break between characters
        let unspaced = translation.chars().any(|c| matches!(c as u32, 0x2E80..=0x9FFF | 0xFF00..=0xFFEF));
        let space = if unspaced { "" } else { " " };
        let words: Vec<String> = if unspaced {
            translation.chars().filter(|c| !c.is_whitespace()).map(String::from).collect()
        } else {
            // Java's \s
            translation
                .trim()
                .split([' ', '\t', '\n', '\x0B', '\x0C', '\r'])
                .filter(|it| !it.is_empty())
                .map(str::to_owned)
                .collect()
        };
        let longest_word = |size: f64| words.iter().map(|it| measure(it, size)).fold(None, |m: Option<f64>, w| Some(m.map_or(w, |m| m.max(w)))).unwrap_or(0.0);
        let wrap = |size: f64, width: f64| -> Vec<String> {
            let mut out = Vec::new();
            let mut line = String::new();
            for word in &words {
                let next = if line.is_empty() { word.clone() } else { format!("{line}{space}{word}") };
                if !line.is_empty() && measure(&next, size) > width {
                    out.push(std::mem::replace(&mut line, word.clone()));
                } else {
                    line = next;
                }
            }
            if !line.is_empty() {
                out.push(line);
            }
            out
        };
        let fits = |size: f64, b: &Grown| {
            longest_word(size) <= b.width() - 2.0 * pad && wrap(size, b.width() - 2.0 * pad).len() as f64 * size * LINE_SPACING <= b.height() - 2.0 * pad
        };
        let biggest_in = |b: &Grown| {
            if fits(max, b) {
                return max;
            }
            let (mut lo, mut hi) = (min, max);
            for _ in 0..8 {
                let mid = (lo + hi) / 2.0;
                if fits(mid, b) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            lo
        };
        let done = |b: &Grown, size: f64| {
            let kept = b.kept_in(&room);
            TranslatedText {
                area: kept.to_box_f(),
                lines: wrap(size, kept.width() - 2.0 * pad),
                size,
                line_height: size * LINE_SPACING,
                centred: vertical,
                ink,
                background,
            }
        };

        let mut b = Grown {
            left: f64::from(area.left) - pad,
            top: f64::from(area.top) - pad,
            right: f64::from(area.right) + pad,
            bottom: f64::from(area.bottom) + pad,
        };
        for grown in 0..=GROW_TIMES {
            if fits(min, &b) {
                let size = biggest_in(&b);
                // Columns are narrow for a line of text across: wider where that makes it much bigger
                if vertical && size < max {
                    let mut wider = b;
                    wider.grow(true, b.width() * GROWTH * 2.0, &room);
                    let bigger = biggest_in(&wider);
                    if bigger >= size * 1.2 {
                        return done(&wider, bigger);
                    }
                }
                return done(&b, size);
            }
            let word_too_long = longest_word(min) > b.width() - 2.0 * pad;
            let wider = word_too_long || (vertical && b.width() < b.height());
            if grown < GROW_TIMES {
                let by = if wider { b.width() } else { b.height() } * GROWTH;
                b.grow(wider, by, &room);
            }
        }
        // At its smallest: as wide as its longest word, and as tall as it takes
        let more = longest_word(min) + 2.0 * pad - b.width();
        if more > 0.0 {
            b.grow(true, more, &room);
        }
        let taller = wrap(min, b.width() - 2.0 * pad).len() as f64 * min * LINE_SPACING + 2.0 * pad - b.height();
        if taller > 0.0 {
            b.grow(false, taller, &room);
        }
        done(&b, min)
    }
}

/// `block`'s characters' places in its own text, where it knows them
fn own_characters(block: &ScreenBlock) -> Vec<BoxF> {
    let length = block.text.chars().count();
    (0..length)
        .filter_map(|i| block.characters.as_ref().and_then(|it| it.get(block.text_offset + i).copied().flatten()))
        .collect()
}

/// Where `block`'s text is: around its characters, else its box
pub fn text_area(block: &ScreenBlock) -> BoxF {
    let characters = own_characters(block);
    if characters.is_empty() {
        return block.bounds.to_box_f();
    }
    let fold = |f: fn(&BoxF) -> f32, pick: fn(f32, f32) -> f32| characters.iter().map(f).reduce(pick).unwrap_or_default();
    BoxF::new(fold(|it| it.left, f32::min), fold(|it| it.top, f32::min), fold(|it| it.right, f32::max), fold(|it| it.bottom, f32::max))
}

/// `ink`, or black or white (whichever stands out more) if it's too like `background` to read
pub fn readable(ink: i32, background: i32) -> i32 {
    let lightness = |c: i32| (((c >> 16) & 0xff) * 299 + ((c >> 8) & 0xff) * 587 + (c & 0xff) * 114) / 1000;
    if (lightness(ink) - lightness(background)).abs() >= MIN_CONTRAST {
        return ink | OPAQUE;
    }
    if lightness(background) > 128 { OPAQUE } else { DEFAULT_BACKGROUND }
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

/// How wide a text is in the translations' font at a size, as Pango lays it out for `widget`
pub fn measure(widget: &gtk::Widget) -> impl Fn(&str, f64) -> f64 + use<> {
    let layout = widget.create_pango_layout(None);
    move |text: &str, size: f64| {
        let mut font = pango::FontDescription::from_string(FONT);
        font.set_absolute_size(size * f64::from(pango::SCALE));
        layout.set_font_description(Some(&font));
        layout.set_text(text);
        f64::from(layout.size().0) / f64::from(pango::SCALE)
    }
}

/// A box being grown, in the picture's pixels
#[derive(Debug, Clone, Copy)]
struct Grown {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Grown {
    fn width(&self) -> f64 {
        self.right - self.left
    }

    fn height(&self) -> f64 {
        self.bottom - self.top
    }

    /// `by` wider or taller, as much on either side, then moved back into `room` as far as it fits
    fn grow(&mut self, wider: bool, by: f64, room: &BoxF) {
        if wider {
            self.left -= by / 2.0;
            self.right += by / 2.0;
        } else {
            self.top -= by / 2.0;
            self.bottom += by / 2.0;
        }
        *self = self.kept_in(room);
    }

    fn kept_in(&self, room: &BoxF) -> Grown {
        let shift = |start: f64, end: f64, from: f64, to: f64| {
            if start < from {
                from - start
            } else if end > to {
                (to - end).max(from - start)
            } else {
                0.0
            }
        };
        let dx = shift(self.left, self.right, f64::from(room.left), f64::from(room.right));
        let dy = shift(self.top, self.bottom, f64::from(room.top), f64::from(room.bottom));
        Grown {
            left: self.left + dx,
            top: self.top + dy,
            right: self.right + dx,
            bottom: self.bottom + dy,
        }
    }

    fn to_box_f(self) -> BoxF {
        BoxF::new(self.left as f32, self.top as f32, self.right as f32, self.bottom as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hiroi_core::screen_source::Box as PixelBox;
    use hiroi_core::screen_text::TextLook;

    /// Every character half as wide as it's big, as a measure without a font
    fn measure(text: &str, size: f64) -> f64 {
        text.chars().count() as f64 * size * 0.5
    }

    const ROOM: BoxF = BoxF::new(0.0, 0.0, 2000.0, 2000.0);

    /// `text` in a row from (100, 100), `size` pixels a character
    fn row(text: &str, size: i32) -> ScreenBlock {
        let length = text.chars().count() as i32;
        let s = size as f32;
        ScreenBlock {
            characters: Some((0..length).map(|i| Some(BoxF::new(100.0 + i as f32 * s, 100.0, 100.0 + (i + 1) as f32 * s, 100.0 + s))).collect()),
            ocr: true,
            ..ScreenBlock::new(text, PixelBox::new(100, 100, 100 + length * size, 100 + size))
        }
    }

    #[test]
    fn a_short_translation_is_as_big_as_the_characters_at_most_on_one_line() {
        let laid = TranslatedText::of(&[row("こんにちは", 40)], "Hello", ROOM, &measure);
        assert!((laid.size - 40.0 * 0.85).abs() < 0.01);
        assert_eq!(vec!["Hello"], laid.lines);
        assert!(laid.area.left <= 100.0 && laid.area.right >= 300.0);
    }

    #[test]
    fn a_long_one_gets_smaller_then_more_room() {
        let long = "This is a much longer translation than the Japanese it comes from, which was short";
        let laid = TranslatedText::of(&[row("短い文", 40)], long, ROOM, &measure);
        // Grown until it fits small, then as big as fits in what it grew to
        assert!(laid.size >= 40.0 * 0.5 && laid.size < 40.0 * 0.85);
        assert!(laid.lines.len() > 1);
        // Every line fits across it
        assert!(laid.lines.iter().all(|it| measure(it, laid.size) <= f64::from(laid.area.width())));
        assert!(laid.area.height() > 40.0);
    }

    #[test]
    fn it_stays_in_the_picture() {
        let block = ScreenBlock {
            characters: Some(vec![Some(BoxF::new(0.0, 0.0, 40.0, 40.0))]),
            ocr: true,
            ..ScreenBlock::new("端", PixelBox::new(0, 0, 40, 40))
        };
        let laid = TranslatedText::of(&[block], "at the very edge of the screen", BoxF::new(0.0, 0.0, 400.0, 400.0), &measure);
        assert!(laid.area.left >= 0.0 && laid.area.top >= 0.0);
    }

    #[test]
    fn ocrs_colours_and_ink_that_can_be_read() {
        let dark = ScreenBlock {
            look: Some(TextLook {
                ink: 0xFFFFFFFF_u32 as i32,
                background: 0xFF101010_u32 as i32,
                ..TextLook::default()
            }),
            ..row("夜", 40)
        };
        let laid = TranslatedText::of(&[dark], "Night", ROOM, &measure);
        assert_eq!(0xFF101010_u32 as i32, laid.background);
        assert_eq!(0xFFFFFFFF_u32 as i32, laid.ink);
        // Grey on grey: black, which stands out more
        assert_eq!(0xFF000000_u32 as i32, readable(0xFF999999_u32 as i32, 0xFFAAAAAA_u32 as i32));
    }

    #[test]
    fn chinese_breaks_between_characters() {
        let laid = TranslatedText::of(&[row("短", 40)], "这是一个很长的中文翻译句子", ROOM, &measure);
        assert!(laid.lines.len() > 1);
        assert_eq!("这是一个很长的中文翻译句子", laid.lines.concat());
    }
}
