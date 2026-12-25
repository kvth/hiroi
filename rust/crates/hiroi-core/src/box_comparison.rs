//! Port of the Kotlin core's `BoxComparison.kt`.

use std::collections::HashMap;

use crate::screen_source::Box;
use crate::screen_text::ScreenBlock;

/// How a screen's boxes now differ from those saved with it, box by box: the `same` text in the
/// same place, `changed` text in the same place (saved to now), and boxes `gone` since or `added`.
/// The app's boxes and OCR's are only matched with their own kind.
#[derive(Debug, Clone, PartialEq)]
pub struct BoxComparison {
    pub same: Vec<ScreenBlock>,
    pub changed: Vec<(ScreenBlock, ScreenBlock)>,
    pub gone: Vec<ScreenBlock>,
    pub added: Vec<ScreenBlock>,
}

impl BoxComparison {
    /// How much two boxes have to overlap (of the area they cover together) to be in the same place
    pub const SAME_PLACE: f64 = 0.5;

    pub fn unchanged(&self) -> bool {
        self.changed.is_empty() && self.gone.is_empty() && self.added.is_empty()
    }

    /// Pairs `saved` and `now` boxes: those with the same text first, the most overlapping
    /// first, then those in the same place with another text; each box at most once.
    pub fn of(saved: &[ScreenBlock], now: &[ScreenBlock]) -> BoxComparison {
        let mut pairs: Vec<(usize, usize, f64)> = Vec::new();
        for (s, a) in saved.iter().enumerate() {
            for (n, b) in now.iter().enumerate() {
                if a.ocr != b.ocr {
                    continue;
                }
                let overlap = Self::overlap(&a.bounds, &b.bounds);
                if overlap >= Self::SAME_PLACE {
                    pairs.push((s, n, overlap));
                }
            }
        }
        pairs.sort_by(|a, b| b.2.total_cmp(&a.2));
        let mut saved_matched: HashMap<usize, usize> = HashMap::new(); // saved box → now box
        let mut now_matched: HashMap<usize, usize> = HashMap::new();
        for same_text in [true, false] {
            for &(s, n, _) in &pairs {
                if saved_matched.contains_key(&s) || now_matched.contains_key(&n) || (saved[s].text == now[n].text) != same_text {
                    continue;
                }
                saved_matched.insert(s, n);
                now_matched.insert(n, s);
            }
        }
        BoxComparison {
            same: (0..now.len())
                .filter(|n| now_matched.get(n).is_some_and(|&s| saved[s].text == now[*n].text))
                .map(|n| now[n].clone())
                .collect(),
            changed: (0..now.len())
                .filter_map(|n| {
                    now_matched
                        .get(&n)
                        .filter(|&&s| saved[s].text != now[n].text)
                        .map(|&s| (saved[s].clone(), now[n].clone()))
                })
                .collect(),
            gone: (0..saved.len())
                .filter(|s| !saved_matched.contains_key(s))
                .map(|s| saved[s].clone())
                .collect(),
            added: (0..now.len())
                .filter(|n| !now_matched.contains_key(n))
                .map(|n| now[n].clone())
                .collect(),
        }
    }

    /// The area `a` and `b` share, of the area they cover together
    pub fn overlap(a: &Box, b: &Box) -> f64 {
        let width = a.right.min(b.right) - a.left.max(b.left);
        let height = a.bottom.min(b.bottom) - a.top.max(b.top);
        if width <= 0 || height <= 0 {
            return if a == b { 1.0 } else { 0.0 };
        }
        let shared = i64::from(width) * i64::from(height);
        shared as f64 / (a.area() + b.area() - shared) as f64
    }
}

#[cfg(test)]
#[path = "box_comparison_tests.rs"]
mod tests;
