//! Port of the Kotlin core's `translation/TranslatedBoxes.kt`.

use std::collections::HashSet;

/// Which of the overlay's boxes show their translation over them: with Translate on (`all`) every
/// box but those held back to their text, with it off only those held to their translation. A
/// box is held with a long press, and a long press again lets it go. By the box's text, as the
/// translations are kept, so a box read again or switched back to is held still.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TranslatedBoxes {
    pub all: bool,
    held: HashSet<String>,
}

impl TranslatedBoxes {
    pub fn new() -> Self {
        Self::default()
    }

    /// The texts held the other way from `all`
    pub fn held_texts(&self) -> &HashSet<String> {
        &self.held
    }

    pub fn shows(&self, text: &str) -> bool {
        self.all != self.held.contains(text)
    }

    /// Whether any box may show its translation: Translate is on, or one is held to it
    pub fn any(&self) -> bool {
        self.all || !self.held.is_empty()
    }

    /// `text`'s box held the other way, or let go
    pub fn hold(&mut self, text: &str) {
        if !self.held.remove(text) {
            self.held.insert(text.to_string());
        }
    }

    /// Translate on the round button: every box translated, or none, whatever was held
    pub fn toggle_all(&mut self) {
        self.all = !self.all;
        self.held.clear();
    }

    /// Nothing translated
    pub fn clear(&mut self) {
        self.all = false;
        self.held.clear();
    }

    /// `texts` held, as they were in the overlay before it read the screen again
    pub fn restore<S: AsRef<str>>(&mut self, texts: impl IntoIterator<Item = S>) {
        self.held.clear();
        self.held.extend(texts.into_iter().map(|t| t.as_ref().to_string()));
    }

    /// A box made from others (joined, or its text corrected) as `made`: translated if any of `parts` was
    pub fn made_from<S: AsRef<str>>(&mut self, made: &str, parts: &[S]) {
        if self.shows(made) != parts.iter().any(|p| self.shows(p.as_ref())) {
            self.hold(made);
        }
    }
}

#[cfg(test)]
#[path = "translated_boxes_tests.rs"]
mod tests;
