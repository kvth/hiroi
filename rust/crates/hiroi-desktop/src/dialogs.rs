//! The dialogs the results ask for ([hiroi_core::lookup_session::LookupHost]'s message, choose,
//! edit_text and edit_card), small GTK windows over the one the results are in, as the Kotlin
//! app's Dialogs.kt. GTK 4.8 has no AlertDialog (4.10): each is a modal window of its own.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{glib, pango};
use hiroi_core::anki::card_creator::CardSentence;
use hiroi_core::anki::card_edits::{CardEditing, CardEdits};

/// A modal window over `parent` with `content` and buttons at its foot; each button's action
/// says whether the window closes. Esc closes it.
fn window(
    parent: Option<&gtk::Window>,
    title: &str,
    content: &impl IsA<gtk::Widget>,
    buttons: &[(&str, bool)],
) -> (gtk::Window, Vec<gtk::Button>) {
    let window = gtk::Window::builder()
        .title(title)
        .modal(true)
        .resizable(true)
        .default_width(440)
        .build();
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
    }
    let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
    column.set_margin_top(16);
    column.set_margin_bottom(12);
    column.set_margin_start(16);
    column.set_margin_end(16);
    column.append(content);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_halign(gtk::Align::End);
    let mut made = Vec::new();
    for (label, default) in buttons {
        let button = gtk::Button::with_label(label);
        if *default {
            button.add_css_class("suggested-action");
        }
        row.append(&button);
        made.push(button);
    }
    column.append(&row);
    window.set_child(Some(&column));
    let keys = gtk::EventControllerKey::new();
    let closing = window.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape {
            closing.close();
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    window.add_controller(keys);
    (window, made)
}

fn label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::WordChar);
    label.set_xalign(0.0);
    label.set_selectable(true);
    label.set_max_width_chars(60);
    label
}

/// `text` in full, until it's dismissed
pub fn message(parent: Option<&gtk::Window>, text: &str) {
    let (window, buttons) = window(parent, "Hiroi", &label(text), &[("OK", true)]);
    let closing = window.clone();
    buttons[0].connect_clicked(move |_| closing.close());
    window.present();
}

/// `items` under `title`; `on_chosen` with the index of the one chosen (a double click or OK)
pub fn choose(parent: Option<&gtk::Window>, title: &str, items: &[String], on_chosen: Box<dyn FnOnce(usize) + Send>) {
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    for item in items {
        let row = label(item);
        row.set_selectable(false);
        row.set_margin_top(6);
        row.set_margin_bottom(6);
        row.set_margin_start(8);
        list.append(&row);
    }
    if let Some(first) = list.row_at_index(0) {
        list.select_row(Some(&first));
    }
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&list)
        .min_content_height(((items.len() as i32) * 34 + 4).min(400))
        .vexpand(true)
        .build();
    let (window, buttons) = window(parent, title, &scrolled, &[("Cancel", false), ("OK", true)]);
    let on_chosen = Rc::new(Cell::new(Some(on_chosen)));
    let choose = {
        let window = window.clone();
        let list = list.clone();
        let on_chosen = on_chosen.clone();
        move || {
            if let (Some(row), Some(on_chosen)) = (list.selected_row(), on_chosen.take()) {
                window.close();
                on_chosen(row.index().max(0) as usize);
            }
        }
    };
    let closing = window.clone();
    buttons[0].connect_clicked(move |_| closing.close());
    let chosen = choose.clone();
    buttons[1].connect_clicked(move |_| chosen());
    // A row activated: a double click, or Enter on it
    list.connect_row_activated(move |_, _| choose());
    window.present();
}

fn text_view(text: &str, rows: i32) -> (gtk::ScrolledWindow, gtk::TextView) {
    let view = gtk::TextView::new();
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.buffer().set_text(text);
    view.set_left_margin(6);
    view.set_right_margin(6);
    view.set_top_margin(4);
    view.set_bottom_margin(4);
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&view)
        .min_content_height(rows * 22)
        .hexpand(true)
        .vexpand(true)
        .has_frame(true)
        .build();
    (scrolled, view)
}

fn text_of(view: &gtk::TextView) -> String {
    let buffer = view.buffer();
    buffer.text(&buffer.start_iter(), &buffer.end_iter(), false).to_string()
}

/// `text` (several lines) to change; `on_done` with it if it's kept. `hint` shows while it's
/// empty (GTK 4.8's text view has none: it's a line above it)
pub fn edit_text(parent: Option<&gtk::Window>, title: &str, text: &str, hint: &str, on_done: Box<dyn FnOnce(String) + Send>) {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
    if !hint.is_empty() {
        let hint = label(hint);
        hint.add_css_class("dim-label");
        column.append(&hint);
    }
    let (scrolled, view) = text_view(text, 5);
    column.append(&scrolled);
    let (window, buttons) = window(parent, title, &column, &[("Cancel", false), ("OK", true)]);
    let closing = window.clone();
    buttons[0].connect_clicked(move |_| closing.close());
    let on_done = Cell::new(Some(on_done));
    let done = window.clone();
    let field = view.clone();
    buttons[1].connect_clicked(move |_| {
        if let Some(on_done) = on_done.take() {
            done.close();
            on_done(text_of(&field));
        }
    });
    window.present();
    view.grab_focus();
    let buffer = view.buffer();
    buffer.place_cursor(&buffer.end_iter());
}

