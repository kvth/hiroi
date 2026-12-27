//! Port of the Kotlin core's `ConjugationTable.kt`.
//!
//! A word's conjugations ([conjugator]) as a table, as the results' "Conjugations" and the
//! {conjugations} marker show them: a row for each form, affirmative and negative side by side,
//! the polite forms under the plain ones; the form that was looked up in bold. A word with two
//! (心配: a する verb and a な-adjective) has a table for each, each under what it's for. Above
//! them, a verb's intransitive or transitive partner ([verb_pairs]). What's made by a rule that
//! doesn't hold for every word (the pairs, お〜になる) says it's guessed. In the results, a row's name
//! says what the form is for when tapped, and the forms made with them (ている, てしまう…) are
//! folded under the table, each group of what they're made from folded too, with how many it has
//! and the first few endings; what has the one looked up is open. On
//! a card it has only the rows chosen for cards ([CARD_ROWS]), its look inline (the polite forms
//! and the row names fainter), in the card's colours, the descriptions as the names' tooltips;
//! the results page's CSS styles it by its classes instead.

use std::collections::HashSet;
use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;

use crate::anki::furigana::html as html_text;
use crate::anki::hiroi_styles;
use crate::dictionary::translator::TermGroup;
use crate::japanese::conjugator::{self, Conjugations, Form, Row};
use crate::japanese::verb_pairs::{self, Partner};
use crate::japanese::{deinflector, japanese, mazegaki};

/// `term`'s conjugations, by its entries' parts of speech; none if it doesn't conjugate
pub fn of(term: &TermGroup) -> Vec<Conjugations> {
    let rules: Vec<&str> = term.entries.iter().map(|e| e.rules.as_str()).collect();
    let parts: Vec<String> = term.entries.iter().map(|e| format!("{} {} {}", e.definition_tags, e.term_tags, e.glossary)).collect();
    // 勉強した: dictionaries list する verbs under the noun
    conjugator::conjugate(&term.expression, &term.reading, &rules, &parts, term.inflections.first().is_some_and(|i| i == "する"))
}

/// The verbs `term` goes with as an intransitive and transitive pair, if it's a verb that has one
pub fn pairs(term: &TermGroup, tables: &[Conjugations]) -> Vec<Partner> {
    if tables.iter().any(|t| t.kind.contains("verb")) { verb_pairs::of(&term.expression, &term.reading) } else { Vec::new() }
}

/// What was looked up as the tables have it: the form to put in bold (`text`) and its `name`
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Found {
    pub text: String,
    pub name: String,
}

/// What `term` was looked up as, if it's inflected (not the dictionary form): the form in the
/// tables it is, else the one it's an inflection of with the fewest steps, which Yomitan's
/// rules name ("Completed (てしまう) + -た" for 壊れちゃった); None if it's none of them. Written
/// otherwise than `term` (its other spelling 足が付く for 足がついた, 観る for 見た), it's the form spelled
/// as the tables have it ([same_form]).
pub fn find(tables: &[Conjugations], term: &TermGroup) -> Option<Found> {
    if term.inflections.is_empty() {
        return None;
    }
    let mut deinflected: Vec<(String, Vec<String>)> =
        deinflector::deinflect(&term.transformed).into_iter().map(|d| (d.text, d.inflections)).collect();
    deinflected.sort_by_key(|d| d.1.len());
    let candidates: Vec<(String, Vec<String>)> =
        [(term.source.clone(), Vec::new()), (term.transformed.clone(), Vec::new())].into_iter().chain(deinflected).collect();
    let steps_text = |steps: &[String]| steps.iter().map(|s| format!(" + {s}")).collect::<String>();
    for (text, steps) in &candidates {
        if let Some(name) = form_name(tables, std::slice::from_ref(text)) {
            return Some(Found { text: text.clone(), name: name + &steps_text(steps) });
        }
    }
    for (text, steps) in &candidates {
        if let Some((form, name)) = form(tables, &|f| same_form(text, f)) {
            return Some(Found { text: form.text.clone(), name: name + &steps_text(steps) });
        }
    }
    None
}

static NOT_KANA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\x{3040}-\x{30FF}]+").unwrap());

/// Whether `text` is `form` written another way: with some of its kanji in kana or the other
/// way round ([mazegaki]: 足がついた, 足が付いた), or other kanji with the same kana around them (見た, 観た).
fn same_form(text: &str, form: &Form) -> bool {
    let kana = |s: &str| NOT_KANA.replace_all(&japanese::to_hiragana(s), "*").into_owned();
    mazegaki::matches(text, &form.text, &form.kana)
        || mazegaki::matches(&form.text, text, &form.kana)
        || text.chars().any(japanese::is_kanji) && kana(text) == kana(&form.text)
}

