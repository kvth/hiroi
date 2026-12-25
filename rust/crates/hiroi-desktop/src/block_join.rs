//! Boxes joined by hand (the overlay's Join), as the Kotlin app's BlockJoin.kt and the phone's
//! TextBlock.joinedWith: one box with the other's text after this one's, so a sentence split over
//! speech bubbles or lines is looked up, translated, shared and put on a card as one. The parts
//! it was joined from are kept beside it by the overlay, which draws them as they were.

use hiroi_core::page_markup::PageLink;
use hiroi_core::ruby::Ruby;
use hiroi_core::screen_source::BoxF;
use hiroi_core::screen_text::{ScreenBlock, TextLook};

/// `first` and `second` as one: `second`'s text after `first`'s, with a space between only where
/// both sides are Latin letters or digits, their characters' places, OCR's look of them (where
/// both have one), furigana and links with them, the box around both.
pub fn join(first: &ScreenBlock, second: &ScreenBlock) -> ScreenBlock {
    let latin = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    let separator = if latin(first.text.chars().last()) && latin(second.text.chars().next()) { " " } else { "" };
    let first_length = first.text.chars().count();
    let second_length = second.text.chars().count();
    let gap = separator.chars().count();
    let second_start = first_length + gap;
    // A block's own part of a list indexed by its source text's characters
    fn own<T: Clone>(block: &ScreenBlock, length: usize, all: Option<&[Option<T>]>) -> Vec<Option<T>> {
        (0..length).map(|i| all.and_then(|it| it.get(block.text_offset + i).cloned().flatten())).collect()
    }
    let characters: Vec<Option<BoxF>> = own(first, first_length, first.characters.as_deref())
        .into_iter()
        .chain(std::iter::repeat_n(None, gap))
        .chain(own(second, second_length, second.characters.as_deref()))
        .collect();
    let characters = characters.iter().any(Option::is_some).then_some(characters);
    let look = match (&first.look, &second.look) {
        (Some(a), Some(b)) => {
            let glyphs = own(first, first_length, Some(&a.glyphs))
                .into_iter()
                .chain(std::iter::repeat_n(None, gap))
                .chain(own(second, second_length, Some(&b.glyphs)))
                .collect();
            let alternatives = |block: &ScreenBlock, length: usize, look: &TextLook| -> Vec<Vec<String>> {
                (0..length).map(|i| look.alternatives.get(block.text_offset + i).cloned().unwrap_or_default()).collect()
            };
            let alternatives = alternatives(first, first_length, a)
                .into_iter()
                .chain(std::iter::repeat_n(Vec::new(), gap))
                .chain(alternatives(second, second_length, b))
                .collect();
            Some(TextLook {
                glyphs,
                alternatives,
                ..a.clone()
            })
        }
        _ => None,
    };
    let rubies = |block: &ScreenBlock, length: usize, shift: usize| -> Vec<Ruby> {
        let offset = block.text_offset as i64;
        let shift = shift as i64;
        block
            .rubies
            .iter()
            .map(|it| (it.start as i64 - offset + shift, it.end as i64 - offset + shift, &it.reading))
            .filter(|(start, end, _)| *start >= shift && *end <= shift + length as i64)
            .map(|(start, end, reading)| Ruby::new(start as usize, end as usize, reading.clone()))
            .collect()
    };
    let links = |block: &ScreenBlock, length: usize, shift: usize| -> Vec<PageLink> {
        let offset = block.text_offset as i64;
        block
            .links
            .iter()
            .map(|it| {
                let start = (it.start as i64 - offset).max(0) + shift as i64;
                let end = (it.end as i64 - offset).min(length as i64) + shift as i64;
                (start, end, &it.url)
            })
            .filter(|(start, end, _)| start < end)
            .map(|(start, end, url)| PageLink::new(start as usize, end as usize, url.clone()))
            .collect()
    };
    ScreenBlock {
        text: format!("{}{separator}{}", first.text, second.text),
        bounds: first.bounds.union(&second.bounds),
        characters,
        ocr: first.ocr && second.ocr,
        rubies: rubies(first, first_length, 0).into_iter().chain(rubies(second, second_length, second_start)).collect(),
        look,
        links: links(first, first_length, 0).into_iter().chain(links(second, second_length, second_start)).collect(),
        anchor: first.anchor.clone().or_else(|| second.anchor.clone()),
        ..ScreenBlock::new("", first.bounds)
    }
}

/// `parts` (boxes joined, in their order) in groups that touch or nearly do, each group's
/// indices in order: a paragraph's lines are one, speech bubbles apart are one each. Two boxes are
/// near where the gap between them is under half the smaller one's short side.
pub fn groups(parts: &[BoxF]) -> Vec<Vec<usize>> {
    let mut group: Vec<usize> = (0..parts.len()).collect();
    fn root(group: &mut [usize], i: usize) -> usize {
        if group[i] == i {
            return i;
        }
        let r = root(group, group[i]);
        group[i] = r;
        r
    }
    for i in 0..parts.len() {
        for j in i + 1..parts.len() {
            let (a, b) = (parts[i], parts[j]);
            let slack = a.width().min(a.height()).min(b.width().min(b.height())) / 2.0;
            if a.outset(slack).intersects(&b) {
                let (rj, ri) = (root(&mut group, j), root(&mut group, i));
                group[rj] = ri;
            }
        }
    }
    // Kotlin's groupBy: the groups in the order their first member comes
    let mut grouped: Vec<(usize, Vec<usize>)> = Vec::new();
    for i in 0..parts.len() {
        let r = root(&mut group, i);
        match grouped.iter_mut().find(|(key, _)| *key == r) {
            Some((_, members)) => members.push(i),
            None => grouped.push((r, vec![i])),
        }
    }
    let mut groups: Vec<Vec<usize>> = grouped.into_iter().map(|(_, members)| members).collect();
    for g in &mut groups {
        g.sort_unstable();
    }
    groups.sort_by_key(|g| g[0]);
    groups
}

#[cfg(test)]
#[path = "block_join_tests.rs"]
mod tests;