/// What a card gets, as the app's dialog of a long-pressed ＋ Anki, in short: its sentence (the
/// one around the word, to cut shorter or correct), its translation, a hint, tags and the deck
pub fn edit_card(parent: Option<&gtk::Window>, editing: CardEditing, on_done: Box<dyn FnOnce(CardEdits) + Send>) {
    let chars: Vec<char> = editing.text.chars().collect();
    let piece = |(start, end): (usize, usize)| {
        chars[start.min(chars.len())..end.min(chars.len()).max(start.min(chars.len()))]
            .iter()
            .collect::<String>()
    };
    let original = piece(editing.sentence);
    let word_text = editing.word_text();
    let near = editing.word.0.saturating_sub(editing.sentence.0);
    let (sentence_box, sentence) = text_view(&original, 3);
    let translation = gtk::Entry::builder()
        .placeholder_text("Translated when the card is made")
        .hexpand(true)
        .build();
    let translate = gtk::Button::with_label("Translate");
    let hint = gtk::Entry::new();
    let format_tags = editing.format.tags.join(" ");
    let tags = gtk::Entry::builder()
        .placeholder_text(format!("Besides {}", if format_tags.is_empty() { "none" } else { &format_tags }))
        .build();
    let format_deck = editing.format.deck.clone();
    let decks = gtk::StringList::new(&[format_deck.as_str()]);
    let deck = gtk::DropDown::new(Some(decks.clone()), None::<gtk::Expression>);
    deck.set_hexpand(true);

    let grid = gtk::Grid::builder().row_spacing(8).column_spacing(8).build();
    let caption = |text: &str| {
        let label = gtk::Label::new(Some(text));
        label.set_xalign(1.0);
        label.set_valign(gtk::Align::Start);
        label
    };
    let translation_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    translation_row.append(&translation);
    translation_row.append(&translate);
    for (row, (name, widget)) in [
        ("Sentence", sentence_box.upcast_ref::<gtk::Widget>()),
        ("Translation", translation_row.upcast_ref()),
        ("Hint", hint.upcast_ref()),
        ("Tags", tags.upcast_ref()),
        ("Deck", deck.upcast_ref()),
    ]
    .into_iter()
    .enumerate()
    {
        grid.attach(&caption(name), 0, row as i32, 1, 1);
        grid.attach(widget, 1, row as i32, 1, 1);
    }

    let (window, buttons) = window(parent, &format!("Card for {word_text}"), &grid, &[("Cancel", false), ("Add", true)]);
    window.set_default_width(560);
    let editing = Rc::new(editing);

    // Anki's decks, the format's first, as they come
    {
        let decks = decks.clone();
        let deck = deck.clone();
        let format_deck = format_deck.clone();
        let (sender, receiver) = tokio::sync::oneshot::channel::<Result<Vec<String>, String>>();
        (editing.decks)(Box::new(move |result| {
            let _ = sender.send(result);
        }));
        glib::spawn_future_local(async move {
            if let Ok(Ok(names)) = receiver.await {
                let others: Vec<&str> = names.iter().map(String::as_str).filter(|it| *it != format_deck).collect();
                decks.splice(1, decks.n_items() - 1, &others);
                deck.set_selected(0);
            }
        });
    }
    {
        let editing = editing.clone();
        let sentence = sentence.clone();
        let translation = translation.clone();
        let parent = window.clone();
        translate.connect_clicked(move |button| {
            button.set_sensitive(false);
            let (sender, receiver) = tokio::sync::oneshot::channel::<Result<String, String>>();
            (editing.translate)(
                text_of(&sentence),
                Box::new(move |result| {
                    let _ = sender.send(result);
                }),
            );
            let button = button.clone();
            let translation = translation.clone();
            let parent = parent.clone();
            glib::spawn_future_local(async move {
                button.set_sensitive(true);
                match receiver.await {
                    Ok(Ok(text)) => translation.set_text(&text),
                    Ok(Err(error)) => message(Some(&parent), &error),
                    Err(_) => message(Some(&parent), "Can't translate"),
                }
            });
        });
    }
    let closing = window.clone();
    buttons[0].connect_clicked(move |_| closing.close());
    let on_done = RefCell::new(Some(on_done));
    let done = window.clone();
    buttons[1].connect_clicked(move |_| {
        let Some(on_done) = on_done.take() else { return };
        let text = text_of(&sentence).trim().to_owned();
        let chosen_deck = deck
            .selected_item()
            .and_downcast::<gtk::StringObject>()
            .map(|it| it.string().to_string())
            .filter(|it| !it.is_empty() && *it != format_deck);
        let edits = CardEdits {
            sentence: (text != original.trim()).then(|| CardSentence::new(text.clone(), word_offset(&text, &word_text, near))),
            translation: Some(translation.text().trim().to_owned()).filter(|it| !it.is_empty()),
            hint: hint.text().trim().to_owned(),
            tags: tags
                .text()
                .split([' ', ','])
                .map(str::trim)
                .filter(|it| !it.is_empty())
                .map(str::to_owned)
                .collect(),
            deck: chosen_deck,
            ..Default::default()
        };
        done.close();
        on_done(edits);
    });
    window.present();
}

/// Where `word` is in `sentence` as corrected (char indices): its place nearest `near`, where it
/// was; 0 if it's gone
pub fn word_offset(sentence: &str, word: &str, near: usize) -> usize {
    if word.is_empty() {
        return 0;
    }
    let sentence: Vec<char> = sentence.chars().collect();
    let word: Vec<char> = word.chars().collect();
    (0..sentence.len().saturating_sub(word.len() - 1))
        .filter(|&i| sentence[i..].starts_with(&word))
        .min_by_key(|&i| i.abs_diff(near))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_word_is_found_nearest_where_it_was() {
        assert_eq!(super::word_offset("見る、見る", "見る", 3), 3);
        assert_eq!(super::word_offset("見る、見る", "見る", 0), 0);
        assert_eq!(super::word_offset("食べた", "見る", 2), 0);
    }
}
