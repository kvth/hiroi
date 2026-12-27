//! Port of the Kotlin core's `ReadingOrder.kt`.
//!
//! The order a screen's boxes are read in, for going on from one box to the next (a swipe past a
//! box's last word): in rows from top to bottom, a row being the boxes beside each other, read
//! from right to left where most of them are vertical text (manga's speech bubbles, a novel's
//! columns), else from left to right. Boxes of vertical text are in a row with the row's first
//! box if they overlap it from top to bottom at all, as the bubbles of a manga panel start at
//! different heights; others where they overlap by half the shorter's height, so that a page's
//! lines, which nearly touch, aren't one row.

use crate::screen_source::Box;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Item {
    pub r#box: Box,
    pub vertical: bool,
}

impl Item {
    pub fn new(r#box: Box, vertical: bool) -> Self {
        Item { r#box, vertical }
    }
}

/// The indices of `items` in reading order
pub fn of(items: &[Item]) -> Vec<usize> {
    let mut rows: Vec<Row> = Vec::new();
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&i| items[i].r#box.top);
    for i in order {
        let item = &items[i];
        match rows.iter_mut().find(|row| row.takes(item)) {
            Some(row) => row.add(item, i),
            None => rows.push(Row::new(item, i)),
        }
    }
    rows.iter().flat_map(|row| row.in_order(items)).collect()
}

/// The index of the box after the one at `from` in reading order, or before it; None at either end
pub fn step(items: &[Item], from: usize, next: bool) -> Option<usize> {
    let order = of(items);
    let at = order.iter().position(|&i| i == from)?;
    if next {
        order.get(at + 1).copied()
    } else {
        at.checked_sub(1).map(|a| order[a])
    }
}

struct Row {
    vertical: bool,
    top: i32,
    bottom: i32,
    members: Vec<usize>,
}

impl Row {
    fn new(first: &Item, index: usize) -> Self {
        Row {
            vertical: first.vertical,
            top: first.r#box.top,
            bottom: first.r#box.bottom,
            members: vec![index],
        }
    }

    fn takes(&self, item: &Item) -> bool {
        let overlap = self.bottom.min(item.r#box.bottom) - self.top.max(item.r#box.top);
        if overlap <= 0 {
            return false;
        }
        (self.vertical && item.vertical) || overlap * 2 >= (self.bottom - self.top).min(item.r#box.height())
    }

    fn add(&mut self, item: &Item, index: usize) {
        self.members.push(index);
        self.top = self.top.min(item.r#box.top);
        self.bottom = self.bottom.max(item.r#box.bottom);
    }

    fn in_order(&self, items: &[Item]) -> Vec<usize> {
        let right_to_left = self.members.iter().filter(|&&i| items[i].vertical).count() * 2 > self.members.len();
        let mut members = self.members.clone();
        if right_to_left {
            members.sort_by(|&a, &b| items[b].r#box.right.cmp(&items[a].r#box.right));
        } else {
            members.sort_by_key(|&i| items[i].r#box.left);
        }
        members
    }
}

#[cfg(test)]
#[path = "reading_order_tests.rs"]
mod tests;
