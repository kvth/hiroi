use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use indexmap::IndexMap;
use regex::Regex;

use super::*;
use crate::anki::example_corpus::Group;
use crate::dictionary::translator::ResultSection;
use crate::dictionary::yomitan::TermMeta;
use crate::japanese::kanji_lists::kanji_levels;

// ---- Kotlin's constructors and string functions ---------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn entry(expression: &str, reading: &str, definition_tags: &str, rules: &str, score: i32, glossary: &str, sequence: i64, term_tags: &str, dictionary: &str, priority: i32) -> TermEntry {
    TermEntry {
        dictionary: dictionary.into(),
        priority,
        ..TermEntry::new(expression, reading, definition_tags, rules, score, glossary, sequence, term_tags)
    }
}

fn meta(expression: &str, mode: &str, data: &str, dictionary: &str, priority: i32) -> TermMeta {
    TermMeta {
        dictionary: dictionary.into(),
        priority,
        ..TermMeta::new(expression, mode, data)
    }
}

fn kanji_entry(character: &str, onyomi: &str, kunyomi: &str, meanings: &[&str], dictionary: &str) -> KanjiEntry {
    KanjiEntry {
        dictionary: dictionary.into(),
        ..KanjiEntry::new(character, onyomi, kunyomi, "", meanings.iter().map(|m| m.to_string()).collect())
    }
}

fn group(expression: &str, reading: &str, source: &str, inflections: &[&str], entries: Vec<TermEntry>, meta: Vec<TermMeta>) -> TermGroup {
    TermGroup::new(expression, reading, source, inflections.iter().map(|i| i.to_string()).collect(), entries, meta)
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn result(terms: Vec<TermGroup>, kanji: Vec<KanjiEntry>, end: usize) -> LookupResult {
    LookupResult::new(0, end, terms, kanji)
}

fn sectioned(terms: Vec<TermGroup>, end: usize, sections: Vec<ResultSection>) -> LookupResult {
    LookupResult {
        sections,
        ..LookupResult::new(0, end, terms, Vec::new())
    }
}

fn section(first: usize, title: &str, count: i32, tiles: bool, results: &[usize], words: &[&str]) -> ResultSection {
    ResultSection {
        count,
        tiles,
        results: results.to_vec(),
        words: strings(words),
        ..ResultSection::new(first, title)
    }
}

fn notes(items: &[(&str, &[i64])]) -> HashMap<String, Vec<i64>> {
    items.iter().map(|(k, v)| (k.to_string(), v.to_vec())).collect()
}

fn styles(items: &[(&str, &str)]) -> IndexMap<String, String> {
    items.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn colors() -> Colors {
    Colors::new("#000000", "#666666", "#0055AA")
}

fn results_html() -> ResultsHtml {
    ResultsHtml::new(colors())
}

/// Kotlin's `0xFF28C85A.toInt()`
fn argb(v: u32) -> i32 {
    v as i32
}

/// `document(result, anki, emptyMap(), cards)` with the options' defaults
fn doc(html: &ResultsHtml, result: &LookupResult, anki: Option<&AnkiStatus>, cards: bool) -> String {
    html.document(result, anki, &IndexMap::new(), cards, PageOptions::default())
}

fn doc_with(html: &ResultsHtml, result: &LookupResult, anki: Option<&AnkiStatus>, cards: bool, options: PageOptions<'_>) -> String {
    html.document(result, anki, &IndexMap::new(), cards, options)
}

/// Kotlin's `indexOf`: -1 if it isn't there (byte offsets, which compare as Kotlin's do)
fn index_of(text: &str, s: &str) -> i64 {
    text.find(s).map_or(-1, |i| i as i64)
}

fn index_of_from(text: &str, s: &str, from: i64) -> i64 {
    text.get(from.max(0) as usize..).and_then(|t| t.find(s)).map_or(-1, |i| i as i64 + from.max(0))
}

/// Kotlin's `substringAfter`: all of it if `delimiter` isn't there
fn after<'s>(text: &'s str, delimiter: &str) -> &'s str {
    text.find(delimiter).map_or(text, |i| &text[i + delimiter.len()..])
}

/// Kotlin's `substringAfter(delimiter, "")`
fn after_or_empty<'s>(text: &'s str, delimiter: &str) -> &'s str {
    text.find(delimiter).map_or("", |i| &text[i + delimiter.len()..])
}

fn before<'s>(text: &'s str, delimiter: &str) -> &'s str {
    text.find(delimiter).map_or(text, |i| &text[..i])
}

fn count(pattern: &str, text: &str) -> usize {
    Regex::new(pattern).unwrap().find_iter(text).count()
}

fn starts(text: &str, pattern: &str) -> Vec<usize> {
    Regex::new(pattern).unwrap().find_iter(text).map(|m| m.start()).collect()
}

macro_rules! has {
    ($text:expr, $s:expr) => {{
        let (text, s) = (&$text, &$s);
        let (text, s): (&str, &str) = (text.as_ref(), s.as_ref());
        assert!(text.contains(s), "missing: {s}\nin: {}", text.chars().take(3000).collect::<String>());
    }};
}

macro_rules! lacks {
    ($text:expr, $s:expr) => {{
        let (text, s) = (&$text, &$s);
        let (text, s): (&str, &str) = (text.as_ref(), s.as_ref());
        assert!(!text.contains(s), "there: {s}");
    }};
}

// ---- The test class's fields ---------------------------------------------------------------------

