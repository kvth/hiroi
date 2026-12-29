//! The forms a character's strokes can be written in, for handwriting: a kanji's main form
//! ([KanjiStrokes]) and the others KanjiVG has (written by hand as in 楷書, the shapes of other
//! official lists, the same strokes in another order that's in use), and the kana's.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

use super::kanji_strokes::KanjiStrokes;

const APP_DATA: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/data/japanese/stroke-forms.txt"));

/// A way a character's strokes are written: its `name` as KanjiVG names its file (empty for the
/// main form; Kaisho, VtLst…) and its `strokes`, SVG paths in a 109 × 109 box, in order
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    pub name: String,
    pub strokes: Vec<String>,
}

/// stroke-forms.txt: each character's forms besides a kanji's main one, and the kana; made by
/// scripts/make-kanji-strokes.py from KanjiVG (CC BY-SA 3.0)
pub struct StrokeForms {
    main: &'static KanjiStrokes,
    /// Each character's lines in the file, in order
    others: HashMap<Box<str>, Vec<(Box<str>, Box<str>)>>,
}

static APP: LazyLock<StrokeForms> = LazyLock::new(|| StrokeForms::new(KanjiStrokes::app(), Cow::Borrowed(APP_DATA)));

impl StrokeForms {
    /// The forms of `main`'s kanji and those of `bytes` (stroke-forms.txt, as UTF-8)
    pub fn new(main: &'static KanjiStrokes, bytes: Cow<'_, [u8]>) -> Self {
        let mut others: HashMap<Box<str>, Vec<(Box<str>, Box<str>)>> = HashMap::new();
        for line in String::from_utf8_lossy(&bytes).lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut fields = line.splitn(3, '\t');
            let (Some(character), Some(name), Some(strokes)) = (fields.next(), fields.next(), fields.next()) else { continue };
            others.entry(character.into()).or_default().push((name.into(), strokes.into()));
        }
        StrokeForms { main, others }
    }

    /// The app's, read once (on a background thread: it takes a moment)
    pub fn app() -> &'static StrokeForms {
        &APP
    }

    /// `character`'s forms, the main one first; none if its strokes aren't known
    pub fn of(&self, character: &str) -> Vec<Form> {
        let mut forms: Vec<Form> = self
            .main
            .get(character)
            .map(|k| Form {
                name: String::new(),
                strokes: k.strokes,
            })
            .into_iter()
            .collect();
        for (name, strokes) in self.others.get(character).map_or(&[][..], Vec::as_slice) {
            forms.push(Form {
                name: name.to_string(),
                strokes: strokes.split('|').map(str::to_string).collect(),
            });
        }
        forms.retain(|f| !f.strokes.is_empty() && f.strokes.iter().all(|s| !s.is_empty()));
        forms
    }

    /// Whether `character`'s strokes are known
    pub fn has(&self, character: &str) -> bool {
        self.main.has(character) || self.others.contains_key(character)
    }

    /// The characters with forms besides their main one, or only forms here (the kana), in no order
    pub fn others(&self) -> impl Iterator<Item = &str> {
        self.others.keys().map(|k| &**k)
    }

    /// Every character whose strokes are known, in no order, some twice
    pub fn characters(&self) -> impl Iterator<Item = &str> {
        self.main.kanji().chain(self.others())
    }
}

#[cfg(test)]
#[path = "stroke_forms_tests.rs"]
mod tests;