/// Which form `bold` is, by its row and column: "Past, negative", "Present, polite";
/// None if it isn't in the tables
pub fn form_name(tables: &[Conjugations], bold: &[String]) -> Option<String> {
    form(tables, &matcher(bold)).map(|(_, name)| name)
}

/// The first form in the tables that `matches`, with its name as [form_name] gives it
fn form<'a>(tables: &'a [Conjugations], matches: &dyn Fn(&Form) -> bool) -> Option<(&'a Form, String)> {
    for conjugations in tables {
        for row in conjugations.rows.iter().chain(&conjugations.more) {
            let columns = [
                (&row.affirmative, ""),
                (&row.negative, "negative"),
                (&row.polite_affirmative, "polite"),
                (&row.polite_negative, "polite negative"),
            ];
            for (forms, column) in columns {
                if let Some(form) = forms.iter().find(|f| matches(f)) {
                    let name = if column.is_empty() { row.name.clone() } else { format!("{}, {column}", row.name) };
                    return Some((form, name));
                }
            }
        }
    }
    None
}

fn matcher(bold: &[String]) -> impl Fn(&Form) -> bool + '_ {
    let kana: HashSet<String> = bold.iter().filter(|b| !b.is_empty()).map(|b| japanese::to_hiragana(b)).collect();
    move |form: &Form| bold.contains(&form.text) || kana.contains(&japanese::to_hiragana(&form.kana))
}

/// Groups of rows for [card_key] besides [Conjugations::group]'s: the more forms
pub const MORE: &str = "more";

/// The verb pair line, as a card row
pub const PAIR: &str = "verb:Pair";

/// How [CARD_ROWS] names a row of `group`'s tables: "verb:Past", "more:Try (てみる)", "verb:Honorific (guessed)"
pub fn card_key(group: &str, row: &Row) -> String {
    format!("{group}:{}{}", row.name, if row.guessed { " (guessed)" } else { "" })
}

/// The rows cards have unless chosen otherwise: those where a verb or い-adjective changes
/// (the rest is made from them), a verb's own honorific and humble words (not the guessed
/// お〜になる) and its pair; な-adjectives none, as theirs are the word and an ending.
pub static CARD_DEFAULT: LazyLock<HashSet<String>> = LazyLock::new(|| {
    [
        "verb:Present",
        "verb:Past",
        "verb:て-form",
        "verb:Volitional",
        "verb:Potential",
        "verb:Honorific",
        "verb:Humble",
        PAIR,
        "adj-i:Present",
        "adj-i:Past",
        "adj-i:て-form",
        "adj-i:Adverb",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
});

/// The one table `conjugate` gives a word known to conjugate
fn single(mut tables: Vec<Conjugations>) -> Conjugations {
    assert_eq!(1, tables.len(), "one table");
    tables.remove(0)
}

/// Every row a card can have, as its key ([card_key]) and a name for choosing it: the rows of
/// a verb (書く, 開ける for the forms only transitive or ichidan verbs have), an い-adjective
/// and a な-adjective, then the more forms.
pub static CARD_ROWS: LazyLock<Vec<(String, String)>> = LazyLock::new(|| {
    let none: [&str; 0] = [];
    let verbs = [
        single(conjugator::conjugate("書く", "かく", &["v5"], &none, false)),
        single(conjugator::conjugate("開ける", "あける", &["v1"], &["vt"], false)),
        single(conjugator::conjugate("食べる", "たべる", &["v1"], &none, false)),
    ];
    let adjective = single(conjugator::conjugate("高い", "たかい", &["adj-i"], &none, false));
    let na = single(conjugator::conjugate("静か", "しずか", &[""], &["adj-na"], false));
    let mut out: IndexMap<String, String> = IndexMap::new();
    for row in verbs.iter().flat_map(|v| &v.rows) {
        if row.name == "Honorific" || row.name == "Humble" {
            // In their place: the own words (召し上がる, 伺う), then the guessed ones (お書きになる, お書きする)
            if row.name == "Humble" {
                continue;
            }
            out.insert("verb:Honorific".into(), "Verbs · Honorific, own words (召し上がる)".into());
            out.insert("verb:Humble".into(), "Verbs · Humble, own words (伺う)".into());
            out.insert("verb:Honorific (guessed)".into(), "Verbs · Honorific, guessed (お〜になる)".into());
            out.insert("verb:Humble (guessed)".into(), "Verbs · Humble, guessed (お〜する)".into());
        } else {
            out.insert(card_key(conjugator::VERB, row), format!("Verbs · {}", row.name));
        }
    }
    out.insert(PAIR.into(), "Verbs · Intransitive or transitive pair (guessed)".into());
    for row in &adjective.rows {
        out.insert(card_key(conjugator::ADJECTIVE, row), format!("い-adjectives · {}", row.name));
    }
    for row in &na.rows {
        out.insert(card_key(conjugator::NA_ADJECTIVE, row), format!("な-adjectives · {}", row.name));
    }
    for row in verbs.iter().flat_map(|v| &v.more).chain(&adjective.more).chain(&na.more) {
        out.entry(card_key(MORE, row))
            .or_insert_with(|| format!("More · {} · {}", if row.group.is_empty() { "adjectives" } else { &row.group }, row.name));
    }
    out.into_iter().collect()
});

/// A row name's ending, for its group's summary: ている in "Progressive (ている)"
static ENDING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(([^)]*)\)").unwrap());

