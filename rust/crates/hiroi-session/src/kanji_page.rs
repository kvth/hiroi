//! Port of the Kotlin core's `KanjiPage.kt`.
//!
//! The kanji page's views, as HTML in the results' colours: the kanji by JLPT or Kanken level and beyond
//! ([KanjiPage::grid]: a grid, or a list with words), and finding kanji by their radicals
//! ([KanjiPage::radicals]). Each kanji is coloured as the marks colour your words ([DeckKanji]):
//! by the best known of your words with it, with how many there are. What's tapped goes to Hiroi
//! as hiroi({type…}): "kanji" (open its card), "levels" (by JLPT or Kanken level), "mode" (grid or list), "common" (a row's common
//! words, when it scrolls into view), "word" (look a word up), "radical" (choose or drop one),
//! "radicalQuery" (find radicals by name), "nickname" (give one a name of your own),
//! "clearRadicals".

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::LazyLock;

use indexmap::{IndexMap, IndexSet};

use crate::anki::furigana::html::escape;
use crate::org_json::quote;
use crate::japanese::kanji_lists::{Radical, kanji_levels};
use crate::marks::deck_kanji::DeckKanji;
use crate::results_html::{Colors, trim_indent};

/// The marks' rules: each one's name and colour, by id, in order; and how strong the colours are, in percent (Kotlin's default 35)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    pub names: IndexMap<String, String>,
    pub colors: HashMap<String, i32>,
    pub opacity: i32,
}

impl Rules {
    pub fn new(names: IndexMap<String, String>, colors: HashMap<String, i32>) -> Self {
        Rules { names, colors, opacity: 35 }
    }
}

/// How many kanji the radical search shows
const MAX_FOUND: usize = 300;

pub struct KanjiPage {
    colors: Colors,
}

impl KanjiPage {
    pub fn new(colors: Colors) -> Self {
        KanjiPage { colors }
    }

    /// The kanji in `sections`, each section with how many of its kanji your words have, by
    /// rule; as a grid (each kanji a cell, coloured, with the number of your words) or, as a
    /// `list`, a row per kanji with your words (the best known first) and then common words,
    /// which are asked for as the row comes into view ([KanjiPage::common_words] fills them). A
    /// row shows one line of them, and how many of yours there are, which a tap shows them all with.
    /// `kanken`: whether the sections are the Kanken's levels, not the JLPT's, for the bar's switch.
    pub fn grid(&self, sections: &[kanji_levels::Section], deck: Option<&DeckKanji>, rules: &Rules, list: bool, kanken: bool) -> String {
        let mut s = String::new();
        s.push_str("<div class=\"bar\">");
        let _ = write!(s, "<button class=\"mode{}\" onclick=\"hiroi({{type: 'levels', kanken: false}})\">JLPT</button>", if !kanken { " on" } else { "" });
        let _ = write!(s, "<button class=\"mode{}\" onclick=\"hiroi({{type: 'levels', kanken: true}})\">Kanken</button><span class=\"gap\"></span>", if kanken { " on" } else { "" });
        let _ = write!(s, "<button class=\"mode{}\" onclick=\"hiroi({{type: 'mode', list: false}})\">Grid</button>", if !list { " on" } else { "" });
        let _ = write!(s, "<button class=\"mode{}\" onclick=\"hiroi({{type: 'mode', list: true}})\">List</button>", if list { " on" } else { "" });
        s.push_str("</div><nav class=\"levels\">");
        for (i, section) in sections.iter().enumerate() {
            let _ = write!(s, "<a href=\"#s{i}\">{}</a>", escape(short(&section.name)));
        }
        s.push_str("</nav>");
        for (i, section) in sections.iter().enumerate() {
            let _ = write!(s, "<h2 id=\"s{i}\">{} <span class=\"count\">{} kanji</span></h2>", escape(&section.name), section.kanji.len());
            self.summary(&mut s, section, deck, rules);
            s.push_str(if list { "<div class=\"list\">" } else { "<div class=\"grid\" lang=\"ja\">" });
            for kanji in &section.kanji {
                if list {
                    self.row(&mut s, kanji, deck, rules);
                } else {
                    cell(&mut s, kanji, deck, rules);
                }
            }
            s.push_str("</div>");
        }
        self.page(&GRID_SCRIPT, &s)
    }