fn term() -> TermGroup {
    group(
        "届く",
        "とどく",
        "届かなかった",
        &["negative", "-た"],
        vec![
            entry("届く", "とどく", "★", "v5", 0, r#"[{"type":"structured-content","content":{"tag":"span","data":{"class":"tag"},"content":"5-dan"}}]"#, 0, "", "Jitendex", 1),
            entry("届く", "とどく", "", "v5", 0, r#"["to reach", "to arrive"]"#, 0, "", "JMdict <b>", 2),
        ],
        vec![meta("届く", "freq", "[2412]", "JPDB", 3), meta("届く", "pitch", r#"[{"reading":"とどく","pitches":[{"position":2}]}]"#, "NHK", 4)],
    )
}

fn the_page() -> String {
    results_html().document(
        &result(vec![term()], vec![], 6),
        Some(&AnkiStatus::new(notes(&[("届く", &[42])]))),
        &styles(&[("Jitendex", "span[data-sc-class=\"tag\"] { color: red; }")]),
        true,
        PageOptions::default(),
    )
}

#[test]
fn shows_the_word_like_yomitan() {
    let html = the_page();
    has!(html, "<span class=\"headword\" lang=\"ja\"><span class=\"word\"><ruby>届<rt>とど</rt></ruby>く</span></span>");
    has!(html, ">negative</span> « <span"); // the inflections, each tappable (explainsTheInflectionsOnATap)
    has!(html, "<span class=\"tag anki\" id=\"anki0\"><span class=\"label\">✓ in Anki</span></span>");
    has!(html, "<span class=\"tag frequency\" data-details=\"JPDB\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">JPDB</span><span class=\"value\">2412</span></span>");
    has!(html, "class=\"tag pitch\" data-details=\"NHK\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">NHK</span>");
    // With what's marked of its definitions (MARKS)
    // A tap adds it unless it's blocked (already in Anki, or added); a long press still opens its dialog then
    has!(html, "onclick=\"if (!this.classList.contains('blocked')) hiroi({type: 'addCard', index: 0, marks: marks(0)})\"");
    has!(html, "function contextsTag(i, label, details) {");
    has!(html, ".tag.contexts .label");
    has!(html, "function setCard(i, label, enabled, kind) { var b = document.getElementById('card' + i); if (b) { cardLook(b, label, kind); blockCard(b, !enabled); } }");
    // Its icon, ＋ and Anki's card, saying what it does
    has!(html, "aria-label=\"＋ Anki\" title=\"＋ Anki\"");
    has!(html, "<path d=\"M19 1.8v6.4M15.8 5h6.4\"");
    // An existing note can be opened: Anki's card, long-pressed the card dialog
    has!(html, "<button class=\"card icon open\" id=\"open0\" aria-label=\"Open in Anki\" title=\"Open in Anki\" onclick=\"hiroi({type: 'openNote', index: 0})\" data-index=\"0\"><svg");
    has!(html, "closest('.card[data-index]')");
}

fn rule_page(rule: Option<WordRule>, anki: Option<&AnkiStatus>) -> String {
    let html = results_html().with_word_rule(move |w| if w == "届く" { rule.clone() } else { None });
    doc(&html, &result(vec![term()], vec![], 6), anki, false)
}

#[test]
fn the_anki_tag_says_which_mark_rule_the_words_note_matches() {
    let asking = AnkiStatus::asking();
    // In its colour, without waiting for Anki, and without the Anki check set up
    let mature = rule_page(Some(WordRule::new("Mature", argb(0xFF28C85A), "prop:ivl>=21")), Some(&asking));
    has!(
        mature,
        "<span class=\"tag anki rule\" id=\"anki0\" data-details=\"In Anki, marked Mature: prop:ivl&gt;=21\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\" style=\"background: #28C85A\">✓ Mature</span></span>"
    );
    assert!(!(mature.contains("id=\"anki0\" class") || mature.contains("not-anki\" id=\"anki0\"")));
    has!(rule_page(Some(WordRule::new("Mature", argb(0xFF28C85A), "prop:ivl>=21")), None), "✓ Mature");
    // Anki's answer leaves it as it is
    has!(mature, "if (t && !t.classList.contains('rule')) { t.className = 'tag anki';");
    // A note in the other kana, a rule for the whole base filter, a long name cut short, dark text on a light colour
    let other = rule_page(
        Some(WordRule {
            note: Some("トドク".into()),
            ..WordRule::new("Words I nearly know", argb(0xFFFFE066), "")
        }),
        Some(&asking),
    );
    has!(other, "data-details=\"In Anki, marked Words I nearly know\nThe note is トドク, in the other kana\"");
    has!(other, "<span class=\"label\" style=\"background: #FFE066; color: #000\">✓ Words I nea…</span>");
    // No rule: a tag out of sight, for inAnki() once Anki has the word
    has!(rule_page(None, Some(&asking)), "<span class=\"tag not-anki\" id=\"anki0\">");
    // Only another spelling of a note's word (the field script's forms): plainer, whose note it is, its level
    let form = rule_page(
        Some(WordRule {
            memory: Some(NoteMemory::new(Some(1))),
            form_of: Some("屆く".into()),
            ..WordRule::new("Learning", argb(0xFFFFA600), "-is:new")
        }),
        Some(&asking),
    );
    has!(
        form,
        concat!(
            "<span class=\"tag anki-form\" id=\"anki0\" data-details=\"In Anki as 屆く, marked Learning: -is:new\n届く is one of its other spellings\nFSRS stability 1–3 weeks (level 2 of 6)\" ",
            "role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\"><span class=\"dot\" aria-hidden=\"true\" style=\"color: #FFA600\">●</span> Learning · <span lang=\"ja\">屆く</span>",
            "<span class=\"level\" role=\"img\" aria-label=\"level 2 of 6\">●●○○○○</span></span></span>"
        )
    );
    lacks!(form, "✓ Learning");
    // Anki saying the word has a note of its own (added since the sync) makes it "✓ in Anki"
    has!(form, "['data-details', 'role', 'tabindex', 'onclick'].forEach(function (a) { t.removeAttribute(a); });");
}

#[test]
fn the_anki_tag_shows_how_well_the_word_is_known() {
    let page = |memory: Option<NoteMemory>| {
        rule_page(
            Some(WordRule {
                memory,
                ..WordRule::new("Mature", argb(0xFF28C85A), "prop:ivl>=21")
            }),
            Some(&AnkiStatus::asking()),
        )
    };
    // Level 4 of 6 as dots, and due
    let due = page(Some(NoteMemory {
        due: true,
        recall_low: true,
        hard: true,
        ..NoteMemory::new(Some(3))
    }));
    has!(due, "✓ Mature<span class=\"level\" role=\"img\" aria-label=\"level 4 of 6\">●●●●○○</span> · due</span></span>");
    has!(
        due,
        concat!(
            "data-details=\"In Anki, marked Mature: prop:ivl&gt;=21\nFSRS stability 2–6 months (level 4 of 6)\n",
            "Due · recall now below 85% · hard for you (difficulty above 70%)\""
        )
    );
    // Without FSRS, by interval; nothing known (or not shown), the tag as it was
    assert_eq!(
        "Interval a year or more (level 6 of 6)\nIn learning steps",
        NoteMemory {
            by_interval: true,
            learning: true,
            ..NoteMemory::new(Some(5))
        }
        .details()
    );
    assert_eq!(
        "FSRS stability under a week (level 1 of 6)\nRecall now below 70%",
        NoteMemory {
            recall_low: true,
            recall_very_low: true,
            ..NoteMemory::new(Some(0))
        }
        .details()
    );
    has!(page(None), "✓ Mature</span></span>");
}

fn itsu_entry(expression: &str, tags: &str) -> TermEntry {
    entry(expression, "いつ", tags, "", 0, "[\"when\"]", 300, "", "Jitendex", 1)
}

fn itsu(tags: [&str; 3]) -> Vec<TermGroup> {
    let word = group("いつ", "いつ", "いつ", &[], vec![itsu_entry("いつ", tags[0])], vec![]);
    let spelling = TermGroup {
        spelling_of: Some(Headword::new("いつ", "いつ")),
        ..group("何時", "いつ", "いつ", &[], vec![itsu_entry("何時", tags[1])], vec![])
    };
    let other = group("五", "いつ", "いつ", &[], vec![itsu_entry("五", tags[2])], vec![]);
    vec![word, spelling, other]
}

#[test]
fn a_words_spellings_are_one_result_to_choose_from() {
    let html = doc(&results_html(), &result(itsu(["★", "rare", ""]), vec![], 2), None, true);
    // Both results are on the page, 何時's hidden until it's chosen; each has its own card button
    has!(html, "<div class=\"entry\" data-spellings=\"0\" data-index=\"0\">");
    has!(html, "<div class=\"entry unchosen\" data-spellings=\"0\" data-index=\"1\">");
    has!(html, "<span class=\"spelling chosen\" role=\"radio\" aria-checked=\"true\" tabindex=\"0\" lang=\"ja\" data-spellings=\"0\" data-index=\"0\" onclick=\"spell(this)\">いつ</span>");
    has!(html, "data-index=\"1\" onclick=\"spell(this)\">何時</span>");
    has!(html, "hiroi({type: 'addCard', index: 1, marks: marks(1)})");
    // 五 is another word: no choices
    has!(html, "<div class=\"entry folded\"><div class=\"header\">");
    assert_eq!(2, count("class=\"spellings\"", &html));
}

#[test]
fn a_warning_by_the_card_button_says_another_form_of_the_word_is_in_anki() {
    let result = result(itsu(["", "", ""]), vec![], 2);
    let page = |anki: Option<&AnkiStatus>, rule: Option<&str>, cards: bool| {
        let rule = rule.map(str::to_string);
        let html = results_html().with_word_rule(move |w| if Some(w) == rule.as_deref() { Some(WordRule::new("Mature", argb(0xFF28C85A), "")) } else { None });
        doc(&html, &result, anki, cards)
    };
    // 何時 has a note: いつ's ⚠ shows before its card button and says so when tapped; 何時's waits, hidden, for いつ's note
    let html = page(Some(&AnkiStatus::new(notes(&[("何時", &[7])]))), None, true);
    has!(
        html,
        "<span class=\"other-form\" id=\"forms0\" role=\"button\" tabindex=\"0\" aria-label=\"Another form is in Anki\" onclick=\"showTag(this)\" data-details=\"Already in Anki as another form: 何時\">⚠\u{FE0E}</span><button class=\"card icon\" id=\"card0\""
    );
    has!(html, "id=\"forms1\" role=\"button\" tabindex=\"0\" aria-label=\"Another form is in Anki\" onclick=\"showTag(this)\" hidden>");
    // 五 is another word
    lacks!(html, "id=\"forms2\"");
    has!(html, "function otherForms(i, details) {");
    // Tapped, it says so without folding the result, as the header's buttons don't
    has!(html, "t.closest('button:not(.fold), .kanji-link, .other-form')");
    // From the last sync too, without waiting for Anki
    has!(page(Some(&AnkiStatus::asking()), Some("いつ"), true), "data-details=\"Already in Anki as another form: いつ\">");
    // Without card buttons, none
    lacks!(page(Some(&AnkiStatus::new(notes(&[("何時", &[7])]))), None, false), "other-form\"");
    // いつ in Anki itself: no ⚠, its tag says so; nor once a card adds it (inAnki())
    let both = page(Some(&AnkiStatus::new(notes(&[("何時", &[7]), ("いつ", &[8])]))), None, true);
    has!(both, "id=\"forms0\" role=\"button\" tabindex=\"0\" aria-label=\"Another form is in Anki\" onclick=\"showTag(this)\" hidden>");
    has!(both, "id=\"forms1\" role=\"button\" tabindex=\"0\" aria-label=\"Another form is in Anki\" onclick=\"showTag(this)\" hidden>");
    has!(both, "var w = document.getElementById('forms' + i); if (w) w.hidden = true;");
    has!(
        page(Some(&AnkiStatus::new(notes(&[("何時", &[7])]))), Some("いつ"), true),
        "id=\"forms0\" role=\"button\" tabindex=\"0\" aria-label=\"Another form is in Anki\" onclick=\"showTag(this)\" hidden>"
    );
    // 何時 only a form of a note's word isn't in Anki itself, and neither is いつ: the ⚠ is left to Anki's answer
    let form_html = results_html().with_word_rule(|_| {
        Some(WordRule {
            form_of: Some("五".into()),
            ..WordRule::new("Mature", argb(0xFF28C85A), "")
        })
    });
    let form = doc(&form_html, &result, Some(&AnkiStatus::asking()), true);
    has!(form, "id=\"forms0\" role=\"button\" tabindex=\"0\" aria-label=\"Another form is in Anki\" onclick=\"showTag(this)\" hidden>");
    has!(form, "id=\"forms1\" role=\"button\" tabindex=\"0\" aria-label=\"Another form is in Anki\" onclick=\"showTag(this)\" hidden>");
    // A result's other headwords (related terms grouped) are its other forms too
    let merged = TermGroup {
        headwords: vec![Headword::new("いつ", "いつ"), Headword::new("何時", "いつ")],
        ..group("いつ", "いつ", "いつ", &[], vec![itsu_entry("いつ", ""), itsu_entry("何時", "")], vec![])
    };
    assert_eq!(strings(&["何時"]), LookupResult::new(0, 2, vec![merged], vec![]).other_forms(0));
    assert_eq!(strings(&["何時"]), result.other_forms(0));
    assert_eq!(strings(&["いつ"]), result.other_forms(1));
    assert_eq!(Vec::<String>::new(), result.other_forms(2));
}

#[test]
fn a_words_spellings_as_tiles_each_open_their_own_result_with_the_choices() {
    // Butterfisch by meaning: 真魚鰹, then 鯧 and マナガツオ of the same entry, as tiles
    let entry = |expression: &str| entry(expression, "まながつお", "", "", 0, "[\"Butterfisch\"]", 36193, "", "Wadoku", 1);
    let mut terms = vec![group("真魚鰹", "まながつお", "Butterfisch", &[], vec![entry("真魚鰹")], vec![])];
    for s in ["鯧", "マナガツオ"] {
        terms.push(TermGroup {
            spelling_of: Some(Headword::new("真魚鰹", "まながつお")),
            ..group(s, "まながつお", "Butterfisch", &[], vec![entry(s)], vec![])
        });
    }
    let html = doc(&results_html(), &sectioned(terms, 11, vec![ResultSection::new(0, "Meaning")]), None, false);
    // Each tile has its result, shown when it's tapped: none hidden as a spelling to choose
    for i in 0..=2 {
        has!(html, format!("onclick=\"openTile({i})\""));
    }
    assert_eq!(3, count("<div class=\"tile-full\"><div class=\"entry\"><div class=\"spellings\"", &html));
    lacks!(html, "unchosen\"");
    // Each with the spellings to choose from, its own chosen; another opens its tile
    let tile = &html[html.find("id=\"tile1\"").unwrap()..html.find("id=\"tile2\"").unwrap()];
    has!(tile, "<span class=\"spelling\" role=\"radio\" aria-checked=\"false\" tabindex=\"0\" lang=\"ja\" data-spellings=\"0\" data-index=\"0\" onclick=\"spellTile(this)\">真魚鰹</span>");
    has!(tile, "<span class=\"spelling chosen\" role=\"radio\" aria-checked=\"true\" tabindex=\"0\" lang=\"ja\" data-spellings=\"0\" data-index=\"1\" onclick=\"spellTile(this)\">鯧</span>");
    has!(tile, "data-index=\"2\" onclick=\"spellTile(this)\">マナガツオ</span>");
    has!(html, "function spellTile(c)");
}

#[test]
fn says_how_often_a_word_was_looked_up_from_the_second_time() {
    let page = |lookups: i32| {
        doc_with(
            &results_html(),
            &result(vec![term()], vec![], 6),
            None,
            false,
            PageOptions {
                lookups: Some(Box::new(move |word| (word == "届く").then(|| WordStats::new(word, "とどく", lookups, 0, 0, 0)))),
                ..Default::default()
            },
        )
    };
    lacks!(page(1), "tag lookups");
    let html = page(3);
    let date = lookup_history::date(0, &Zone::UTC);
    has!(
        html,
        format!("<span class=\"tag lookups\" data-details=\"Looked up 3 times, the first on {date}\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">3×</span></span>")
    );
}

#[test]
fn shows_a_words_comment_under_its_header_with_a_button_to_write_one() {
    type Comments = Box<dyn Fn(&str, &str) -> Option<String> + Send + Sync>;
    let page = |comments: Option<Comments>| {
        doc_with(
            &results_html(),
            &result(vec![term()], vec![], 6),
            None,
            false,
            PageOptions {
                comments,
                ..Default::default()
            },
        )
    };
    let without = page(None);
    lacks!(after(&without, "<body>"), "comment");
    let none = page(Some(Box::new(|_, _| None)));
    has!(none, "<button class=\"comment-edit\" aria-label=\"Comment\" onclick=\"hiroi({type: 'comment', index: 0})\">✎</button>");
    has!(none, "<div class=\"comment\" id=\"comment0\" role=\"button\" onclick=\"hiroi({type: 'comment', index: 0})\" hidden></div>");
    let html = page(Some(Box::new(|word, reading| (word == "届く" && reading == "とどく").then(|| "<b>mine</b>\n2nd line".to_string()))));
    has!(html, "<div class=\"comment\" id=\"comment0\" role=\"button\" onclick=\"hiroi({type: 'comment', index: 0})\">&lt;b&gt;mine&lt;/b&gt;\n2nd line</div>");
    // Under the tags, before the definitions
    let tags = index_of(&html, "<div class=\"tags\">");
    let comment = index_of(&html, "id=\"comment0\"");
    assert!((tags < 0 || tags < comment) && comment < index_of(&html, "<ol class=\"definitions\""));
}

fn pitch_page(term: TermGroup, forms: PitchForms) -> String {
    doc_with(
        &results_html(),
        &result(vec![term], vec![], 6),
        None,
        false,
        PageOptions {
            pitch_accents: forms,
            ..Default::default()
        },
    )
}

fn forms(text: bool, position: bool, graph: bool) -> PitchForms {
    PitchForms { text, position, graph }
}

#[test]
fn shows_pitch_accents_in_the_forms_chosen() {
    let html = the_page();
    // A line per dictionary under the tags, by default the reading with its line and the position
    has!(
        html,
        "<li class=\"pronunciation-group\"><span class=\"tag pitch\" data-details=\"NHK\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">NHK</span></span><ul class=\"pronunciation-list\">"
    );
    has!(html, "<span class=\"pronunciation-text\">");
    has!(html, "<span class=\"pronunciation-downstep-notation-number\">2</span>");
    // (The header's Anki buttons are icons of their own)
    lacks!(before(after(&html, "pronunciation-group-list\""), "<ol class=\"definitions\""), "<svg");
    assert!(index_of(&html, "<div class=\"tags\">") < index_of(&html, "pronunciation-group-list\"") && index_of(&html, "pronunciation-group-list\"") < index_of(&html, "<ol class=\"definitions\""));
    let graph = pitch_page(term(), forms(false, false, true));
    has!(before(after(&graph, "pronunciation-group-list\""), "<ol class=\"definitions\""), "<svg");
    lacks!(graph, "<span class=\"pronunciation-text\">");
    lacks!(pitch_page(term(), forms(false, false, false)), "pronunciation-group\"");
}

#[test]
fn shows_the_ipa_like_yomitan() {
    let ipa = meta("届く", "ipa", r#"[{"reading":"とどく","transcriptions":[{"ipa":"[to̞do̞kɯ̟]","tags":["東京"]}]}]"#, "Wiktionary IPA", 5);
    let with_ipa = || {
        let mut t = term();
        t.meta.push(ipa.clone());
        t
    };
    let shown = pitch_page(with_ipa(), PitchForms::default());
    has!(
        shown,
        "<li class=\"pronunciation-group\"><span class=\"tag pitch\" data-details=\"Wiktionary IPA\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">Wiktionary IPA</span></span>"
    );
    has!(
        shown,
        concat!(
            "<li class=\"pronunciation\" data-pronunciation-type=\"phonetic-transcription\"><span class=\"tag label\" data-category=\"default\" data-details=\"東京\" ",
            "role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">東京</span></span>",
            "<span class=\"pronunciation-text-container\">[to̞do̞kɯ̟]</span></li>"
        )
    );
    assert!(index_of(&shown, ">NHK<") < index_of(&shown, ">Wiktionary IPA<"), "after the pitch accents' dictionary");
    // The pitch accent options are only for pitch accents
    let no_pitch = pitch_page(with_ipa(), forms(false, false, false));
    has!(no_pitch, "[to̞do̞kɯ̟]");
    lacks!(no_pitch, ">NHK<");
}

#[test]
fn names_dictionaries_by_the_names_they_were_given() {
    let html = results_html().with_aliases(|| styles(&[("JMdict <b>", "JMdict"), ("JPDB", "Frequency")]));
    let named = doc(&html, &result(vec![term()], vec![], 6), None, false);
    // Tapped, its tag still says its title, as in Yomitan
    has!(
        named,
        concat!(
            "<span class=\"tag dictionary\" title=\"JMdict &lt;b&gt;\" data-details=\"JMdict &lt;b&gt;\" role=\"button\" tabindex=\"0\" ",
            "onclick=\"showTag(this)\"><span class=\"label\">JMdict</span></span>"
        )
    );
    has!(named, "<span class=\"label\">Frequency</span><span class=\"value\">2412</span>");
    // Its styles still go by its title
    has!(named, "data-dictionary=\"JMdict &lt;b&gt;\"");
}

#[test]
fn shows_the_word_where_a_dictionary_writes_a_mark_for_it() {
    let wadoku = group(
        "記帳",
        "きちょう",
        "記帳",
        &[],
        vec![entry("記帳", "きちょう", "", "n.", 0, r#"["ki·chō 記帳 n. die Eintragung.\n～義務 ~gimu die Buchführungspflicht"]"#, 4367, "", "和独大辞典", 0)],
        vec![],
    );
    let page = |marks: IndexMap<String, HeadwordMark>| {
        let html = results_html().with_headword_marks(move || marks.clone());
        doc(&html, &result(vec![wadoku.clone()], vec![], 2), None, false)
    };
    let filled = page([("和独大辞典".to_string(), HeadwordMark::Word)].into_iter().collect());
    has!(filled, "die Eintragung.<br><span style=\"font-weight:bold\">記帳</span>義務 ~gimu");
    let left = page(IndexMap::new());
    has!(left, "die Eintragung.<br>～義務 ~gimu");
}

#[test]
fn keeps_the_buttons_together_beside_or_under_the_word() {
    let html = the_page();
    // In a narrow panel the buttons wrap under the word as one group, rather than squeezing it into a column
    let actions = before(after(&html, "<div class=\"actions\">"), "</div>");
    assert!(actions.contains("id=\"open0\"") && actions.contains("id=\"card0\""), "{actions}");
    lacks!(before(&html, "<span class=\"headword\""), "<div class=\"actions\">");
}

#[test]
fn a_result_folds_to_its_header() {
    let html = the_page();
    // A ▾ last among the buttons, and a tap on the header (FOLDING) does the same
    let actions = before(after(&html, "<div class=\"actions\">"), "</div>");
    assert!(actions.ends_with("</svg></button><button class=\"fold\" aria-label=\"Entry\" aria-expanded=\"true\"></button>"), "{actions}");
    has!(html, "function toggleFold(entry)");
    has!(html, "body:not(.kanji-tab) .entry.folded > :not(.header):not(.spellings):not(.meanings-in-short):not(.tags) { display: none; }");
    // Its frequencies (the average) stay, its other tags go
    has!(html, ".entry.folded > .tags > :not(.frequency):not(.more-tags) { display: none; }");
    // ...on the right of its meanings in short, no line of their own
    has!(html, ".entry.folded > .tags:not(:has([aria-expanded=\"true\"])) { grid-column: 2;");
    // A tap on a folded one's meanings in short unfolds it, as choosing a spelling does
    has!(html, "t.closest('.entry > .header, .entry.folded > .meanings-in-short')");
    has!(html, "if (chosen && e.classList.contains('folded')) toggleFold(e);");
    // A kanji of the text too, open when no word was found
    let kanji = doc(&results_html(), &result(vec![], vec![kanji_entry("届", "カイ", "とど.く", &["deliver"], "KANJIDIC")], 1), None, false);
    has!(kanji, "<div class=\"entry kanji\" data-tabs=\"\"><div class=\"header\"><span class=\"character\" lang=\"ja\">届</span><button class=\"fold\" aria-label=\"Entry\" aria-expanded=\"true\"></button></div>");
    has!(kanji, "<div class=\"meanings-in-short\"><div class=\"meaning-line\">deliver</div></div>");
}

#[test]
fn only_the_first_result_is_open_the_others_folded_to_their_meanings_in_short() {
    let t = term();
    let other = group("届ける", "とどける", "届ける", &[], respelled(&t.entries, "届ける", "とどける", None, None), vec![]);
    let page = doc(
        &results_html().with_languages(|| [("JMdict <b>".to_string(), "de".to_string())].into_iter().collect()),
        &result(vec![t.clone(), other], vec![kanji_entry("届", "カイ", "とど.く", &["deliver"], "KANJIDIC")], 6),
        None,
        false,
    );
    assert_eq!(1, count("<div class=\"entry\"><div class=\"header\">", &page));
    assert!(index_of(&page, "<div class=\"entry\"><div class=\"header\">") < index_of(&page, "<div class=\"entry folded\"><div class=\"header\">"));
    // The kanji too, as there are words
    has!(page, "<div class=\"entry kanji folded\" data-tabs=\"\"><div class=\"header\"><span class=\"character\" lang=\"ja\">届</span><button class=\"fold\" aria-label=\"Entry\" aria-expanded=\"false\"></button>");
    // Under each header a line per language, English without a flag, also when folded
    has!(
        page,
        "</div></div><div class=\"meanings-in-short\"><div class=\"meaning-line\">5-dan</div><div class=\"meaning-line\"><span class=\"meaning-language\">🇩🇪</span> to reach; to arrive</div></div>"
    );
    assert_eq!(3, count("class=\"meanings-in-short\"", &page));
    // A tile's result opens whole
    let tiles = doc(&results_html(), &sectioned(vec![term(), term()], 5, vec![section(0, "Japanese", -1, true, &[], &[])]), None, false);
    lacks!(tiles, "entry folded");
}

#[test]
fn heads_the_sections_of_a_search() {
    let r = sectioned(vec![term(), term()], 5, vec![ResultSection::new(0, "Japanese: ほうせ"), ResultSection::new(1, "Meaning")]);
    let page = doc(&results_html(), &r, None, false);
    let japanese = index_of(&page, "<div class=\"section\">Japanese: ほうせ</div>");
    let meaning = index_of(&page, "<div class=\"section\">Meaning</div>");
    let entries = starts(&page, "<div class=\"entry\">");
    assert!(japanese >= 0 && japanese < entries[0] as i64 && meaning >= entries[0] as i64 && meaning < entries[1] as i64);
    // As tiles: the word, its reading and first glosses, common (JPDB 2412); the whole result inside, shown once tapped
    has!(page, "<div class=\"tile common\" id=\"tile0\"><div class=\"tile-head\" onclick=\"openTile(0)\">");
    has!(page, "<div class=\"tile-reading\" lang=\"ja\">とどく</div><div class=\"tile-word\" lang=\"ja\">届く</div>");
    has!(page, "<div class=\"tile-gloss\">5-dan; to reach</div></div><div class=\"tile-full\"><div class=\"entry\">");
    lacks!(the_page(), "class=\"tile");
}

#[test]
fn completions_are_tiles_above_the_results() {
    // The result first in the terms, the completion after it, shown first as a tile
    let completion = TermGroup {
        expression: "届け物".into(),
        reading: "とどけもの".into(),
        ..term()
    };
    let r = sectioned(vec![term(), completion], 2, vec![section(1, "Starting with 届", 1, true, &[], &[]), section(0, "", 1, false, &[], &[])]);
    let page = doc(&results_html(), &r, None, false);
    let heading = index_of(&page, "<div class=\"section\">Starting with 届</div><div class=\"tiles\"><div class=\"tile common\" id=\"tile1\">");
    let tile_word = index_of(&page, "<div class=\"tile-word\" lang=\"ja\">届け物</div>");
    let entries = starts(&page, "<div class=\"entry\">");
    assert!(heading >= 0 && heading < tile_word);
    // Then the result, as usual: not a tile, without a heading of its own
    assert_eq!(2, entries.len());
    assert!(entries[0] as i64 >= tile_word && entries[0] < entries[1]);
    lacks!(page, "id=\"tile0\"");
    assert_eq!(1, count("class=\"section\"", &page));
}

#[test]
fn the_words_typed_are_tiles_too_that_take_you_to_their_entry() {
    let completion = TermGroup {
        expression: "届け物".into(),
        reading: "とどけもの".into(),
        ..term()
    };
    let r = sectioned(
        vec![term(), completion.clone()],
        2,
        vec![section(1, "届 and words starting with it", 1, true, &[0], &[]), section(0, "", 1, false, &[], &[])],
    );
    let search = PageOptions {
        tiles_search: true,
        ..Default::default()
    };
    let page = doc_with(&results_html(), &r, None, false, search);
    // Outlined, before the words it starts, with the form typed; without the result inside, which is below
    let typed = index_of(&page, "<div class=\"tile common typed\"><div class=\"tile-head\" onclick=\"jumpTo(0)\">");
    let completed = index_of(&page, "<div class=\"tile common\" id=\"tile1\"><div class=\"tile-head\" onclick=\"hiroi({type: 'searchTile', index: 1})\">");
    assert!(typed >= 0 && typed < completed);
    has!(page, "<div class=\"tile-gloss\">« negative « -た · 5-dan; to reach</div></div></div>");
    // The words it starts don't have their result in the page, which their tap searches
    assert_eq!(1, count("<div class=\"entry\">", &page));
    lacks!(page, "tile-full\"><div");
    has!(page, "function jumpTo(i)");
    has!(page, ".tile.typed .tile-head { box-shadow: inset 0 0 0 1.5px #0055AA; }");
    // Elsewhere a tile opens in place, its result inside
    let opening = doc(&results_html(), &r, None, false);
    has!(opening, "onclick=\"openTile(1)\"");
    has!(opening, "<div class=\"tile-full\"><div class=\"entry\">");

    // More than five: four, then one for the rest, which takes you to the first of them
    let mut words: Vec<TermGroup> = (0..7)
        .map(|i| TermGroup {
            expression: format!("届{i}"),
            ..term()
        })
        .collect();
    words.push(completion);
    let many = sectioned(words, 2, vec![section(7, "届", 1, true, &[0, 1, 2, 3, 4, 5, 6], &[]), section(0, "", 7, false, &[], &[])]);
    let many_page = doc_with(
        &results_html(),
        &many,
        None,
        false,
        PageOptions {
            tiles_search: true,
            ..Default::default()
        },
    );
    let jumps: Vec<usize> = Regex::new(r#"onclick="jumpTo\((\d)\)"><div"#).unwrap().captures_iter(&many_page).map(|c| c[1].parse().unwrap()).collect();
    assert_eq!(vec![0, 1, 2, 3], jumps);
    has!(many_page, "<div class=\"tile typed more\"><div class=\"tile-head\" onclick=\"jumpTo(4)\">+3 more ↓</div></div>");
}

#[test]
fn a_tile_shows_the_gloss_that_was_searched_for_first() {
    let r = sectioned(vec![term()], 6, vec![section(0, "Meaning", -1, true, &[], &["arrive"])]);
    let page = doc(&results_html(), &r, None, false);
    has!(page, "<div class=\"tile-gloss\">to arrive; 5-dan</div>");
}

#[test]
fn a_word_found_by_meaning_folds_the_rest_of_its_entry() {
    // Found by JMdict's "to arrive"; Jitendex's definition is the rest of the word's entry
    let t = term();
    let found = TermGroup {
        entries: t.entries[1..].to_vec(),
        more: t.entries[..1].to_vec(),
        ..t.clone()
    };
    let r = sectioned(vec![found], 6, vec![section(0, "Meaning", -1, true, &[], &["arrive"])]);
    let page = doc(&results_html(), &r, None, false);
    let matching = index_of(&page, "to reach");
    let toggle = index_of(
        &page,
        concat!(
            "<button class=\"more-toggle\" aria-expanded=\"false\" aria-controls=\"more0\" onclick=\"toggleMore(this)\">",
            "Full entry: 1 more definition · Jitendex</button><ol class=\"definitions more\" id=\"more0\" start=\"2\" hidden>"
        ),
    );
    let rest = index_of(&page, "5-dan</span>");
    assert!(matching >= 0 && matching < toggle && toggle < rest);
    // Inside the result, which closes after it; its conjugations and words with it are under its tags, above
    assert!(index_of_from(&page, "</ol></div>", rest) > rest);
    let panels = index_of(&page, "<div class=\"entry-panel conjugations\" id=\"conjugations0\" hidden>");
    assert!(panels >= 0 && panels < index_of(&page, "<div class=\"entry-panel words-with\" id=\"words0\"") && panels < index_of(&page, "<ol class=\"definitions\""));
    // The tile's gloss is from what was found
    has!(page, "<div class=\"tile-gloss\">to arrive; to reach</div>");
    // Its styles are on the page
    has!(page, "data-dictionary=\"Jitendex\"");
    lacks!(the_page(), "more-toggle\"");
}

#[test]
fn explains_the_inflections_on_a_tap() {
    let html = the_page();
    has!(html, "<div class=\"inflections\">« <span class=\"inflection\" role=\"button\"");
    has!(html, "onclick=\"inflection(this, 'inflection0-1')\">-た</span></div>");
    // Yomitan's description, hidden until the step is tapped
    has!(html, "<div class=\"inflection-info\" id=\"inflection0-0\" hidden><div class=\"inflection-name\">negative</div><div class=\"inflection-text\">1. Negative form of verbs.");
    let unknown = doc(
        &results_html(),
        &result(
            vec![TermGroup {
                inflections: strings(&["no such step"]),
                ..term()
            }],
            vec![],
            6,
        ),
        None,
        false,
    );
    has!(unknown, "<div class=\"inflections\">« no such step</div>");
}

#[test]
fn a_result_has_the_words_with_its_word_in_them() {
    let t = term();
    // 語 on the tags' right opens a hidden panel under them, which asks for them when opened
    let page = the_page();
    has!(
        page,
        format!(
            "<div class=\"entry-tools\"><button class=\"entry-tool panel-toggle words-tool\" lang=\"ja\" aria-label=\"Words with {0}\" title=\"Words with {0}\" aria-expanded=\"false\" aria-controls=\"words0\" onclick=\"entryPanel(this)\">語</button>",
            t.expression
        )
    );
    has!(
        page,
        format!(
            "<div class=\"entry-panel words-with\" id=\"words0\" data-word=\"{0}\" hidden><div class=\"words-with-head\"><span class=\"kanji-label\">Words with</span> <span lang=\"ja\">{0}</span></div><div class=\"words-with-body\">…</div></div>",
            t.expression
        )
    );
    assert!(index_of(&page, "id=\"words0\"") < index_of(&page, "<ol class=\"definitions\""));
    let results = results_html();
    let words = results.words_with(
        "勉強",
        &WordsWith {
            starting: vec![Headword::new("勉強会", "べんきょうかい"), Headword::new("勉強家", "べんきょうか")],
            ending: vec![],
            inside: vec![Headword::new("不勉強者", "ふべんきょうしゃ")],
        },
        1,
    );
    // A line each, words to look up; past the limit, "All ›" for the wildcard search; none without words
    assert_eq!(
        concat!(
            "<div class=\"words-with-line\" lang=\"ja\"><span class=\"kanji-label\">勉強…</span> <span class=\"word-with\" data-query=\"勉強会\">勉強会</span> ",
            "<span class=\"words-with-all\" role=\"button\" lang=\"en\" data-wildcard=\"勉強*\">All ›</span></div>",
            "<div class=\"words-with-line\" lang=\"ja\"><span class=\"kanji-label\">…勉強…</span> <span class=\"word-with\" data-query=\"不勉強者\">不勉強者</span> </div>"
        ),
        words
    );
    assert_eq!("<div class=\"words-with-line\">No other words have it.</div>", results.words_with("勉強", &WordsWith::default(), 1));
    // None for one kana
    let kana = doc(
        &results,
        &result(
            vec![TermGroup {
                expression: "の".into(),
                reading: "の".into(),
                ..term()
            }],
            vec![],
            1,
        ),
        None,
        false,
    );
    lacks!(kana, "words-with\" id=");
    lacks!(kana, "aria-controls=\"words0\"");
}

fn todoku_kanji() -> Vec<KanjiEntry> {
    vec![kanji_entry("届", "カイ", "とど.く", &["deliver"], "KANJIDIC")]
}

fn with_kanji(kanji: Vec<KanjiEntry>) -> TermGroup {
    TermGroup { kanji, ..term() }
}

#[test]
fn a_kanjis_card_has_your_words_with_it() {
    let words: Vec<(String, i32)> = (1..=14).map(|i| (format!("届{i}"), argb(0xFF28C85A))).collect();
    let deck = words.clone();
    let html = results_html().with_deck_words(move |k| if k == "届" { deck.clone() } else { Vec::new() });
    let page = doc(&html, &result(vec![with_kanji(todoku_kanji())], vec![], 6), None, false);
    // Each a word to look up, in its marks' colour; past 12, folded
    has!(
        page,
        concat!(
            "<div class=\"kanji-deck\"><span class=\"kanji-label\">In your deck</span> 14 ",
            "<span class=\"deck-word\" lang=\"ja\" data-query=\"届1\" style=\"border-bottom-color: #28C85A\">届1</span> "
        )
    );
    has!(page, "<details class=\"used-in-more\"><summary>+2</summary><span class=\"deck-word\" lang=\"ja\" data-query=\"届13\"");
    // A kanji result's too (the 漢字 tab, a kanji written by hand)
    let first = words[..1].to_vec();
    let html = results_html().with_deck_words(move |_| first.clone());
    let kanji = doc(&html, &result(vec![], todoku_kanji(), 1), None, false);
    has!(kanji, "data-query=\"届1\"");
    // Nothing without words
    lacks!(the_page(), "kanji-deck\">");
}

#[test]
fn a_kanjis_card_asks_for_more_words_with_it() {
    // Without words of its kanji dictionary's, they're the card's words
    let row = |label: &str| format!("<div class=\"kanji-more-words\" lang=\"ja\" data-character=\"届\"><span class=\"kanji-label\">{label}</span> <span class=\"more-words-body\"></span></div>");
    has!(doc(&results_html(), &result(vec![with_kanji(todoku_kanji())], vec![], 6), None, false), row("Words"));
    has!(doc(&results_html(), &result(vec![], todoku_kanji(), 1), None, false), row("Words"));
    // The first 12, those in your deck in its colour, then a button for the next
    let html = results_html().with_deck_words(|_| vec![("届2".to_string(), argb(0xFF28C85A))]);
    let words: Vec<String> = (1..=130).map(|i| format!("届{i}")).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let first = html.more_words("届", &words, 0);
    assert!(first.starts_with("<span class=\"kanji-word\" data-query=\"届1\">届1</span>、<span class=\"kanji-word in-deck\" style=\"border-bottom-color: #28C85A\" data-query=\"届2\">届2</span>、"));
    assert!(first.ends_with(">届12</span> <button class=\"more-words-next\" aria-label=\"118 more words\" data-from=\"12\">+118</button>"));
    // 100 more, then the rest
    let next = html.more_words("届", &words, 12);
    assert!(next.starts_with("、<span class=\"kanji-word\" data-query=\"届13\">"));
    assert!(next.ends_with(">届112</span> <button class=\"more-words-next\" aria-label=\"18 more words\" data-from=\"112\">+18</button>"));
    assert!(html.more_words("届", &words, 112).ends_with(">届130</span>"));
    assert_eq!("", html.more_words("届", &words, 130));
    assert_eq!("", html.more_words("届", &[], 0));
}

#[test]
fn a_kanjis_card_says_where_the_kanji_page_has_it() {
    // 届 is N2 and Kanken 5; with the rule it's coloured by, in its colour
    let html = results_html().with_kanji_rule(|k| (k == "届").then(|| ("Mature".to_string(), argb(0xFF28C85A))));
    let page = doc(&html, &result(vec![with_kanji(todoku_kanji())], vec![], 6), None, false);
    has!(page, "<div class=\"kanji-place\"><span class=\"kanji-label\">Kanji page</span> N2 · Kanken 5 · <span style=\"color: #28C85A\">●</span> Mature</div>");
    // Its level alone without marks, in a kanji result too
    let plain = doc(&results_html(), &result(vec![], todoku_kanji(), 1), None, false);
    has!(plain, "<span class=\"kanji-label\">Kanji page</span> N2 · Kanken 5</div>");
    // A kanji no list has is in "Others in your deck" only if your words have it
    let rare = vec![kanji_entry("龘", "", "", &["dragons"], "KANJIDIC")];
    let html = results_html().with_deck_words(|_| vec![("龘龘".to_string(), argb(0xFF28C85A))]);
    let yours = doc(&html, &result(vec![], rare.clone(), 1), None, false);
    has!(yours, format!("Kanji page</span> {}</div>", kanji_levels::DECK));
    let not_yours = doc(&results_html(), &result(vec![], rare, 1), None, false);
    lacks!(not_yours, "kanji-place\">");
}

#[test]
fn folds_the_kanji_of_the_word() {
    let kanji = KanjiEntry {
        stats: r#"{"strokes":"8","grade":"6","skip":"3-3-5"}"#.into(),
        ..kanji_entry("届", "カイ", "とど.く", &["deliver", "reach"], "KANJIDIC")
    };
    let page = doc(&results_html(), &result(vec![with_kanji(vec![kanji])], vec![], 6), None, false);
    // The kanji in the headword opens its card, right under the tags, and closes it again
    let link = index_of(
        &page,
        concat!(
            "<ruby><span class=\"kanji-link\" role=\"button\" tabindex=\"0\" aria-expanded=\"false\" aria-controls=\"kanji0-0\" ",
            "onclick=\"toggleKanji(this, event)\">届</span><rt>とど</rt></ruby>く"
        ),
    );
    assert!(link >= 0 && link < index_of(&page, "<div class=\"actions\">"));
    lacks!(page, "kanji-toggle");
    let cards = index_of(&page, "<div class=\"kanji-breakdown\" id=\"kanji0\"><div class=\"kanji-card\" id=\"kanji0-0\" hidden>");
    assert!(cards >= index_of(&page, ">NHK<") && cards < index_of(&page, "<ol class=\"definitions\""));
    has!(page, "<span class=\"label\">KANJIDIC</span></span> deliver, reach");
    has!(page, "<span class=\"kanji-label\">On</span> カイ · <span class=\"kanji-label\">Kun</span> とど.く");
    has!(page, "<div class=\"kanji-numbers\">8 strokes · grade 6</div>");
    let html = the_page();
    lacks!(html, "kanji-breakdown\"");
    lacks!(html, "class=\"kanji-link\"");
}

#[test]
fn combines_the_kanji_dictionaries_in_a_kanjis_card() {
    let kanji = vec![
        KanjiEntry {
            stats: r#"{"strokes": "13"}"#.into(),
            ..kanji_entry("損", "ソン", "そこ.なう -そこ.なう そこ.ねる", &["damage", "loss"], "KANJIDIC")
        },
        KanjiEntry {
            stats: r#"{"漢字検定": "6", "strokes": "13"}"#.into(),
            ..kanji_entry("損", "", "そん(68%) そこ(29%) ぞん(1%) ぞこ", &["損ねる", "損傷", "", "漢字分解:", "扌 員"], "JPDB Kanji")
        },
    ];
    let word = TermGroup {
        expression: "損なう".into(),
        ..with_kanji(kanji.clone())
    };
    let r = result(vec![word], vec![], 3);
    let page = doc(&results_html(), &r, None, false);
    let card = before(after(&page, "<div class=\"kanji-character\" lang=\"ja\">損</div>"), "</div></div></div>");
    // The meanings of the dictionary that has some, by its name; the readings once, with their share of words
    has!(card, "<span class=\"label\">KANJIDIC</span></span> damage, loss</div>");
    lacks!(card, ">JPDB Kanji<");
    has!(
        card,
        concat!(
            "<span class=\"kanji-label\">On</span> ソン <span class=\"kanji-share\">68%</span> · ",
            "<span class=\"kanji-label\">Kun</span> そこ.なう・そこ.ねる <span class=\"kanji-share\">29%</span></div>"
        )
    );
    has!(card, "<span class=\"kanji-label\">Also in words</span> ぞん <span class=\"kanji-share\">1%</span></div>");
    // The numbers once, the words, each looked up whole when tapped, and the parts as a note, Hiroi knowing none
    has!(card, "<div class=\"kanji-numbers\">13 strokes · Kanken 6</div>");
    has!(
        card,
        concat!(
            "<span class=\"kanji-label\">Words</span> <span class=\"kanji-word\" data-query=\"損ねる\">損ねる</span>、",
            "<span class=\"kanji-word\" data-query=\"損傷\">損傷</span></div>"
        )
    );
    has!(card, "<span class=\"kanji-label\">漢字分解</span> 扌 員");
    // The commonest first
    let common = doc(&results_html().with_commonest_first(|w| w.iter().rev().cloned().collect()), &r, None, false);
    has!(
        common,
        concat!(
            "<span class=\"kanji-label\">Words</span> <span class=\"kanji-word\" data-query=\"損傷\">損傷</span>、",
            "<span class=\"kanji-word\" data-query=\"損ねる\">損ねる</span></div>"
        )
    );

    // Those in your deck underlined in their marks' colour, as in "In your deck"
    let yours = doc(
        &results_html().with_deck_words(|k| if k == "損" { vec![("損傷".to_string(), argb(0xFF28C85A))] } else { Vec::new() }),
        &r,
        None,
        false,
    );
    has!(
        yours,
        concat!(
            "<span class=\"kanji-word\" data-query=\"損ねる\">損ねる</span>、",
            "<span class=\"kanji-word in-deck\" style=\"border-bottom-color: #28C85A\" data-query=\"損傷\">損傷</span></div>"
        )
    );
    // A kanji result (the kanji page, a kanji written by hand) once, as the card, then each dictionary on its own
    let page = doc(&results_html().with_deck_words(|_| vec![("損傷".to_string(), argb(0xFF28C85A))]), &result(vec![], kanji.clone(), 1), None, false);
    assert_eq!(1, count("<div class=\"entry kanji\"", &page));
    let summary = before(after(&page, "<div class=\"kanji-summary\">"), "<div class=\"kanji-dictionaries\">");
    has!(summary, "<span class=\"label\">KANJIDIC</span></span> damage, loss</div>");
    has!(summary, "<span class=\"kanji-label\">On</span> ソン <span class=\"kanji-share\">68%</span>");
    has!(summary, "<span class=\"kanji-word in-deck\" style=\"border-bottom-color: #28C85A\" data-query=\"損傷\">損傷</span></div>");
    has!(summary, "<span class=\"kanji-label\">漢字分解</span> 扌 員");
    lacks!(page, "<ol class=\"definitions\">");
    let dictionaries = after(&page, "<div class=\"kanji-dictionaries\">");
    assert_eq!(2, count("<div class=\"kanji-each\">", dictionaries));
    let kanjidic = index_of(dictionaries, ">KANJIDIC</span></span> damage, loss</div>");
    assert!(kanjidic >= 0 && kanjidic < index_of(dictionaries, ">JPDB Kanji</span></span></div>"));
    has!(dictionaries, "<span class=\"kanji-label\">Readings</span> そん <span class=\"kanji-share\">68%</span>");
    // One dictionary: just the card
    let one = doc(&results_html(), &result(vec![], kanji[..1].to_vec(), 1), None, false);
    has!(one, "kanji-summary\">");
    lacks!(one, "kanji-dictionaries\">");

    // With each kanji dictionary on its own: both by name, JPDB's readings as readings in words, not kun
    let each = doc(&results_html().with_kanji_by_dictionary(|| true), &r, None, false);
    let cards = before(after(&each, "<div class=\"kanji-character\" lang=\"ja\">損</div>"), "</div></div></div></div>");
    let kanjidic = index_of(cards, ">KANJIDIC</span></span> damage, loss</div>");
    assert!(kanjidic >= 0 && kanjidic < index_of(cards, ">JPDB Kanji</span></span></div>"));
    has!(cards, "<span class=\"kanji-label\">On</span> ソン · <span class=\"kanji-label\">Kun</span> そこ.なう、-そこ.なう、そこ.ねる</div>");
    has!(cards, "<span class=\"kanji-label\">Readings</span> そん <span class=\"kanji-share\">68%</span>、そこ <span class=\"kanji-share\">29%</span>、");
    lacks!(cards, "Also in words");
}

fn tabs(by_dictionary: &[(&str, &str)], order: &[&str], kanji: bool) -> Tabs {
    Tabs {
        by_dictionary: styles(by_dictionary),
        order: strings(order),
        kanji,
    }
}

fn tabbed(r: &LookupResult, tabs: Tabs, tab_picker: bool) -> String {
    doc_with(
        &results_html(),
        r,
        None,
        false,
        PageOptions {
            tabs: Some(tabs),
            tab_picker,
            ..Default::default()
        },
    )
}

#[test]
fn shows_tabs_of_dictionaries_and_kanji() {
    let other = group("届け", "とどけ", "届け", &[], vec![entry("届け", "とどけ", "", "", 0, r#"["届けること"]"#, 0, "", "大辞林", 3)], vec![]);
    let page = tabbed(
        &result(vec![with_kanji(todoku_kanji()), other], vec![], 6),
        tabs(&[("Jitendex", "EN"), ("JMdict <b>", "EN"), ("大辞林", "国語")], &["EN", "国語"], true),
        false,
    );
    // All first, each with how many results it has; 漢字 how many kanji
    let bar = before(after(&page, "<div class=\"tabs\" id=\"tabs\""), "</div>");
    has!(bar, "data-tab=\"\" onclick=\"selectTab(this)\">All <span class=\"count\">2</span>");
    // A language's tab as its flag
    let en = "data-tab=\"EN\" onclick=\"selectTab(this)\"><span class=\"flag\" role=\"img\" aria-label=\"English\">🇺🇸</span> <span class=\"count\">1</span>";
    let ja = "data-tab=\"国語\" onclick=\"selectTab(this)\"><span class=\"flag\" role=\"img\" aria-label=\"Japanese\">🇯🇵</span> <span class=\"count\">1</span>";
    has!(bar, en);
    has!(bar, ja);
    has!(bar, ">漢字 <span class=\"count\">1</span>");
    assert!(index_of(bar, en) < index_of(bar, ja) && index_of(bar, ja) < index_of(bar, ">漢字 "));
    // Each result says its tabs, each definition its dictionary's
    has!(page, "<div class=\"entry\" data-tabs=\"EN 漢字\">");
    has!(page, "<div class=\"entry folded\" data-tabs=\"国語\">");
    has!(page, "<li data-tab=\"国語\">");
    has!(page, "<li data-tab=\"EN\">");
}

#[test]
fn leaves_out_empty_tabs_and_shows_none_for_one() {
    let r = result(vec![term()], vec![], 6);
    let page = tabbed(&r, tabs(&[("Jitendex", "EN"), ("JMdict <b>", "EN"), ("大辞林", "国語")], &["EN", "国語"], false), false);
    let bar = before(after(&page, "<div class=\"tabs\" id=\"tabs\""), "</div>");
    has!(bar, ">All <span class=\"count\">1</span>");
    has!(bar, "data-tab=\"EN\"");
    has!(bar, ">🇺🇸</span> <span class=\"count\">1</span>");
    assert!(!(bar.contains("国語") || bar.contains("🇯🇵") || bar.contains("disabled")), "{bar}");
    // Only All has results: no bar
    let none = tabbed(&r, tabs(&[("大辞林", "国語"), ("明鏡", "国語2")], &["国語", "国語2"], false), false);
    lacks!(after(&none, "<body>"), "id=\"tabs\"");
    // One tab is no choice: no bar, nothing marked
    let one = tabbed(&r, tabs(&[("Jitendex", "EN")], &["EN"], false), false);
    let body = after(&one, "<body>");
    assert!(!(body.contains("id=\"tabs\"") || body.contains("data-tab")));
}

#[test]
fn hides_the_tabs_chosen_from_outside_the_page() {
    let t = tabs(&[("Jitendex", "EN"), ("大辞林", "国語")], &["EN", "国語"], false);
    let other = TermGroup {
        entries: vec![entry("届け", "とどけ", "", "", 0, r#"["届けること"]"#, 0, "", "大辞林", 3)],
        ..term()
    };
    let r = result(vec![term(), other], vec![], 6);
    let page = tabbed(&r, t.clone(), true);
    // The bar is there for the tabs' script, hidden, which sends its tabs and their counts
    has!(page, "<div class=\"tabs picked\" id=\"tabs\"");
    has!(page, ".tabs.picked { display: none; }");
    has!(page, "hiroi({type: 'tabs', selected: tab");
    let plain = tabbed(&r, t, false);
    has!(plain, "<div class=\"tabs\" id=\"tabs\"");
}

#[test]
fn a_kanji_opened_from_the_word_in_short_is_at_the_top() {
    // Its card's top at the results' top, not just into view, and kept there while the sheet and the page settle:
    // two seconds from the view's last change of size, not from the tap, and no longer once another card's opened
    let open = after(&SCRIPT, "function openKanji(").split("function toTop(").next().unwrap();
    has!(open, "toTop(c);");
    lacks!(open, "block: 'nearest'");
    let to_top = after(&SCRIPT, "function toTop(el) {");
    has!(to_top, "el.getBoundingClientRect().top + window.scrollY");
    has!(to_top, "requestAnimationFrame(again)");
    has!(to_top, "'touchstart'");
    has!(to_top, "if (window.innerHeight !== h) { h = window.innerHeight; until = now + 2000; }");
    has!(to_top, "toTop.el !== el || !el.isConnected");
}

#[test]
fn shows_what_kanji_are_built_from_and_with() {
    let mut text = String::from("働\t⿰亻動\t1\n動\t⿰重力\t1\n");
    for i in 1..=30u32 {
        text.push_str(&format!("{}\t⿰動木\t2\n", char::from_u32(0x4E00 + i).unwrap()));
    }
    let parts: &'static KanjiParts = Box::leak(Box::new(KanjiParts::new(&text)));
    let word = TermGroup {
        expression: "動く".into(),
        ..with_kanji(vec![kanji_entry("動", "ドウ", "うご.く", &["move"], "KANJIDIC")])
    };
    let html = results_html().with_kanji_parts(move || Some(parts));
    let page = doc(&html, &result(vec![word], vec![kanji_entry("働", "ドウ", "はたら.く", &["work"], "KANJIDIC")], 6), None, false);
    // Each part a link to its kanji, a form as the kanji it's of
    has!(page, "<span class=\"kanji-label\">Parts</span> <span class=\"link\" data-kanji=\"重\">重</span> + <span class=\"link\" data-kanji=\"力\">力</span>");
    has!(page, "<span class=\"link\" data-kanji=\"人\">亻(人)</span> + <span class=\"link\" data-kanji=\"動\">動</span>");
    // The kanji built with it, the commonest first, the rest folded
    let used_in = after(&page, "<span class=\"kanji-label\">Used in</span> ");
    assert!(used_in.starts_with("<span class=\"link\" data-kanji=\"働\">働</span> "), "{used_in}");
    has!(used_in, "<details class=\"used-in-more\"><summary>+7</summary>");

    // A kanji that's a part of its own (子): the kanji built with it, and not a dictionary's parts, its strokes
    let ko = TermGroup {
        expression: "子".into(),
        ..with_kanji(vec![kanji_entry("子", "", "こ(80%) し(15%) す(3%)", &["子供", "", "漢字分解:", "乛 亅 一"], "JPDB Kanji")])
    };
    let basic_parts: &'static KanjiParts = Box::leak(Box::new(KanjiParts::new("字\t⿱宀子\t1\n")));
    let basic = doc(&results_html().with_kanji_parts(move || Some(basic_parts)), &result(vec![ko], vec![], 1), None, false);
    has!(basic, "<span class=\"kanji-label\">Used in</span> <span class=\"link\" data-kanji=\"字\">字</span>");
    lacks!(basic, "漢字分解");
}

#[test]
fn shows_a_kanjis_strokes_and_tree_when_asked() {
    let strokes: &'static KanjiStrokes = Box::leak(Box::new(KanjiStrokes::new("働\t働:1-3(亻=人:1-2,力:3)\tM1,1|M2,2|M3,3\t5,5 6,6 7,7\n人\t人:1-2\tM1,1|M2,2\t \n".as_bytes().to_vec())));
    let html = results_html().with_kanji_strokes(move || Some(strokes));
    let word = TermGroup {
        expression: "働く".into(),
        ..with_kanji(vec![kanji_entry("働", "ドウ", "はたら.く", &["work"], "KANJIDIC")])
    };
    let page = doc(&html, &result(vec![word], todoku_kanji(), 6), None, false);
    // An open row, the word's kanji's, with a pencil hidden until the strokes say it can be practised; none for a
    // kanji whose strokes aren't known
    has!(
        page,
        "<div class=\"kanji-strokes\" data-character=\"働\"><div class=\"strokes-head\"><span class=\"kanji-label\">Strokes</span> 3 <button class=\"strokes-practise\" aria-label=\"Practise writing 働\" onclick=\"practiseKanji(this, event)\" hidden><svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M3 17h3l9-9a2.1 2.1 0 0 0-3-3l-9 9v3zM10.5 6.5l3 3M12 21c2.5 0 3-2 5-2s2 2 4 2\"/></svg></button></div><div class=\"strokes-body\"></div></div>"
    );
    lacks!(page, "kanji-strokes\" data-character=\"届\"");
    // A kanji's own result: open too
    let own = doc(&html, &result(vec![], vec![kanji_entry("働", "ドウ", "はたら.く", &["work"], "KANJIDIC")], 1), None, false);
    has!(own, "<div class=\"kanji-strokes\" data-character=\"働\"><div class=\"strokes-head\">");

    // Opened: the strokes drawn one after another, the tree with parts to tap, and what tapping does
    let opened = html.kanji_strokes("働").unwrap();
    assert!(opened.starts_with("<svg class=\"stroke-order play\" data-character=\"働\" viewBox=\"0 0 109 109\" role=\"img\" aria-label=\"働, 3 strokes\">"), "{opened}");
    has!(opened, "<path class=\"stroke\" pathLength=\"1\" style=\"animation-delay: 1.00s\" d=\"M3,3\"/>");
    has!(opened, "<g class=\"tree-node\" role=\"button\" data-strokes=\"1 2\" data-kanji=\"人\">");
    assert!(opened.ends_with("<div class=\"strokes-hint\">Tap a part to see its strokes, again to look it up; tap the strokes to draw them again.</div>"), "{opened}");
    // A kanji without parts has no tree; one without strokes, nothing
    lacks!(html.kanji_strokes("人").unwrap(), "kanji-tree");
    assert_eq!(None, html.kanji_strokes("届"));
}

fn one_page(term: TermGroup) -> String {
    doc(&results_html(), &result(vec![term], vec![], 2), None, false)
}

fn respelled(entries: &[TermEntry], expression: &str, reading: &str, rules: Option<&str>, definition_tags: Option<&str>) -> Vec<TermEntry> {
    entries
        .iter()
        .map(|e| TermEntry {
            expression: expression.into(),
            reading: reading.into(),
            rules: rules.map_or_else(|| e.rules.clone(), str::to_string),
            definition_tags: definition_tags.map_or_else(|| e.definition_tags.clone(), str::to_string),
            ..e.clone()
        })
        .collect()
}

#[test]
fn the_kind_tag_opens_the_conjugations_with_the_form_looked_up_in_bold() {
    let html = the_page();
    // The kind of word, first in the tags, opens them
    has!(
        html,
        concat!(
            "<div class=\"tags\"><span class=\"tag kind panel-toggle\" role=\"button\" tabindex=\"0\" title=\"Conjugations\" aria-expanded=\"false\" ",
            "aria-controls=\"conjugations0\" onclick=\"entryPanel(this)\"><span class=\"label\">godan verb</span></span>"
        )
    );
    // Which form was looked up, and the verb's transitive partner, to look up
    has!(
        html,
        concat!(
            "<div class=\"entry-panel conjugations\" id=\"conjugations0\" hidden><div class=\"conjugation-found\"><span class=\"kanji-label\">Looked up</span> ",
            "<span class=\"form-looked-up\">Past, negative</span></div><div class=\"verb-pair\">Intransitive (no object) · transitive: ",
            "<span class=\"pair-word\" lang=\"ja\" role=\"link\" tabindex=\"0\" data-query=\"届ける\">届ける</span> <span class=\"guessed\">(guessed)</span></div><table class=\"conjugation-table\" data-kind=\"godan verb\">"
        )
    );
    // A form's name says what it's for when tapped
    has!(html, "<span class=\"form-name\" role=\"button\" tabindex=\"0\" aria-expanded=\"false\" onclick=\"formInfo(this)\">Potential</span>");
    has!(html, "<tr class=\"form-info\" hidden><td colspan=\"3\">&quot;Can&quot;: 食べられる");
    // The more forms folded, closed if the form looked up isn't among them
    // ...each group of what they're made from folded too, with how many and its first endings
    assert!(Regex::new(concat!(
        r#"<details class="conjugation-more"><summary>More forms <span class="form-count">\d+</span></summary>"#,
        r#"<details class="form-group"><summary>て-form <span class="form-count">\d+</span> <span class="form-endings" lang="ja">ている・てる・てしまう…</span></summary>"#,
        r#"<table class="conjugation-table"><tr><th><span class="form-name""#
    ))
    .unwrap()
    .is_match(&html));
    has!(html, "<details class=\"form-group\"><summary>Negative <span class=\"form-count\">");
    has!(html, "<div class=\"plain\">届いている</div>");
    has!(html, "<div class=\"plain\">届いた</div>");
    has!(html, "<div class=\"polite\">届きませんでした</div>");
    has!(html, "<div class=\"plain\"><b class=\"looked-up\">届かなかった</b></div>");
    // Looked up as it's written: nothing in bold; a noun: no conjugations
    let plain = one_page(TermGroup {
        source: "届く".into(),
        inflections: vec![],
        ..term()
    });
    assert!(plain.contains("class=\"conjugation-table\"") && !plain.contains("looked-up\">") && !plain.contains("<span class=\"form-looked-up\">"));
    // Looked up as one of the more forms: they're open
    let progressive = one_page(TermGroup {
        source: "届いている".into(),
        transformed: "届いている".into(),
        inflections: strings(&["-て", "-いる"]),
        ..term()
    });
    has!(progressive, "<span class=\"form-looked-up\">Progressive (ている)</span>");
    has!(progressive, "<details class=\"conjugation-more\" open>");
    // ...and its group, but not the others
    has!(progressive, "<details class=\"form-group\" open><summary>て-form ");
    has!(progressive, "<details class=\"form-group\"><summary>ます-stem ");
    // A form of one in the tables: that one, with the rest of the steps
    let chatta = one_page(TermGroup {
        source: "届いちゃった".into(),
        transformed: "届いちゃった".into(),
        inflections: strings(&["-ちゃう", "-た"]),
        ..term()
    });
    has!(chatta, "<span class=\"form-looked-up\">Completed (てしまう) + -た</span>");
    has!(chatta, "<b class=\"looked-up\">届いちゃう</b>");
    let made = one_page(TermGroup {
        source: "届かせられなかった".into(),
        transformed: "届かせられなかった".into(),
        inflections: strings(&["causative", "potential or passive", "negative", "-た"]),
        ..term()
    });
    has!(made, "<span class=\"form-looked-up\">Causative-passive, negative + -た</span>");
    let t = term();
    let noun = one_page(TermGroup {
        expression: "猫".into(),
        reading: "ねこ".into(),
        source: "猫".into(),
        inflections: vec![],
        entries: respelled(&t.entries, "猫", "ねこ", Some(""), None),
        ..t.clone()
    });
    lacks!(noun, "conjugations\"");
    lacks!(noun, "tag kind");
    // The regular honorific and humble forms are a guess (届く, a pair's intransitive verb, has none)
    let matsu = one_page(TermGroup {
        expression: "待つ".into(),
        reading: "まつ".into(),
        source: "待つ".into(),
        inflections: vec![],
        entries: respelled(&t.entries, "待つ", "まつ", None, None),
        ..t.clone()
    });
    has!(matsu, "onclick=\"formInfo(this)\">Honorific</span> <span class=\"guessed\">(guessed)</span></th><td lang=\"ja\"><div class=\"plain\">お待ちになる</div>");
    lacks!(html, "formInfo(this)\">Honorific");
    // A な-adjective has them too, and a word with two kinds says both
    let shizuka = one_page(TermGroup {
        expression: "静か".into(),
        reading: "しずか".into(),
        source: "静か".into(),
        inflections: vec![],
        entries: respelled(&t.entries, "静か", "しずか", Some(""), Some("adj-na n vs")),
        ..t
    });
    has!(shizuka, "<span class=\"label\">な-adjective · する verb</span>");
}

#[test]
fn another_spelling_of_the_word_shows_the_form_looked_up_as_its_tables_have_it() {
    let t = term();
    let spelling = |expression: &str, reading: &str, source: &str, inflections: &[&str]| {
        one_page(TermGroup {
            expression: expression.into(),
            reading: reading.into(),
            source: source.into(),
            transformed: source.into(),
            inflections: strings(inflections),
            entries: respelled(&t.entries, expression, reading, None, None),
            ..t.clone()
        })
    };
    // 足が付く, the other spelling of 足がつく, which 足がついた found; and the other way round
    let tsuku = spelling("足が付く", "あしがつく", "足がついた", &["-た"]);
    has!(tsuku, "<span class=\"form-looked-up\">Past</span>");
    has!(tsuku, "<b class=\"looked-up\">足が付いた</b>");
    let kana = spelling("足がつく", "あしがつく", "足が付かなかった", &["negative", "-た"]);
    has!(kana, "<span class=\"form-looked-up\">Past, negative</span>");
    // 観る, the other spelling of 見る, which 見ません found
    let miru = one_page(TermGroup {
        expression: "観る".into(),
        reading: "みる".into(),
        source: "見ません".into(),
        transformed: "見ません".into(),
        inflections: strings(&["-ます", "negative"]),
        entries: respelled(&t.entries, "観る", "みる", Some("v1"), None),
        ..t.clone()
    });
    has!(miru, "<span class=\"form-looked-up\">Present, polite negative</span>");
    has!(miru, "<b class=\"looked-up\">観ません</b>");
}

#[allow(clippy::too_many_arguments)]
fn example_of(source: &str, sentence: &str, word: std::ops::Range<usize>, furigana: &str, translation: &str, audio: Option<&str>, image: Option<&str>, credit: &str, media: &str) -> Example {
    Example {
        source: source.into(),
        sentence: sentence.into(),
        word: Some(word),
        furigana: furigana.into(),
        translation: translation.into(),
        audio: audio.map(str::to_string),
        image: image.map(str::to_string),
        credit: credit.into(),
        media: media.into(),
    }
}

#[test]
fn shows_immersion_kits_example_and_the_others_one_by_one() {
    // 例 on each result's tags, if there are example sources, out of sight until they're asked for once it's on screen, with an empty panel under the tags
    let html = results_html().with_example_sources(|| strings(&["tatoeba", "immersion-kit"]));
    let page = doc(&html, &result(vec![term()], vec![], 6), None, false);
    has!(page, "<button class=\"entry-tool panel-toggle examples-tool pending\" lang=\"ja\" aria-label=\"Examples\" title=\"Examples\" aria-expanded=\"false\" aria-controls=\"examples0\" onclick=\"entryPanel(this)\">例</button></div>");
    has!(page, "<div class=\"entry-panel examples\" id=\"examples0\" data-word=\"届く\" data-reading=\"とどく\" hidden></div>");
    assert!(index_of(&page, "id=\"examples0\"") < index_of(&page, "<ol class=\"definitions\""));
    let none = doc(&results_html(), &result(vec![term()], vec![], 6), None, false);
    lacks!(none, "examples\" id=");
    lacks!(none, "aria-controls=\"examples0\"");

    // Kotlin's 3..4 is the word's characters 3 and 4
    let tatoeba = |n: i32, furigana: &str, audio: Option<&str>| {
        example_of(
            "tatoeba",
            "手紙が届く。",
            3..5,
            furigana,
            "The letter arrives.",
            audio,
            None,
            &format!("<a href=\"https://tatoeba.org/sentences/show/{n}\">Tatoeba #{n}</a> (CC BY 2.0 FR)"),
            &format!("hiroi_tatoeba_{n}"),
        )
    };
    let immersion_kit = |n: i32| {
        example_of(
            "immersion-kit",
            "声が届く",
            2..4,
            "",
            "",
            Some(&format!("https://example.org/{n}.mp3")),
            Some(&format!("https://example.org/{n}.jpg")),
            &format!("Immersion Kit · Show {n}"),
            &format!("hiroi_immersionkit_{n}"),
        )
    };
    let tatoeba_only = html.examples(
        &[
            (
                "tatoeba".to_string(),
                Ok(vec![tatoeba(1, " 手紙[てがみ]が 届[とど]く。", Some("https://api.tatoeba.org/v1/audios/7/file")), tatoeba(2, "", None)]),
            ),
            ("immersion-kit".to_string(), Err("Immersion Kit didn't answer")),
        ],
        "",
    );
    // Without Immersion Kit's, the first of the others shown and the rest behind a button, each with its furigana (the word in bold), translation, recording and credit (without its link)
    assert!(
        tatoeba_only.starts_with(concat!(
            "<div class=\"example\"><div class=\"example-sentence\" lang=\"ja\"><ruby><rb>手紙</rb><rt>てがみ</rt></ruby>が<b><ruby><rb>届</rb><rt>とど</rt></ruby>く</b>。",
            " <button class=\"example-audio\" data-url=\"https://api.tatoeba.org/v1/audios/7/file\" onclick=\"hiroi({type: 'playExample', url: this.dataset.url})\">🔊</button></div>",
            "<div class=\"example-translation\">The letter arrives.</div><div class=\"example-credit\">Tatoeba #1 (CC BY 2.0 FR)</div></div>"
        )),
        "{tatoeba_only}"
    );
    // The word in bold where there's no furigana; a source that can't be reached says nothing
    has!(tatoeba_only, "<div class=\"example\" hidden><div class=\"example-sentence\" lang=\"ja\">手紙が<b>届く</b>。</div>");
    assert!(tatoeba_only.ends_with("<button class=\"example-more\" onclick=\"moreExamples(this)\">More examples (1)</button>"), "{tatoeba_only}");

    // Immersion Kit's first shown, with its picture's thumbnail; the others taking turns, in the sources' order
    let both = html.examples::<&str>(
        &[
            ("tatoeba".to_string(), Ok(vec![tatoeba(1, "", None), tatoeba(2, "", None)])),
            ("immersion-kit".to_string(), Ok(vec![immersion_kit(1), immersion_kit(2), immersion_kit(3)])),
        ],
        "",
    );
    assert!(
        both.starts_with(concat!(
            "<div class=\"example\"><div class=\"example-image\" role=\"button\" aria-label=\"Picture\" data-url=\"https://example.org/1.jpg\" onclick=\"viewExampleImage(this)\"></div>",
            "<div class=\"example-sentence\" lang=\"ja\">声が<b>届く</b>"
        )),
        "{both}"
    );
    let order: Vec<&str> = Regex::new(r"Tatoeba #\d|Show \d").unwrap().find_iter(&both).map(|m| m.as_str()).collect();
    assert_eq!(vec!["Show 1", "Tatoeba #1", "Show 2", "Tatoeba #2", "Show 3"], order);
    assert!(both.ends_with("<button class=\"example-more\" onclick=\"moreExamples(this)\">More examples (4)</button>"), "{both}");
    lacks!(html.examples::<&str>(&[("immersion-kit".to_string(), Ok(vec![immersion_kit(1)]))], ""), "example-more");

    // Nothing at all when no source has one
    assert_eq!("", html.examples(&[("tatoeba".to_string(), Ok(vec![])), ("immersion-kit".to_string(), Err(()))], ""));
}

#[test]
fn shows_the_phones_examples_in_groups_by_the_particle_after_or_before_the_word() {
    let html = results_html().with_example_sources(|| strings(&["tatoeba"]));
    let example = |n: i32| example_of("tatoeba", "時間は十分だ。", 3..5, "", "Time is enough.", None, None, &format!("Tatoeba #{n}"), &format!("hiroi_tatoeba_{n}"));
    let after_side = CorpusSide {
        before: false,
        groups: vec![Group::new(Some("だ"), 3), Group::new(None, 1)],
        firsts: [(Some("だ".to_string()), vec![example(1), example(2)]), (None, vec![example(3)])].into_iter().collect(),
    };
    let before_side = CorpusSide {
        before: true,
        groups: vec![Group::new(Some("は"), 4)],
        firsts: [(Some("は".to_string()), vec![example(1)])].into_iter().collect(),
    };
    let sides = [after_side, before_side];
    let corpus = html.corpus_examples(&sides, false);
    // Closed below other examples, behind a button saying how many there are
    assert!(
        corpus.starts_with(concat!(
            "<div class=\"example-corpus\"><button class=\"example-more example-open\" aria-expanded=\"false\" onclick=\"toggleCorpus(this)\">Tatoeba: 4 sentences</button>",
            "<div class=\"example-sides\" hidden><div class=\"example-switch\" role=\"tablist\">",
            "<button role=\"tab\" aria-selected=\"true\" data-side=\"after\" onclick=\"switchExampleSide(this)\">Particle after</button>",
            "<button role=\"tab\" aria-selected=\"false\" data-side=\"before\" onclick=\"switchExampleSide(this)\">Particle before</button></div>",
            "<div class=\"example-groups\" data-side=\"after\"><div class=\"example-group\" data-particle=\"だ\">",
            "<div class=\"example-group-label\"><span lang=\"ja\">〜だ</span> <span class=\"example-share\">3 · 75.0%</span></div>",
            "<div class=\"example\"><div class=\"example-sentence\" lang=\"ja\">時間は<b>十分</b>だ。</div>"
        )),
        "{corpus}"
    );
    // The rest of a group behind More, the others last; the groups by the particle before hidden until switched to
    has!(corpus, "<button class=\"example-more\" onclick=\"moreGroupExamples(this)\">More (1)</button></div>");
    has!(corpus, "<div class=\"example-group\" data-particle=\"\"><div class=\"example-group-label\">Other <span class=\"example-share\">1 · 25.0%</span>");
    has!(
        corpus,
        concat!(
            "<div class=\"example-groups\" data-side=\"before\" hidden><div class=\"example-group\" data-particle=\"は\">",
            "<div class=\"example-group-label\"><span lang=\"ja\">は〜</span> <span class=\"example-share\">4 · 100.0%</span></div>"
        )
    );
    assert_eq!("", html.corpus_examples(&[CorpusSide::default()], false));
    // Open when they're all there is
    has!(
        html.corpus_examples(&sides, true),
        "aria-expanded=\"true\" onclick=\"toggleCorpus(this)\">Tatoeba: 4 sentences</button><div class=\"example-sides\"><div class=\"example-switch\""
    );

    // After the examples of the sources asked online, if any
    let row = html.examples::<()>(&[("immersion-kit".to_string(), Ok(vec![]))], &corpus);
    assert_eq!(corpus, row);
    assert!(html.example_page(&[example(4)]).starts_with("<div class=\"example\"><div class=\"example-sentence\" lang=\"ja\">時間は<b>十分</b>だ。"));
}

#[test]
fn shows_every_kanji_of_the_word_whose_dictionary_or_parts_have_it() {
    let parts: &'static KanjiParts = Box::leak(Box::new(KanjiParts::new("勉\t⿺免力\t1\n強\t⿰弓⿱厶虫\t1\n")));
    // 勉 from a kanji dictionary, 強 only from its parts; 学 from neither
    let word = TermGroup {
        kanji: vec![kanji_entry("勉", "ベン", "", &["exertion"], "KANJIDIC")],
        ..group("勉強学", "", "勉強学", &[], vec![entry("勉強学", "", "", "", 0, r#"["x"]"#, 0, "", "J", 1)], vec![])
    };
    let page = doc(&results_html().with_kanji_parts(move || Some(parts)), &result(vec![word], vec![], 3), None, false);
    // 勉 and 強 can be tapped for their cards, 学 can't
    has!(page, "aria-controls=\"kanji0-0\" onclick=\"toggleKanji(this, event)\">勉</span>");
    has!(page, "aria-controls=\"kanji0-1\" onclick=\"toggleKanji(this, event)\">強</span>学");
    let card = before(after(&page, "<div class=\"kanji-character\" lang=\"ja\">強</div>"), "</div></div></div>");
    assert!(card.starts_with("<div><div class=\"kanji-more-words\""), "{card}");
    has!(card, "<div class=\"kanji-parts\" lang=\"ja\"><div><span class=\"kanji-label\">Parts</span> ");
    lacks!(card, "kanji-dictionary");
    lacks!(page, "kanji-character\" lang=\"ja\">学");
}

#[test]
fn numbers_definitions_with_their_dictionary() {
    let html = the_page();
    has!(
        html,
        ">★</span></span><span class=\"tag dictionary\" title=\"Jitendex\" data-details=\"Jitendex\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">Jitendex</span></span>"
    );
    // Each item with its place, for marking it (MARKS)
    has!(html, "<ul class=\"glossary-items\"><li class=\"glossary-item\" data-item=\"0\">to reach</li><li class=\"glossary-item\" data-item=\"1\">to arrive</li></ul>");
    has!(html, "JMdict &lt;b&gt;");
    lacks!(html, "JMdict <b>");
}

fn find_in(bank: &HashMap<String, Vec<TagInfo>>, dictionary: &str, names: &[String]) -> Vec<TagInfo> {
    bank.get(dictionary).map_or_else(Vec::new, |tags| tags.iter().filter(|t| names.contains(&t.name)).cloned().collect())
}

#[test]
fn colours_tags_by_their_category_and_shows_their_notes_on_a_tap() {
    let bank: HashMap<String, Vec<TagInfo>> = [
        (
            "Jitendex".to_string(),
            vec![
                TagInfo::new("★", "popular", -10, "high priority entry", 0),
                TagInfo::new("v5", "partOfSpeech", 0, "Godan verb", 0),
                TagInfo::new("ateji", "expression", 0, "ateji reading", 0),
            ],
        ),
        ("NHK".to_string(), vec![TagInfo::new("東京", "", 0, "Tokyo accent", 0)]),
    ]
    .into_iter()
    .collect();
    let t = term();
    let mut entries = t.entries.clone();
    entries.push(entry("屆く", "とどく", "", "v5", 0, "[\"to reach\"]", 0, "ateji", "Jitendex", 1));
    let mut metas = t.meta.clone();
    metas.push(meta("届く", "ipa", r#"[{"reading":"とどく","transcriptions":[{"ipa":"[to̞do̞kɯ̟]","tags":["東京"]}]}]"#, "NHK", 4));
    let grouped = TermGroup {
        headwords: vec![Headword::new("届く", "とどく"), Headword::new("屆く", "とどく")],
        entries,
        meta: metas,
        ..t
    };
    let page = doc_with(
        &results_html(),
        &result(vec![grouped], vec![], 6),
        None,
        false,
        PageOptions {
            find_tags: Some(Box::new(move |d, names| find_in(&bank, d, names))),
            ..Default::default()
        },
    );
    has!(
        page,
        concat!(
            "<span class=\"tag label\" data-category=\"popular\" title=\"high priority entry\" data-details=\"high priority entry\" ",
            "role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">★</span></span>"
        )
    );
    has!(page, "data-category=\"default\" title=\"Tokyo accent\"");
    // A headword's tag, only for 屆く: tapped, it says so
    let headword_tags = before(after(&page, "<div class=\"tags headword-tags\">"), "</div>");
    has!(headword_tags, "data-category=\"expression\"");
    has!(headword_tags, "data-headwords=\"&lt;span class=&quot;tag-details-disambiguation&quot;&gt;&lt;ruby&gt;屆");
    assert!(index_of(&page, "headword-tags") < index_of(&page, "<div class=\"inflections\">"), "before the inflections");
    has!(page, ".tag[data-category=\"popular\"] .label { background: #025caa; }");
    has!(page, "function showTag(t)");
}

#[test]
fn says_what_a_dictionary_is_when_its_tag_is_tapped() {
    let summaries: IndexMap<String, DictionarySummary> = [
        (
            "Jitendex".to_string(),
            DictionarySummary {
                author: "Stephen Kraus".into(),
                description: "Japanese-English dictionary".into(),
                url: "https://jitendex.org".into(),
                terms: 290000,
                ..DictionarySummary::new("Jitendex", "2026.08.11")
            },
        ),
        (
            "JPDB".to_string(),
            DictionarySummary {
                frequencies: 600000,
                ..DictionarySummary::new("JPDB", "1")
            },
        ),
        (
            "KANJIDIC".to_string(),
            DictionarySummary {
                kanji: 13108,
                ..DictionarySummary::new("KANJIDIC", "1")
            },
        ),
    ]
    .into_iter()
    .collect();
    let html = results_html().with_summaries(move || summaries.clone());
    let page = doc(&html, &result(vec![term()], todoku_kanji(), 6), None, false);
    let jitendex = "Jitendex\nrev.2026.08.11\nAuthor: Stephen Kraus\nDescription: Japanese-English dictionary\nURL: https://jitendex.org\nTerm Count: 290000";
    has!(page, format!("<span class=\"tag dictionary\" title=\"{jitendex}\" data-details=\"{jitendex}\""));
    has!(page, "data-details=\"JPDB\nDictionary size: 600000 terms\"");
    // A kanji's dictionary, without its revision, with its number of kanji
    has!(page, "data-details=\"KANJIDIC\nKanji Count: 13108\"");
    // One with no summary: its title
    has!(page, "data-details=\"JMdict &lt;b&gt;\"");
}

#[test]
fn leaves_out_tags_that_repeat_the_previous_definitions_with_compact_tags() {
    let bank = vec![
        TagInfo::new("vi", "partOfSpeech", 0, "Intransitive verb", 0),
        TagInfo::new("v5k", "partOfSpeech", 0, "Godan verb", 0),
        TagInfo::new("★", "popular", 0, "", 0),
    ];
    // v5k, which the kind's tag says, is left out
    let three = TermGroup {
        entries: vec![
            entry("届く", "とどく", "★ v5k vi", "v5", 0, "[\"to reach\"]", 0, "", "Jitendex", 1),
            entry("届く", "とどく", "v5k vi", "v5", 0, "[\"to arrive\"]", 0, "", "Jitendex", 1),
            entry("届く", "とどく", "v5k vi", "v5", 0, "[\"to be delivered\"]", 0, "", "JMdict", 2),
        ],
        ..term()
    };
    let label = Regex::new(r#"<span class="label">([^<]*)</span>"#).unwrap();
    let definition_tags = |compact: bool| -> Vec<Vec<String>> {
        let bank = bank.clone();
        let page = doc_with(
            &results_html(),
            &result(vec![three.clone()], vec![], 6),
            None,
            false,
            PageOptions {
                find_tags: Some(Box::new(move |_, names| bank.iter().filter(|t| names.contains(&t.name)).cloned().collect())),
                compact_tags: compact,
                ..Default::default()
            },
        );
        page.split("<div class=\"definition-tags\">")
            .skip(1)
            .map(|d| label.captures_iter(before(d, "</div>")).map(|c| c[1].to_string()).collect())
            .collect()
    };
    let v = |items: &[&str]| strings(items);
    assert_eq!(vec![v(&["vi", "★", "Jitendex"]), v(&["vi", "Jitendex"]), v(&["vi", "JMdict"])], definition_tags(false));
    // The part of speech and dictionary the definition before has; another dictionary's start anew
    assert_eq!(vec![v(&["vi", "★", "Jitendex"]), v(&[]), v(&["vi", "JMdict"])], definition_tags(true));
}

fn frequency_tags(average: bool, occurrence_based: &[&str]) -> Vec<String> {
    let metas = vec![
        meta("届く", "freq", r#"[{"reading":"とどく","frequency":120}]"#, "JPDB", 3),
        meta("届く", "freq", r#"[{"reading":"とどく","frequency":{"value":200,"displayValue":"200㋕"}}]"#, "JPDB", 3),
        meta("届く", "freq", "[480]", "BCCWJ", 5),
        meta("届く", "freq", "[30000]", "Counts", 6),
    ];
    let html = doc_with(
        &results_html(),
        &result(vec![TermGroup { meta: metas, ..term() }], vec![], 2),
        None,
        false,
        PageOptions {
            frequencies: Frequencies {
                average,
                occurrence_based: occurrence_based.iter().map(|s| s.to_string()).collect::<HashSet<_>>(),
            },
            ..Default::default()
        },
    );
    // The tags hidden until the rank tag is tapped in brackets
    let hidden = before(after_or_empty(&html, "<span class=\"more-tags\" hidden>"), "</span></span></span>").to_string() + "</span>";
    let tag = Regex::new(r#"<span class="tag frequency[^"]*"[^>]*><span class="label"(?: role="img" aria-label="([^"]*)">.*?|>([^<]*))</span><span class="value">([^<]*)(?:<span class="kana-rank">([^<]*)<span[^>]*>㋕</span></span>)?</span>"#).unwrap();
    tag.captures_iter(&html)
        .map(|m| {
            let g = |i: usize| m.get(i).map_or("", |g| g.as_str());
            let kana = if g(4).is_empty() { String::new() } else { format!("{}㋕", g(4)) };
            let t = format!("{}{}: {}{kana}", g(1), g(2), g(3));
            if !hidden.is_empty() && hidden.contains(m.get(0).unwrap().as_str()) { format!("({t})") } else { t }
        })
        .collect()
}

#[test]
fn groups_frequencies_by_dictionary_or_averages_them() {
    assert_eq!(strings(&["JPDB: 120, 200㋕", "BCCWJ: 480", "Counts: 30000"]), frequency_tags(false, &[]));
    // Harmonic mean of each list's lowest value: 3 / (1/120 + 1/480 + 1/30000)
    // Each list's tag after it, shown when it's tapped
    assert_eq!(strings(&["Rank: 287 · 200㋕", "(JPDB: 120, 200㋕)", "(BCCWJ: 480)", "(Counts: 30000)"]), frequency_tags(true, &[]));
    assert_eq!(strings(&["Rank: 192 · 200㋕", "(JPDB: 120, 200㋕)", "(BCCWJ: 480)", "(Counts: 30000)"]), frequency_tags(true, &["Counts"]));
    // One list of ranks left: no mean of one, each list's tag
    assert_eq!(strings(&["JPDB: 120, 200㋕", "BCCWJ: 480", "Counts: 30000"]), frequency_tags(true, &["BCCWJ", "Counts"]));
}

#[test]
fn the_average_frequency_tag_shows_the_rank_in_kana_beside() {
    let kana = |value: i32| format!(r#"[{{"reading":"とどく","frequency":{{"value":{value},"displayValue":"{value}㋕"}}}}]"#);
    let value = |metas: Vec<TermMeta>, expression: &str| {
        let t = TermGroup {
            expression: expression.into(),
            headwords: vec![Headword::new(expression, "とどく")],
            meta: metas.into_iter().map(|m| TermMeta { expression: expression.into(), ..m }).collect(),
            ..term()
        };
        let page = doc_with(
            &results_html(),
            &result(vec![t], vec![], 2),
            None,
            false,
            PageOptions {
                frequencies: Frequencies {
                    average: true,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        before(after(&page, "<span class=\"value\">"), "</span><span class=\"more\">").to_string()
    };
    // Mostly written in kana: the spelling's mean, then that in kana, of the lists that rank it in kana
    assert_eq!(
        "2285<span class=\"kana-rank\"> · 519<span role=\"img\" aria-label=\" in kana\">㋕</span></span>",
        value(
            vec![
                meta("", "freq", "[3000]", "JPDB", 3),
                meta("", "freq", &kana(740), "JPDB", 3),
                meta("", "freq", "[3200]", "Jiten", 4),
                meta("", "freq", &kana(400), "Jiten", 4),
                meta("", "freq", "[1500]", "BCCWJ", 5)
            ],
            "届く"
        )
    );
    // Mostly written with kanji: the same
    assert_eq!(
        "287<span class=\"kana-rank\"> · 200<span role=\"img\" aria-label=\" in kana\">㋕</span></span>",
        value(
            vec![meta("", "freq", "[120]", "JPDB", 3), meta("", "freq", &kana(200), "JPDB", 3), meta("", "freq", "[480]", "BCCWJ", 5), meta("", "freq", "[30000]", "Counts", 6)],
            "届く"
        )
    );
    // Hardly ever written in kana: only the spelling's
    assert_eq!(
        "192",
        value(vec![meta("", "freq", "[120]", "JPDB", 3), meta("", "freq", &kana(1921), "JPDB", 3), meta("", "freq", "[480]", "BCCWJ", 5)], "届く")
    );
    // A word written in kana has only ranks in kana, its spelling's
    assert_eq!("160", value(vec![meta("", "freq", &kana(120), "JPDB", 3), meta("", "freq", "[240]", "BCCWJ", 5)], "とどく"));
}

#[test]
fn the_average_frequency_tag_shows_each_lists_when_tapped() {
    let page = |metas: Vec<TermMeta>| {
        doc_with(
            &results_html(),
            &result(vec![TermGroup { meta: metas, ..term() }], vec![], 2),
            None,
            false,
            PageOptions {
                frequencies: Frequencies {
                    average: true,
                    ..Default::default()
                },
                ..Default::default()
            },
        )
    };
    let html = page(vec![meta("届く", "freq", "[120]", "JPDB", 3), meta("届く", "freq", "[480]", "BCCWJ", 5)]);
    has!(
        html,
        concat!(
            "<span class=\"tag frequency average\" role=\"button\" tabindex=\"0\" aria-expanded=\"false\" onclick=\"moreTags(this)\">",
            "<span class=\"label\" role=\"img\" aria-label=\"Rank\"><svg "
        )
    );
    // No count of the lists; − only while they show
    has!(html, "<span class=\"value\">192</span><span class=\"more\">−</span></span><span class=\"more-tags\" hidden><span class=\"tag frequency\"");
    has!(html, ".tag.average[aria-expanded=\"false\"] .more { display: none; }");
    has!(html, "function moreTags(t)");
    // One list: its own tag, no average of one
    let one = page(vec![meta("届く", "freq", "[120]", "JPDB", 3)]);
    lacks!(one, "frequency average");
    has!(one, "<span class=\"label\">JPDB</span><span class=\"value\">120</span>");
}

#[test]
fn shows_one_pronunciation_in_the_tags_until_plus_shows_all() {
    let more = meta("届く", "pitch", r#"[{"reading":"とどく","pitches":[{"position":0}]}]"#, "NHK", 4);
    let ipa = meta("届く", "ipa", r#"[{"reading":"とどく","transcriptions":[{"ipa":"[to̞do̞kɯ̟]"}]}]"#, "Wiktionary IPA", 5);
    let page = |metas: Vec<TermMeta>| doc(&results_html(), &result(vec![TermGroup { meta: metas, ..term() }], vec![], 6), None, false);
    // In the tags' row, though there are no other tags
    let mut metas: Vec<TermMeta> = term().meta.into_iter().filter(|m| m.mode == "pitch").collect();
    metas.push(more);
    metas.push(ipa);
    let html = page(metas);
    has!(html, "<span class=\"label\">godan verb</span></span><ul class=\"pronunciation-group-list\">");
    // The first a pill that shows them all, saying how many more there are
    let pill = "<li class=\"pronunciation first\" role=\"button\" tabindex=\"0\" aria-label=\"All pronunciations\" aria-expanded=\"false\" onclick=\"morePronunciations(this)\" data-pronunciation-type=\"pitch-accent\" lang=\"ja\">";
    let count = "<span class=\"more\" data-more=\"+2\">+2</span></li>";
    has!(html, pill);
    has!(html, count);
    let two = index_of(&html, "pronunciation-downstep-notation-number\">2<");
    assert!(index_of(&html, pill) < two && two < index_of(&html, count) && index_of(&html, count) < index_of(&html, "pronunciation-downstep-notation-number\">0<"));
    has!(html, "function morePronunciations(b)");
    // Its dictionary and tags only once it's tapped
    has!(html, ".tags > .pronunciation-group-list:not(.all) .tag { display: none; }");
    // Just one: still a pill, for its dictionary, without a count
    let one = page(term().meta);
    has!(one, "morePronunciations(this)");
    lacks!(before(after(&one, "pronunciation first"), "</li>"), "data-more=");
}

#[test]
fn makes_the_page_in_parts() {
    let other = TermGroup {
        expression: "届ける".into(),
        reading: "とどける".into(),
        ..term()
    };
    let html = results_html();
    let r = result(vec![term(), other], vec![], 6);
    let asking = AnkiStatus::asking();
    let styles = styles(&[("Jitendex", "span { color: red; }"), ("JMdict <b>", "li { color: blue; }")]);
    let mut page = html.page(&r, Some(&asking), &styles, false, PageOptions::default());
    // The first definition only, with the styles it needs; the Anki tags wait hidden for Anki
    let first = page.first(1);
    assert!(first.contains("5-dan") && first.contains("color: red"));
    assert!(!(first.contains("to reach") || first.contains("color: blue") || first.contains("definitions1")));
    has!(first, "<span class=\"tag not-anki\" id=\"anki0\">");
    // Then the other styles, the first result's other definitions, and the other result
    let rest = page.rest().unwrap();
    assert!(rest.starts_with("addStyles(") && rest.contains("color: blue"), "{rest}");
    let definitions = index_of(&rest, "addDefinitions(0,");
    assert!(definitions >= 0 && definitions < index_of(&rest, "to reach"));
    let results = index_of(&rest, "addResults(");
    assert!(results >= 0 && results < index_of(&rest, "id=\\\"definitions1\\\""));
    assert_eq!(None, page.rest());
}

#[test]
fn shows_results_in_the_page_that_stays_loaded() {
    let results = results_html();
    let shell = results.shell();
    has!(shell, "function showResults(");
    has!(shell, "<body></body>");
    // The body to show, and each dictionary's styles for the page to add unless it has them
    let r = result(vec![term()], vec![], 6);
    let jitendex = styles(&[("Jitendex", "span { color: red; }")]);
    let show = results.page(&r, None, &jitendex, false, PageOptions::default()).show(usize::MAX);
    assert!(show.starts_with("showResults({\"Jitendex\":\".glossary[data-dictionary=\\\"Jitendex\\\"] {\\nspan { color: red; }"), "{show}");
    assert!(show.contains("to reach") && !show.contains("<body>"));
    // Not those the page has already
    let again = results
        .page(
            &r,
            None,
            &jitendex,
            false,
            PageOptions {
                has_styles: Some(Box::new(|_| true)),
                ..Default::default()
            },
        )
        .show(usize::MAX);
    assert!(again.starts_with("showResults({},"), "{again}");
}

#[test]
fn buttons_the_script_makes_keep_their_taps_when_results_come_back() {
    let shell = results_html().shell();
    // popResults puts results back as HTML, which keeps a tap set as an attribute but not one set as a property:
    // the bar back of results two lookups deep did nothing once they were back
    has!(shell, "document.body.innerHTML = s.html");
    has!(shell, "b.setAttribute('onclick', \"hiroi({type: 'back'})\")");
    has!(shell, "t.setAttribute('onclick', 'showTag(this)')");
    lacks!(shell, ".onclick =");
}

#[test]
fn takes_the_text_size_and_custom_css_chosen() {
    let look = Arc::new(Mutex::new(Look::new(18, ".glossary { color: teal; } /* </style><script> */")));
    let chosen = look.clone();
    let results = results_html().with_look(move || chosen.lock().unwrap().clone());
    let shell = results.shell();
    // Last among the styles, so it wins over the dictionaries' (added before it), and it can't end its element
    has!(shell, "<style id=\"look\">:root { font-size: 18px; --long-lines: 70; }\n.glossary { color: teal; } /* <\\/style><script> */</style><script>");
    has!(shell, "document.head.insertBefore(s, document.getElementById('look'))");
    let r = result(vec![term()], vec![], 6);
    let empty = IndexMap::new();
    let show = || results.page(&r, None, &empty, false, PageOptions::default()).show(usize::MAX);
    assert!(show().starts_with("showResults("), "the page has it");
    // Changed while the page stays loaded: the next results bring it, once
    *look.lock().unwrap() = Look::new(20, "");
    let changed = show();
    assert!(changed.starts_with("setLook(\":root { font-size: 20px; --long-lines: 70; }\\n\");showResults("), "{changed}");
    // Long results' lines too, 0 for off
    *look.lock().unwrap() = Look {
        long_lines: 0,
        ..Look::new(20, "")
    };
    assert!(show().starts_with("setLook(\":root { font-size: 20px; --long-lines: 0; }\\n\");showResults("));
    assert!(show().starts_with("showResults("));
}

#[test]
fn gives_each_result_a_show_more_button() {
    let html = results_html();
    let r = result(vec![term(), term()], vec![], 6);
    let empty = IndexMap::new();
    let mut page = html.page(&r, None, &empty, false, PageOptions::default());
    // After each result's definitions, also when the page ends in the middle of one (the rest go into its list)
    let first = page.first(1);
    assert_eq!(
        1,
        count(r#"</ol><button class="long-toggle" aria-expanded="false" onclick="toggleLong\(this\)"></button></div>"#, &first)
    );
    let rest = page.rest().unwrap();
    has!(rest, "addResults(");
    has!(rest, "toggleLong(this)");
    // The page measures them, shown or not by the look's lines
    has!(first, "function checkLong(");
    has!(first, "--long-lines");
}

#[test]
fn scopes_each_dictionarys_styles() {
    has!(the_page(), ".glossary[data-dictionary=\"Jitendex\"] {\nspan[data-sc-class=\"tag\"] { color: red; }\n}");
}

#[test]
fn definitions_collapse_as_their_dictionary_says() {
    let page = |mode: &str| {
        let mode = mode.to_string();
        let html = results_html().with_collapsible(move || [("Jitendex".to_string(), mode.clone())].into_iter().collect());
        doc(&html, &result(vec![term()], vec![], 6), None, false)
    };
    let li = |page: &str| -> Vec<String> { Regex::new(r#"<li[^>]*><div class="definition-tags">"#).unwrap().find_iter(page).map(|m| m.as_str().to_string()).collect() };
    // Only Jitendex's; measured by the page unless forced
    assert_eq!(
        strings(&["<li class=\"collapse-check collapsed\"><div class=\"definition-tags\">", "<li><div class=\"definition-tags\">"]),
        li(&page("collapsed"))
    );
    assert_eq!("<li class=\"collapse-check\"><div class=\"definition-tags\">", li(&page("expanded"))[0]);
    assert_eq!("<li class=\"collapsible collapsed\"><div class=\"definition-tags\">", li(&page("force-collapsed"))[0]);
    has!(page("force-collapsed"), "<button class=\"expand\" aria-label=\"Show all\" aria-expanded=\"false\" onclick=\"toggleCollapsed(this)\"></button></li>");
    has!(page("force-expanded"), "<button class=\"expand\" aria-label=\"Show all\" aria-expanded=\"true\"");
    assert_eq!(1, count("class=\"expand\"", &page("expanded")));
    lacks!(the_page(), "class=\"expand\"");
}

// ---- Of my own -----------------------------------------------------------------------------------

#[test]
fn trims_indents_as_kotlin() {
    assert_eq!("a\n  b\nc", trim_indent("\n    a\n      b\n    c\n    "));
    assert_eq!("a\n\nb", trim_indent("  a\n\n  b"));
    // No line with text: nothing to cut, only the first and last line go
    assert_eq!("   ", trim_indent("\n   \n"));
}

#[test]
fn the_budget_counts_utf16_units_as_kotlin() {
    // A definition after the first is left for the rest once the HTML since the results' start
    // takes the budget, in UTF-16 units: 𠮟 is two
    let mut meter = Meter::new("xx", 3);
    let mut out = String::from("xx");
    out.push('𠮟');
    assert!(!meter.reached(&out));
    out.push('a');
    assert!(meter.reached(&out));
    assert!(!Meter::unlimited().reached(&out));
}

// ---- The golden comparison with the Kotlin -------------------------------------------------------

// As the Kotlin writes it
#[allow(clippy::manual_is_multiple_of)]
mod golden {
    use std::collections::{HashMap, HashSet};
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use indexmap::{IndexMap, IndexSet};
    use regex::Regex;
    use serde_json::{Value, json};

    use super::super::*;
    use crate::dictionary::dictionary_db::DictionaryDb;
    use crate::dictionary::translator::{DictionaryStore, SectionTitles, Translator, Wildcard};
    use crate::japanese::kanji_lists::{kanji_levels, radicals};
    use crate::japanese::romaji;
    use crate::kanji_page::{KanjiPage, Rules};
    use crate::marks::deck_kanji::DeckKanji;
    use crate::marks::mark_sync::{Dict, RuleNote};

    type Db = Arc<DictionaryDb>;
    type Tr = Arc<Translator<Db>>;

    fn colors() -> Colors {
        Colors::with_background("#1C1B1F", "#5F5B66", "#3A5F9E", "#FFFFFF")
    }

    const RULE_COLORS: [(&str, u32); 3] = [("mature", 0xFF28C85A), ("learning", 0xFFFFE066), ("new", 0xFF408CFF)];

    /// GoldenResults.kt's `cp`: a word's first code point, what the made-up data goes by
    fn cp(s: &str) -> u32 {
        s.chars().next().map_or(0, |c| c as u32)
    }

    fn rule(word: &str) -> Option<WordRule> {
        match cp(word) % 6 {
            0 => Some(WordRule {
                memory: Some(NoteMemory {
                    due: true,
                    recall_low: true,
                    ..NoteMemory::new(Some(3))
                }),
                ..WordRule::new("Mature", 0xFF28C85Au32 as i32, "prop:ivl>=21")
            }),
            1 => Some(WordRule {
                note: Some(format!("ー{word}")),
                ..WordRule::new("Words I nearly know", 0xFFFFE066u32 as i32, "")
            }),
            2 => Some(WordRule {
                memory: Some(NoteMemory::new(Some(1))),
                form_of: Some(format!("其{word}")),
                ..WordRule::new("Learning", 0xFFFFA600u32 as i32, "-is:new")
            }),
            _ => None,
        }
    }

    /// GoldenResults.kt's `Golden`, the same settings
    pub(super) struct Golden {
        db: Db,
        translator: Tr,
        titles: Vec<String>,
        term_titles: Vec<String>,
        each: Arc<AtomicBool>,
        styles: IndexMap<String, String>,
        occurrence_based: HashSet<String>,
        pub(super) html: ResultsHtml,
    }

    impl Golden {
        pub(super) fn new(folder: &Path) -> Golden {
            let db: Db = Arc::new(DictionaryDb::new(folder.join("dictionaries"), folder.join("dictionaries.json"), || 0, |_| None));
            let kinds: HashMap<_, _> = db.detected_kinds(true).into_iter().collect();
            let translator: Tr = Arc::new(Translator::new(db.clone()).with_kinds(move || kinds.clone()));
            let dictionaries = db.dictionaries();
            let titles: Vec<String> = dictionaries.iter().map(|d| d.title.clone()).collect();
            let term_titles: Vec<String> = dictionaries.iter().filter(|d| d.terms > 0).map(|d| d.title.clone()).collect();
            let meta_titles: Vec<String> = dictionaries.iter().filter(|d| d.meta > 0).map(|d| d.title.clone()).collect();
            let each = Arc::new(AtomicBool::new(false));
            let html = {
                let (summaries_db, forms_db, tr, each, marks_titles, collapsible_titles) = (db.clone(), db.clone(), translator.clone(), each.clone(), titles.clone(), term_titles.clone());
                ResultsHtml::new(colors())
                    .with_aliases(move || meta_titles.iter().enumerate().map(|(i, t)| (t.clone(), format!("Freq {}", i + 1))).collect())
                    .with_kanji_parts(|| Some(KanjiParts::app()))
                    .with_kanji_strokes(|| Some(KanjiStrokes::app()))
                    .with_summaries(move || summaries_db.summaries())
                    .with_look(|| Look {
                        font_size: 16,
                        css: ".glossary { line-height: 1.5; } </style>".into(),
                        long_lines: 50,
                    })
                    .with_collapsible(move || {
                        let modes = ["expanded", "collapsed", "force-expanded", "force-collapsed", ""];
                        collapsible_titles.iter().enumerate().map(|(i, t)| (t.clone(), modes[i % 5].to_string())).collect()
                    })
                    .with_kanji_by_dictionary(move || each.load(Ordering::SeqCst))
                    .with_headword_marks(move || marks_titles.iter().map(|t| (t.clone(), HeadwordMark::detect(t))).filter(|(_, m)| *m != HeadwordMark::None).collect())
                    .with_existing_forms(move |forms| forms_db.existing_forms(forms))
                    .with_example_sources(|| vec!["tatoeba".into(), "immersion-kit".into()])
                    .with_deck_words(|k| (1..=cp(k) % 15).map(|n| (format!("{k}{n}"), RULE_COLORS[n as usize % 3].1 as i32)).collect())
                    .with_kanji_rule(|k| match cp(k) % 4 {
                        0 => Some(("Mature".to_string(), 0xFF28C85Au32 as i32)),
                        1 => Some(("Learning".to_string(), 0xFFFFE066u32 as i32)),
                        _ => None,
                    })
                    .with_word_rule(rule)
                    .with_commonest_first(move |words| tr.commonest_first(words))
            };
            let styles = db.styles();
            let occurrence_based = dictionaries.iter().filter(|d| d.frequency_mode.as_deref() == Some("occurrence-based")).map(|d| d.title.clone()).collect();
            Golden {
                db,
                translator,
                titles,
                term_titles,
                each,
                styles,
                occurrence_based,
                html,
            }
        }

        fn anki(&self, i: usize, result: &LookupResult) -> Option<AnkiStatus> {
            let mut words: IndexSet<&str> = IndexSet::new();
            for t in &result.terms {
                words.extend(t.headwords.iter().map(|h| h.expression.as_str()));
                words.insert(&t.expression);
            }
            let notes: HashMap<String, Vec<i64>> = words
                .into_iter()
                .filter(|w| cp(w) % 7 < 3)
                .map(|w| (w.to_string(), [cp(w) as i64, cp(w) as i64 + 1][..1 + (cp(w) % 2) as usize].to_vec()))
                .collect();
            match i % 4 {
                0 => Some(AnkiStatus::asking()),
                1 => Some(AnkiStatus::new(notes)),
                2 => Some(AnkiStatus::with_error(notes, "Anki isn't <running>")),
                _ => None,
            }
        }

        fn tabs(&self, i: usize) -> Option<Tabs> {
            if i % 2 != 1 {
                return None;
            }
            let names = ["EN", "DE", "国語", "Names"];
            let by_dictionary: IndexMap<String, String> = self.term_titles.iter().enumerate().map(|(n, t)| (t.clone(), names[n % 4].to_string())).collect();
            let order: IndexSet<String> = by_dictionary.values().cloned().collect();
            Some(Tabs {
                by_dictionary,
                order: order.into_iter().collect(),
                kanji: i % 4 == 1,
            })
        }

        fn options(&self, i: usize, has_styles: bool) -> PageOptions<'_> {
            let first = self.titles.first().cloned();
            PageOptions {
                frequencies: Frequencies {
                    average: i % 2 == 0,
                    occurrence_based: self.occurrence_based.clone(),
                },
                media: Some(Box::new(|d, p| self.db.find_media(d, p))),
                audio: i % 3 != 2,
                has_styles: has_styles.then(|| Box::new(move |d: &str| i % 2 == 0 && Some(d) == first.as_deref()) as Box<dyn Fn(&str) -> bool + Send + Sync>),
                tabs: self.tabs(i),
                pitch_accents: PitchForms {
                    text: i % 4 != 3,
                    position: true,
                    graph: i % 3 == 0,
                },
                find_tags: Some(Box::new(|d, names| {
                    let names: Vec<&str> = names.iter().map(String::as_str).collect();
                    self.db.find_tags(d, &names)
                })),
                compact_tags: i % 2 == 1,
                lookups: Some(Box::new(|w| Some(WordStats::new(w, "", (cp(w) % 4) as i32, 86_400_000i64 * (cp(w) % 1000) as i64, 0, 0)))),
                comments: (i % 3 != 0).then(|| {
                    Box::new(|w: &str, _: &str| (cp(w) % 3 == 0).then(|| format!("note <b>{w}</b>\nline 2"))) as Box<dyn Fn(&str, &str) -> Option<String> + Send + Sync>
                }),
                checking_cards: i % 2 == 0,
                tiles_search: i % 4 == 2,
                tab_picker: i % 8 == 7,
            }
        }

        pub(super) fn document(&self, i: usize, result: &LookupResult) -> String {
            let anki = self.anki(i, result);
            self.html.page(result, anki.as_ref(), &self.styles, i % 5 != 4, self.options(i, false)).first(usize::MAX)
        }

        pub(super) fn parts(&self, i: usize, result: &LookupResult) -> (String, Option<String>) {
            let anki = self.anki(i, result);
            let mut page = self.html.page(result, anki.as_ref(), &self.styles, i % 5 != 4, self.options(i, true));
            let show = page.show(10_000);
            (show, page.rest())
        }

        fn deck(&self) -> (Dict, DeckKanji) {
            let mut words: Dict = IndexMap::new();
            for k in ["日", "本", "人", "見", "生", "学", "大", "行", "食", "語"] {
                for n in 1..=(cp(k) % 5) as usize {
                    let Some(word) = self.translator.common_words_with(k, 10).get(n).map(|h| h.expression.clone()) else { continue };
                    let rule = ["mature", "learning", "new"][cp(&word) as usize % 3];
                    words.insert(word.clone(), vec![RuleNote::new(rule, cp(&word) as i64)]);
                }
            }
            let kanji = DeckKanji::new(&words, &["mature".to_string(), "learning".to_string(), "new".to_string()]);
            (words, kanji)
        }

        pub(super) fn html_lookup(&self, q: &str) -> LookupResult {
            self.translator.look_up(q, 0).unwrap()
        }

        fn look_up(&self, q: &str) -> Option<LookupResult> {
            if let Some(wildcard) = Wildcard::parse(q) {
                return Some(self.translator.look_up_wildcard_pattern(&wildcard));
            }
            if romaji::has_romaji(q) && q.is_ascii() {
                let titles = SectionTitles {
                    japanese: Box::new(|k| format!("Japanese: {k}")),
                    meaning: "Meaning".to_string(),
                    did_you_mean: Box::new(|s| format!("Did you mean {s}?")),
                };
                let kana = Some(romaji::to_kana(&q.to_lowercase())).filter(|k| !k.is_empty() && !k.chars().any(|c| c.is_ascii_lowercase()));
                return Some(self.translator.look_up_latin(q, kana.as_deref(), true, &titles));
            }
            self.translator.look_up(q, 0)
        }

        /// GoldenResults.kt's lines
        pub(super) fn lines(&self, queries: &[String]) -> Vec<Value> {
            let line = |q: &str, part: &str, html: Option<String>| json!({"q": q, "part": part, "html": html});
            let mut out = vec![line("", "shell", Some(self.html.shell()))];
            for (i, q) in queries.iter().enumerate() {
                let Some(result) = self.look_up(q) else { continue };
                self.each.store(i % 3 == 1, Ordering::SeqCst);
                out.push(line(q, "doc", Some(self.document(i, &result))));
                let (show, rest) = self.parts(i, &result);
                out.push(line(q, "show", Some(show)));
                out.push(line(q, "rest", rest));
                if Wildcard::parse(q).is_none() && q.encode_utf16().count() <= 2 && WordsWith::searched(q) {
                    out.push(line(q, "with", Some(self.html.words_with(q, &self.translator.words_with(q, 5), 5))));
                }
                if let Some(c) = q.chars().find(|c| KanjiStrokes::app().get(&c.to_string()).is_some()) {
                    out.push(line(q, "strokes", self.html.kanji_strokes(&c.to_string())));
                }
            }
            let page = KanjiPage::new(colors());
            let (words, deck) = self.deck();
            let rules = Rules {
                names: [("mature", "Mature"), ("learning", "Learning"), ("new", "New")].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
                colors: RULE_COLORS.iter().map(|(k, v)| (k.to_string(), *v as i32)).collect(),
                opacity: 40,
            };
            let kanji: Vec<String> = words.keys().flat_map(|w| w.chars().filter(|&c| crate::japanese::japanese::is_kanji(c)).map(String::from).collect::<Vec<_>>()).collect();
            let sections = kanji_levels::sections(&kanji);
            out.push(line("", "kanji-grid", Some(page.grid(&sections, Some(&deck), &rules, false, false))));
            out.push(line("", "kanji-list", Some(page.grid(&sections, Some(&deck), &rules, true, false))));
            out.push(line("", "kanji-grid-alone", Some(page.grid(&sections[..2.min(sections.len())], None, &rules, false, false))));
            let nicknames: HashMap<String, Vec<String>> = [("口", vec!["box"]), ("木", vec!["tree", "wood"])]
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.into_iter().map(str::to_string).collect()))
                .collect();
            out.push(line("", "radicals", Some(page.radicals(radicals::all(), &nicknames))));
            for chosen in [vec![], vec!["口"], vec!["口", "木"], vec!["亻"]] {
                let chosen: IndexSet<String> = chosen.into_iter().map(str::to_string).collect();
                let search = radicals::search(&chosen);
                let named = (chosen.len() == 1).then(|| radicals::named("mouth", &HashMap::new()));
                let q: String = chosen.iter().map(String::as_str).collect();
                out.push(line(&q, "radicals-update", Some(page.update(&chosen, &search.possible, named.as_ref(), &search.kanji, Some(&deck), &rules))));
            }
            for k in ["日", "生", "見"] {
                let common: Vec<(String, String)> = self.translator.common_words_with(k, 20).into_iter().map(|h| (h.expression, h.reading)).collect();
                out.push(line(k, "common", Some(page.common_words(k, &common, Some(&deck)))));
            }
            out
        }
    }

    static DATA_ATTRIBUTES: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| Regex::new(r#"(?: data-sc-[a-zA-Z0-9-]+=\\?"[^"\\]*\\?")+"#).unwrap());
    static STYLE: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| Regex::new(r#"style=(\\?")([^"\\]*)\\?""#).unwrap());
    static SHEETS: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| Regex::new(r"(showResults|addStyles)\(").unwrap());

    /// `html` with what the JVM's org.json orders by its HashMap (an object's keys; Android's
    /// keeps them as they came, as the Rust does) put in one order: a structured-content element's
    /// data-sc-* attributes, the declarations of its style, and the dictionaries of a script's sheets.
    pub(super) fn normalized(html: &str) -> String {
        let s = DATA_ATTRIBUTES.replace_all(html, |c: &regex::Captures| {
            let run = &c[0];
            let mut attributes: Vec<String> = run.split(" data-sc-").filter(|a| !a.is_empty()).map(|a| format!(" data-sc-{a}")).collect();
            attributes.sort();
            attributes.concat()
        });
        let s = STYLE.replace_all(&s, |c: &regex::Captures| {
            let mut declarations: Vec<&str> = c[2].split(';').collect();
            declarations.sort();
            format!("style={}{}{}", &c[1], declarations.join(";"), &c[1])
        });
        let mut s = s.into_owned();
        if let Some(m) = SHEETS.find(&s) {
            let start = m.end();
            let mut values = serde_json::Deserializer::from_str(&s[start..]).into_iter::<Value>();
            if let Some(Ok(Value::Object(sheets))) = values.next() {
                let end = start + values.byte_offset();
                let sorted: std::collections::BTreeMap<String, Value> = sheets.into_iter().collect();
                s.replace_range(start..end, &serde_json::to_string(&sorted).unwrap());
            }
        }
        s
    }
}

/// With HIROI_GOLDEN_DB (a folder of dictionaries ImportDictionaries.kt imported),
/// HIROI_GOLDEN_QUERIES and HIROI_GOLDEN_RESULTS (GoldenResults.kt's output for them): the Rust
/// port's pages must be the Kotlin's, part for part, byte for byte but for what the JVM's
/// org.json orders by its HashMap ([golden::normalized]). HIROI_GOLDEN_RESULTS_OUT writes the
/// Rust's lines there too. Then times pages of a few words (run with --release for that). The
/// Kotlin tools went with the Kotlin core (Android stage 3 phase F): their outputs come from a
/// checkout before it.
#[test]
fn golden_results_are_the_kotlins() {
    let (Ok(folder), Ok(queries), Ok(kotlin)) = (std::env::var("HIROI_GOLDEN_DB"), std::env::var("HIROI_GOLDEN_QUERIES"), std::env::var("HIROI_GOLDEN_RESULTS")) else {
        return;
    };
    let queries: Vec<String> = std::fs::read_to_string(queries).unwrap().lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string).collect();
    let golden = golden::Golden::new(std::path::Path::new(&folder));
    let started = std::time::Instant::now();
    let lines = golden.lines(&queries);
    eprintln!("    {} lines in {:?}", lines.len(), started.elapsed());
    if let Ok(out) = std::env::var("HIROI_GOLDEN_RESULTS_OUT") {
        let text: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
        std::fs::write(out, text.join("\n") + "\n").unwrap();
    }
    let expected: Vec<serde_json::Value> = std::fs::read_to_string(kotlin).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(expected.len(), lines.len());
    let (mut same, mut normalized, mut differ) = (0, 0, Vec::new());
    for (k, r) in expected.iter().zip(&lines) {
        assert_eq!((&k["q"], &k["part"]), (&r["q"], &r["part"]));
        let (kh, rh) = (k["html"].as_str().unwrap_or(""), r["html"].as_str().unwrap_or(""));
        if k["html"] == r["html"] {
            same += 1;
        } else if golden::normalized(kh) == golden::normalized(rh) {
            normalized += 1;
        } else {
            let (kn, rn) = (golden::normalized(kh), golden::normalized(rh));
            let at = kn.bytes().zip(rn.bytes()).position(|(a, b)| a != b).unwrap_or(kn.len().min(rn.len()));
            let from = kn.floor_char_boundary(at.saturating_sub(150));
            eprintln!(
                "{} {}: at {at}\n   K: {}\n   R: {}",
                k["q"],
                k["part"],
                &kn[from..kn.ceil_char_boundary((at + 150).min(kn.len()))],
                &rn[rn.floor_char_boundary(from.min(rn.len()))..rn.ceil_char_boundary((at + 150).min(rn.len()))]
            );
            differ.push(format!("{} {}", k["q"], k["part"]));
        }
    }
    eprintln!("    {same} identical, {normalized} identical but for org.json's key order, {} differ", differ.len());
    assert!(differ.is_empty(), "{} of {} differ: {:?}", differ.len(), lines.len(), differ);
    time_pages(&golden);
}

/// With HIROI_BENCH_PAGES_DB (a folder with `dictionaries` and `dictionaries.json`, as
/// benchmark_jitendex keeps with HIROI_BENCH_KEEP): times pages of a few words. Release mode.
#[test]
fn benchmark_results_pages() {
    let Ok(folder) = std::env::var("HIROI_BENCH_PAGES_DB") else { return };
    time_pages(&golden::Golden::new(std::path::Path::new(&folder)));
}

/// Pages of a few words as a lookup makes them, warm
fn time_pages(golden: &golden::Golden) {
    let words = ["食べる", "見る", "日本", "届かなかった", "行く", "勉強する"];
    let results: Vec<LookupResult> = words.iter().map(|w| golden.html_lookup(w)).collect();
    for _ in 0..20 {
        for (i, r) in results.iter().enumerate() {
            golden.document(i, r);
        }
    }
    let rounds = 50;
    let all = std::time::Instant::now();
    for (i, r) in results.iter().enumerate() {
        let start = std::time::Instant::now();
        let mut size = 0;
        for _ in 0..rounds {
            size = golden.document(i, r).len();
        }
        let first = std::time::Instant::now();
        for _ in 0..rounds {
            golden.parts(i, r);
        }
        let parts = first.elapsed();
        eprintln!(
            "    {}: {:.3} ms a page ({} KB), {:.3} ms first part + rest",
            words[i],
            (first - start).as_secs_f64() * 1000.0 / rounds as f64,
            size / 1024,
            parts.as_secs_f64() * 1000.0 / rounds as f64
        );
    }
    eprintln!("    all {}: {:.3} ms a page and its parts", words.len(), all.elapsed().as_secs_f64() * 1000.0 / (rounds * words.len()) as f64);
}

#[test]
fn links_out_in_a_definition_are_links_the_app_opens() {
    let word = group(
        "東京",
        "とうきょう",
        "東京",
        &[],
        vec![entry(
            "東京",
            "とうきょう",
            "",
            "n",
            0,
            r#"[{"type":"structured-content","content":["Tokyo ",{"tag":"a","href":"https://en.wikipedia.org/wiki/Tokyo","content":"Wikipedia"}," ",{"tag":"a","href":"?query=%E9%83%BD","content":"都"}]}]"#,
            0,
            "",
            "Wiki",
            1,
        )],
        vec![],
    );
    let html = doc(&results_html(), &result(vec![word], vec![], 2), None, false);
    // In the accent colour and underlined as a link to another word is, with ↗ after it
    has!(html, "<a class=\"link external\" href=\"https://en.wikipedia.org/wiki/Tokyo\">Wikipedia</a>");
    has!(html, "<span class=\"link\" data-query=\"都\">都</span>");
    has!(html, ".link.external::after { content: \"\\2197\\FE0E\";");
    // A tap on it isn't a lookup of the word under the finger: the app opens the link
    has!(html, "if (t.closest('a[href]')) return;");
    // Made one line, a // comment in the script would end it there
    for script in [&*NESTED_LOOKUP, &*MARKS, &*TABS, &*COLLAPSIBLE, &*LONG_RESULTS, &*FOLDING] {
        assert!(!script.contains("// "), "a // comment in a one-line script");
    }
}