/// [html_with] with Kotlin's defaults: no pairs, the default card rows, styles inline
pub fn html(tables: &[Conjugations], bold: &[String], card: bool) -> String {
    html_with(tables, bold, card, &[], &CARD_DEFAULT, true)
}

/// The tables as HTML. On a `card`, only the rows `card_rows` has ([card_key]), the more forms
/// chosen after the others; a table without any is left out, and the pair line without
/// [PAIR]. Empty if nothing is left. A card's styles are inline unless `inline_styles` is
/// false: then they're in the note type ([hiroi_styles]).
pub fn html_with(tables: &[Conjugations], bold: &[String], card: bool, pairs: &[Partner], card_rows: &HashSet<String>, inline_styles: bool) -> String {
    let mut s = String::new();
    let inline = card && inline_styles;
    let chosen: Vec<Conjugations> = tables
        .iter()
        .filter_map(|conjugations| {
            if !card {
                return Some(conjugations.clone());
            }
            let rows: Vec<Row> = conjugations
                .rows
                .iter()
                .filter(|r| card_rows.contains(&card_key(&conjugations.group, r)))
                .chain(conjugations.more.iter().filter(|r| card_rows.contains(&card_key(MORE, r))))
                .cloned()
                .collect();
            (!rows.is_empty()).then(|| Conjugations { rows, more: Vec::new(), ..conjugations.clone() })
        })
        .collect();
    if !pairs.is_empty() && (!card || card_rows.contains(PAIR)) {
        pair_line(&mut s, pairs, card, inline);
    }
    let matches = matcher(bold);
    for conjugations in &chosen {
        if chosen.len() > 1 {
            s.push_str("<div class=\"conjugation-kind\"");
            s.push_str(&hiroi_styles::CONJUGATION_KIND.attribute(inline));
            s.push('>');
            s.push_str(&html_text::escape(&conjugations.kind));
            s.push_str("</div>");
        }
        table(&mut s, &conjugations.rows, &matches, card, inline, Some(&conjugations.kind));
        if !card && !conjugations.more.is_empty() {
            let open = |rows: &[&Row]| if rows.iter().any(|row| row.forms().iter().any(&matches)) { " open" } else { "" };
            let more: Vec<&Row> = conjugations.more.iter().collect();
            s.push_str("<details class=\"conjugation-more\"");
            s.push_str(open(&more));
            s.push_str("><summary>More forms ");
            count(&mut s, more.len());
            s.push_str("</summary>");
            let mut groups: IndexMap<&str, Vec<&Row>> = IndexMap::new();
            for row in &conjugations.more {
                groups.entry(row.group.as_str()).or_default().push(row);
            }
            if groups.len() == 1 {
                table(&mut s, &conjugations.more, &matches, false, false, None);
            } else {
                for (group, rows) in &groups {
                    s.push_str("<details class=\"form-group\"");
                    s.push_str(open(rows));
                    s.push_str("><summary>");
                    s.push_str(&html_text::escape(group));
                    s.push(' ');
                    count(&mut s, rows.len());
                    let endings: Vec<&str> = rows.iter().filter_map(|r| ENDING.captures(&r.name).map(|m| m.get(1).unwrap().as_str())).collect();
                    if !endings.is_empty() {
                        s.push_str(" <span class=\"form-endings\" lang=\"ja\">");
                        s.push_str(&html_text::escape(&endings.iter().take(3).copied().collect::<Vec<_>>().join("・")));
                        if endings.len() > 3 {
                            s.push('…');
                        }
                        s.push_str("</span>");
                    }
                    s.push_str("</summary>");
                    let rows: Vec<Row> = rows.iter().map(|r| (*r).clone()).collect();
                    table(&mut s, &rows, &matches, false, false, None);
                    s.push_str("</details>");
                }
            }
            s.push_str("</details>");
        }
    }
    s
}