    fn row(&self, s: &mut String, kanji: &str, deck: Option<&DeckKanji>, rules: &Rules) {
        let words = deck.map_or(&[][..], |d| d.words(kanji));
        s.push_str("<div class=\"row\"><button class=\"k\" lang=\"ja\" data-k=\"");
        s.push_str(&escape(kanji));
        s.push('"');
        background(s, deck.and_then(|d| d.rule(kanji)), rules);
        s.push('>');
        s.push_str(&escape(kanji));
        s.push_str("</button><div class=\"words\" lang=\"ja\">");
        for word in words {
            s.push_str("<span class=\"word\" data-word=\"");
            s.push_str(&escape(&word.word));
            s.push_str("\" style=\"border-bottom-color: ");
            s.push_str(&self.css(rules.colors.get(&word.rule).copied()));
            s.push_str("\">");
            s.push_str(&escape(&word.word));
            s.push_str("</span> ");
        }
        s.push_str("<span class=\"common\" data-common=\"");
        s.push_str(&escape(kanji));
        s.push_str("\"></span></div>");
        // How many of yours there are, or ⋯ for a row without any whose common words don't fit
        let _ = write!(
            s,
            "<button class=\"total{}\" aria-expanded=\"false\">{}</button></div>",
            if words.is_empty() { " none" } else { "" },
            if words.is_empty() { "⋯".to_string() } else { words.len().to_string() }
        );
    }

    /// A row's common words (`words`: expression and reading), as the script's setCommon puts
    /// them in: the words that aren't yours, a tap looking one up.
    pub fn common_words(&self, kanji: &str, words: &[(String, String)], deck: Option<&DeckKanji>) -> String {
        let yours: HashSet<&str> = deck.map_or(&[][..], |d| d.words(kanji)).iter().map(|w| w.word.as_str()).collect();
        let mut html = String::new();
        for (expression, reading) in words {
            if yours.contains(expression.as_str()) {
                continue;
            }
            let _ = write!(
                html,
                "<span class=\"word common-word\" data-word=\"{}\" title=\"{}\">{}</span> ",
                escape(expression),
                escape(reading),
                escape(expression)
            );
        }
        format!("setCommon({},{});", quote(kanji), quote(&html))
    }

    /// The radicals in rows by their strokes, with a field to find them by name (theirs, or
    /// the `nicknames` you gave them), above them the kanji with all those chosen.
    /// [KanjiPage::update] shows what's chosen.
    pub fn radicals(&self, radicals: &[Radical], nicknames: &HashMap<String, Vec<String>>) -> String {
        let mut s = String::new();
        s.push_str("<div class=\"radical-page\"><div class=\"top\"><input id=\"q\" type=\"search\" placeholder=\"Find a radical: mouth, くち, a name you gave it…\" oninput=\"hiroi({type: 'radicalQuery', q: this.value})\">");
        s.push_str("<div class=\"chosen\"><span id=\"count\">Choose radicals; long-press one to name it</span><button class=\"clear\" onclick=\"hiroi({type: 'clearRadicals'})\">Clear</button></div>");
        s.push_str("<div id=\"results\" class=\"grid results\" lang=\"ja\"></div></div><div class=\"radicals\" lang=\"ja\">");
        let mut by_strokes: BTreeMap<i32, Vec<&Radical>> = BTreeMap::new();
        for radical in radicals {
            by_strokes.entry(radical.strokes).or_default().push(radical);
        }
        for (strokes, group) in by_strokes {
            let _ = write!(s, "<span class=\"strokes\">{strokes}</span>");
            for radical in group {
                let names: Vec<&str> = radical
                    .names
                    .iter()
                    .chain(nicknames.get(&radical.glyph).into_iter().flatten())
                    .map(String::as_str)
                    .collect();
                let _ = write!(
                    s,
                    "<button class=\"r\" data-r=\"{}\" title=\"{}\">{}</button>",
                    escape(&radical.glyph),
                    escape(&names.join(", ")),
                    escape(&radical.glyph)
                );
            }
        }
        s.push_str("</div></div>");
        self.page(&RADICALS_SCRIPT, &s)
    }

