//! Port of the Kotlin core's `TextLines.kt`.
//!
//! Characters' boxes on screen as the lines of text they're in.

use crate::screen_source::BoxF;

/// One box around each line's characters in `boxes` (those without one left out): a character
/// whose middle is level with the line so far goes on it, one below it (or, in `vertical` text,
/// manga's, beside its column) starts the next. A box per character would show the gaps
/// between OCR's boxes, which hold only the ink, in a highlight or a mark.
pub fn of(boxes: &[Option<BoxF>], vertical: bool) -> Vec<BoxF> {
    let mut lines: Vec<BoxF> = Vec::new();
    for b in boxes.iter().flatten() {
        let on_it = lines.last().is_some_and(|last| {
            if vertical {
                (last.left..=last.right).contains(&b.center_x())
            } else {
                (last.top..=last.bottom).contains(&b.center_y())
            }
        });
        if on_it {
            let last = lines.last_mut().unwrap();
            *last = BoxF::new(
                last.left.min(b.left),
                last.top.min(b.top),
                last.right.max(b.right),
                last.bottom.max(b.bottom),
            );
        } else {
            lines.push(*b);
        }
    }
    lines
}

#[cfg(test)]
#[path = "text_lines_tests.rs"]
mod tests;