fn count(s: &mut String, n: usize) {
    s.push_str(&format!("<span class=\"form-count\">{n}</span>"));
}

/// "Transitive · intransitive: 開く": what the verb is and its partners, each tappable to look up in the results
fn pair_line(s: &mut String, pairs: &[Partner], card: bool, inline: bool) {
    let transitive = !pairs[0].transitive;
    s.push_str("<div class=\"verb-pair\"");
    s.push_str(&hiroi_styles::VERB_PAIR.attribute(inline));
    s.push('>');
    s.push_str(if transitive { "Transitive (takes an object) · intransitive: " } else { "Intransitive (no object) · transitive: " });
    for (i, partner) in pairs.iter().filter(|p| p.transitive != transitive).enumerate() {
        if i > 0 {
            s.push('、');
        }
        let written = html_text::escape(&partner.written);
        if card {
            s.push_str(&format!("<span lang=\"ja\">{written}</span>"));
        } else {
            s.push_str(&format!("<span class=\"pair-word\" lang=\"ja\" role=\"link\" tabindex=\"0\" data-query=\"{written}\">{written}</span>"));
        }
    }
    guess(s, inline);
    s.push_str("</div>");
}

/// " (guessed)": what's made by a rule that doesn't hold for every word; `inline`: styled for a card
fn guess(s: &mut String, inline: bool) {
    s.push_str(" <span class=\"guessed\"");
    s.push_str(&hiroi_styles::GUESSED.attribute(inline));
    s.push_str(">(guessed)</span>");
}

/// `kind`: the main table's, which has the columns' names; None for the more forms. `inline`: a card's, styled inline
fn table(s: &mut String, rows: &[Row], matches: &dyn Fn(&Form) -> bool, card: bool, inline: bool, kind: Option<&str>) {
    let cell_style = hiroi_styles::CONJUGATION_CELL.attribute(inline);
    let name_style = hiroi_styles::CONJUGATION_NAME.attribute(inline);
    let polite_style = hiroi_styles::POLITE.attribute(inline);
    let cell = |s: &mut String, plain: &[Form], polite: &[Form]| {
        s.push_str("<td lang=\"ja\"");
        s.push_str(&cell_style);
        s.push('>');
        for (forms, kind) in [(plain, "plain"), (polite, "polite")] {
            for form in forms {
                s.push_str(&format!("<div class=\"{kind}\""));
                if kind == "polite" {
                    s.push_str(&polite_style);
                }
                s.push('>');
                let text = html_text::escape(&form.text);
                if matches(form) {
                    s.push_str(&format!("<b class=\"looked-up\">{text}</b>"));
                } else {
                    s.push_str(&text);
                }
                s.push_str("</div>");
            }
        }
        s.push_str("</td>");
    };
    s.push_str("<table class=\"conjugation-table\"");
    if let Some(kind) = kind {
        s.push_str(&format!(" data-kind=\"{}\"", html_text::escape(kind)));
    }
    s.push_str(&hiroi_styles::CONJUGATION_TABLE.attribute(inline));
    s.push('>');
    if kind.is_some() {
        s.push_str(&format!("<tr><th{name_style}></th><th{name_style}>Affirmative</th><th{name_style}>Negative</th></tr>"));
    }
    for row in rows {
        s.push_str("<tr><th");
        s.push_str(&name_style);
        if card && !row.description.is_empty() {
            s.push_str(&format!(" title=\"{}\"", html_text::escape(&row.description)));
        }
        s.push('>');
        if card || row.description.is_empty() {
            s.push_str(&html_text::escape(&row.name));
        } else {
            s.push_str(&format!(
                "<span class=\"form-name\" role=\"button\" tabindex=\"0\" aria-expanded=\"false\" onclick=\"formInfo(this)\">{}</span>",
                html_text::escape(&row.name)
            ));
        }
        if row.guessed {
            guess(s, inline);
        }
        s.push_str("</th>");
        cell(s, &row.affirmative, &row.polite_affirmative);
        cell(s, &row.negative, &row.polite_negative);
        s.push_str("</tr>");
        if !card && !row.description.is_empty() {
            s.push_str(&format!("<tr class=\"form-info\" hidden><td colspan=\"3\">{}</td></tr>", html_text::escape(&row.description)));
        }
    }
    s.push_str("</table>");
}

#[cfg(test)]
#[path = "conjugation_table_tests.rs"]
mod tests;