    /// The script that shows the radical search's state: `chosen` radicals marked, those that
    /// can't be chosen with them dimmed, those `named` by the query shown (all if None), and
    /// the kanji found (`kanji`, the first [MAX_FOUND]), coloured as in the grid.
    pub fn update(
        &self,
        chosen: &IndexSet<String>,
        possible: &IndexSet<String>,
        named: Option<&IndexSet<String>>,
        kanji: &[String],
        deck: Option<&DeckKanji>,
        rules: &Rules,
    ) -> String {
        let mut found = String::new();
        for k in kanji.iter().take(MAX_FOUND) {
            cell(&mut found, k, deck, rules);
        }
        let count = if chosen.is_empty() {
            "Choose radicals; long-press one to name it".to_string()
        } else if kanji.len() > MAX_FOUND {
            format!("{} kanji, the first {MAX_FOUND}", kanji.len())
        } else {
            format!("{} kanji", kanji.len())
        };
        format!(
            "update({},{},{},{},{});",
            json_array(chosen),
            json_array(possible),
            named.map_or_else(|| "null".to_string(), json_array),
            quote(&found),
            quote(&count)
        )
    }

    /// "42 in your deck (53%): ● 30 Mature (38%) ● 8 Learning (10%) ● 4 New (5%)", each of the section's kanji
    fn summary(&self, s: &mut String, section: &kanji_levels::Section, deck: Option<&DeckKanji>, rules: &Rules) {
        let Some(deck) = deck else { return };
        let mut by_rule: HashMap<&str, usize> = HashMap::new();
        for rule in section.kanji.iter().filter_map(|k| deck.rule(k)) {
            *by_rule.entry(rule).or_default() += 1;
        }
        let known: usize = by_rule.values().sum();
        let total = section.kanji.len();
        let _ = write!(s, "<div class=\"summary\">{known} in your deck");
        if known > 0 {
            let _ = write!(s, " <span class=\"share\">{}</span>:", percent(known, total));
            for (id, name) in &rules.names {
                let Some(&count) = by_rule.get(id.as_str()) else { continue };
                let color = self.css(rules.colors.get(id).copied());
                let _ = write!(
                    s,
                    " <span class=\"rule\"><span class=\"dot\" style=\"color: {color}\">●</span> {count} {} <span class=\"share\">{}</span></span>",
                    escape(name),
                    percent(count, total)
                );
            }
        }
        s.push_str("</div>");
    }

    fn css(&self, color: Option<i32>) -> String {
        match color {
            None => self.colors.secondary.clone(),
            Some(c) => format!("#{:06X}", c & 0xFFFFFF),
        }
    }

    fn page(&self, script: &str, body: &str) -> String {
        let mut s = String::with_capacity(body.len() + 8192);
        s.push_str("<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><style>");
        s.push_str(&self.style());
        s.push_str("</style></head><body>");
        s.push_str(body);
        s.push_str("<script>");
        s.push_str(&COMMON_SCRIPT);
        s.push_str(script);
        s.push_str("</script></body></html>");
        s
    }

    fn style(&self) -> String {
        let c = &self.colors;
        let solid = if c.background != "transparent" { c.background.as_str() } else { "white" };
        STYLE
            .replace("${colors.background.takeIf { it != \"transparent\" } ?: \"white\"}", solid)
            .replace("${colors.text}", &c.text)
            .replace("${colors.secondary}", &c.secondary)
            .replace("${colors.accent}", &c.accent)
            .replace("${colors.background}", &c.background)
    }
}

/// `count` of `total` as "(38%)": never 0% for some nor 100% for not all, but "(<1%)" and "(99%)"
fn percent(count: usize, total: usize) -> String {
    // Java's Math.round: half up
    let share = (count as f64 * 100.0 / total as f64 + 0.5).floor() as i64;
    if count > 0 && share == 0 {
        "(&lt;1%)".to_string()
    } else if count < total && share == 100 {
        "(99%)".to_string()
    } else {
        format!("({share}%)")
    }
}

fn cell(s: &mut String, kanji: &str, deck: Option<&DeckKanji>, rules: &Rules) {
    let words = deck.map_or(&[][..], |d| d.words(kanji));
    s.push_str("<button class=\"k\" data-k=\"");
    s.push_str(&escape(kanji));
    s.push('"');
    background(s, deck.and_then(|d| d.rule(kanji)), rules);
    s.push('>');
    s.push_str(&escape(kanji));
    if !words.is_empty() {
        let _ = write!(s, "<small>{}</small>", words.len());
    }
    s.push_str("</button>");
}

/// N5, Jōyō, Names, Deck, pre-2: a section's name in the bar of links to them
fn short(name: &str) -> &str {
    match name {
        kanji_levels::JOYO => "Jōyō",
        kanji_levels::JINMEIYO => "Names",
        kanji_levels::DECK => "Deck",
        _ => name.strip_prefix(kanji_levels::KANKEN_PREFIX).unwrap_or(name),
    }
}

fn background(s: &mut String, rule: Option<&str>, rules: &Rules) {
    let Some(color) = rule.and_then(|r| rules.colors.get(r)) else { return };
    let alpha = rules.opacity.clamp(10, 80) * 255 / 100;
    let _ = write!(s, " style=\"background: #{:06X}{:02X}\"", color & 0xFFFFFF, alpha);
}

/// org.json's `JSONArray(strings).toString()`
fn json_array(items: &IndexSet<String>) -> String {
    let mut s = String::from("[");
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&quote(item));
    }
    s.push(']');
    s
}

static STYLE: LazyLock<String> = LazyLock::new(|| trim_indent(STYLE_SOURCE));
static COMMON_SCRIPT: LazyLock<String> = LazyLock::new(|| trim_indent(COMMON_SCRIPT_SOURCE));
static GRID_SCRIPT: LazyLock<String> = LazyLock::new(|| trim_indent(GRID_SCRIPT_SOURCE));
static RADICALS_SCRIPT: LazyLock<String> = LazyLock::new(|| trim_indent(RADICALS_SCRIPT_SOURCE));

const STYLE_SOURCE: &str = r#"
        body { margin: 0; padding: 0 12px 24px; color: ${colors.text}; background: ${colors.background}; font-family: sans-serif; }
        button { font: inherit; color: inherit; }
        .bar { display: flex; gap: 6px; padding: 10px 0 4px; }
        .gap { flex: 1; }
        .mode { border: 1px solid ${colors.secondary}66; background: none; border-radius: 14px; padding: 3px 14px; }
        .mode.on { background: ${colors.accent}26; color: ${colors.accent}; border-color: ${colors.accent}; font-weight: bold; }
        .levels { position: sticky; top: 0; z-index: 1; display: flex; gap: 4px; overflow-x: auto; padding: 6px 0; background: ${colors.background}; }
        .levels a { flex: none; padding: 3px 10px; border-radius: 14px; color: ${colors.accent}; text-decoration: none; background: ${colors.accent}14; }
        h2 { margin: 16px 0 2px; font-size: 1.15em; scroll-margin-top: 46px; }
        h2 .count, .summary { color: ${colors.secondary}; font-size: 0.8em; font-weight: normal; }
        .summary .rule { white-space: nowrap; margin-left: 4px; }
        .summary .share { opacity: 0.8; }
        .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(2.6em, 1fr)); gap: 4px; margin-top: 8px; }
        .k { position: relative; border: 1px solid ${colors.secondary}40; border-radius: 6px; background: none; font-size: 1.5em; padding: 4px 0; line-height: 1.2; }
        .k small { position: absolute; right: 2px; bottom: 0; font-size: 0.4em; color: ${colors.secondary}; }
        .list .row { display: flex; gap: 10px; align-items: flex-start; padding: 6px 0; border-bottom: 1px solid ${colors.secondary}26; }
        .list .k { flex: none; width: 2.2em; }
        .words { flex: 1; min-width: 0; line-height: 2; max-height: 2em; overflow: hidden; }
        .open .words { max-height: none; }
        .total { flex: none; border: none; background: none; padding: 0 2px; font-size: 0.85em; line-height: 2.35; color: ${colors.secondary}; }
        .clipped .total, .open .total { color: ${colors.accent}; font-weight: bold; }
        .total.none { visibility: hidden; }
        .clipped .total.none, .open .total.none { visibility: visible; }
        .word { border-bottom: 2px solid transparent; margin-right: 4px; white-space: nowrap; }
        .common-word { color: ${colors.secondary}; }
        .radical-page { display: flex; flex-direction: column; height: 100vh; }
        .top { flex: none; padding-top: 10px; }
        #q { width: 100%; box-sizing: border-box; padding: 8px; font-size: 1em; border: 1px solid ${colors.secondary}66; border-radius: 6px; background: none; color: inherit; }
        .chosen { display: flex; justify-content: space-between; align-items: center; color: ${colors.secondary}; font-size: 0.85em; padding: 6px 0; }
        .clear { border: none; background: none; color: ${colors.accent}; }
        .results { max-height: 28vh; overflow-y: auto; margin: 0; }
        .radicals { flex: 1; overflow-y: auto; display: flex; flex-wrap: wrap; gap: 4px; align-content: flex-start; padding: 8px 0; border-top: 1px solid ${colors.secondary}40; }
        .strokes { width: 1.8em; height: 1.8em; line-height: 1.8em; text-align: center; border-radius: 4px; background: ${colors.secondary}; color: ${colors.background.takeIf { it != "transparent" } ?: "white"}; font-size: 0.85em; }
        .r { width: 2em; height: 2em; border: 1px solid ${colors.secondary}40; border-radius: 6px; background: none; font-size: 1.2em; padding: 0; }
        .r.on { background: ${colors.accent}; color: ${colors.background.takeIf { it != "transparent" } ?: "white"}; border-color: ${colors.accent}; }
        .r.off { opacity: 0.25; }
        .r[hidden] { display: none; }
    "#;

const COMMON_SCRIPT_SOURCE: &str = r#"
            function hiroi(message) { Hiroi.post(JSON.stringify(message)); }
            // A kanji opens its card, a word is looked up
            document.addEventListener('click', function (e) {
              var word = e.target.closest('[data-word]');
              if (word) { hiroi({type: 'word', word: word.dataset.word}); return; }
              var kanji = e.target.closest('[data-k]');
              if (kanji) hiroi({type: 'kanji', kanji: kanji.dataset.k});
            });
        "#;

/// The list's common words, asked for as each row comes into view; a row whose words
/// don't fit on its line is marked clipped, and its count opens and closes it
const GRID_SCRIPT_SOURCE: &str = r#"
            function fit(row) {
              var words = row.querySelector('.words');
              row.classList.add('seen');
              row.classList.toggle('clipped', !row.classList.contains('open') && words.scrollHeight > words.clientHeight + 1);
            }
            var asked = new IntersectionObserver(function (entries) {
              entries.forEach(function (entry) {
                if (!entry.isIntersecting) return;
                asked.unobserve(entry.target);
                fit(entry.target.closest('.row'));
                hiroi({type: 'common', kanji: entry.target.dataset.common});
              });
            }, {rootMargin: '200px'});
            document.querySelectorAll('[data-common]').forEach(function (e) { asked.observe(e); });
            function setCommon(kanji, html) {
              document.querySelectorAll('[data-common]').forEach(function (e) {
                if (e.dataset.common !== kanji) return;
                e.innerHTML = html;
                fit(e.closest('.row'));
              });
            }
            document.addEventListener('click', function (e) {
              var total = e.target.closest('.total');
              if (!total) return;
              var row = total.closest('.row');
              total.setAttribute('aria-expanded', row.classList.toggle('open'));
              fit(row);
            });
            window.addEventListener('resize', function () { document.querySelectorAll('.row.seen').forEach(fit); });
        "#;

const RADICALS_SCRIPT_SOURCE: &str = r#"
            var pressed = null;
            document.querySelectorAll('.r').forEach(function (r) {
              r.addEventListener('click', function () { hiroi({type: 'radical', glyph: r.dataset.r}); });
              r.addEventListener('contextmenu', function (e) { e.preventDefault(); hiroi({type: 'nickname', glyph: r.dataset.r}); });
            });
            function update(chosen, possible, named, found, count) {
              document.querySelectorAll('.r').forEach(function (r) {
                var g = r.dataset.r, on = chosen.indexOf(g) >= 0;
                r.classList.toggle('on', on);
                r.classList.toggle('off', !on && possible.indexOf(g) < 0);
                r.hidden = !on && named !== null && named.indexOf(g) < 0;
              });
              document.querySelectorAll('.strokes').forEach(function (s) {
                var next = s.nextElementSibling, shown = false;
                while (next && next.classList.contains('r')) { if (!next.hidden) shown = true; next = next.nextElementSibling; }
                s.hidden = !shown;
              });
              document.getElementById('results').innerHTML = found;
              document.getElementById('count').textContent = count;
            }
            function setNames(glyph, names) {
              document.querySelectorAll('.r').forEach(function (r) { if (r.dataset.r === glyph) r.title = names; });
            }
        "#;



#[cfg(test)]
#[path = "kanji_page_tests.rs"]
mod tests;
