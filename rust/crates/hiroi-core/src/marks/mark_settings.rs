//! Port of the Kotlin core's `marks/MarkSettings.kt`.

use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;
use serde_json::{Value, json};

use crate::anki::anki_backend;
use crate::anki::anki_settings::AnkiSettings;
use crate::dictionary::yomitan;
use crate::marks::word_matcher;
use crate::org_json::{coerce_bool, opt_string, opt_string_or};
use crate::settings::key_value_store::{KeyValueStore, StringSet};

/// A rule: an Anki search plus a colour. A word gets the colour of the first enabled rule (top to
/// bottom) that one of its notes matches. `color` is "#rrggbb".
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MarkRule {
    pub id: String,
    pub name: String,
    pub query: String,
    pub color: String,
    pub enabled: bool,
}

static COLOR: LazyLock<Regex> = LazyLock::new(|| Regex::new("^#[0-9a-fA-F]{6}$").unwrap());

impl MarkRule {
    /// An enabled rule
    pub fn new(id: &str, name: &str, query: &str, color: &str) -> Self {
        MarkRule {
            id: id.into(),
            name: name.into(),
            query: query.into(),
            color: color.into(),
            enabled: true,
        }
    }

    pub fn to_json(&self) -> Value {
        json!({"id": self.id, "name": self.name, "query": self.query, "color": self.color, "enabled": self.enabled})
    }

    pub fn argb(&self) -> i32 {
        Self::parse_color(&self.color)
    }

    pub fn new_id() -> String {
        use std::hash::{BuildHasher, Hasher};
        const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        hasher.write_u128(nanos);
        let mut x = hasher.finish();
        let mut id = String::from("r");
        for _ in 0..6 {
            id.push(CHARS[(x % 36) as usize] as char);
            x /= 36;
        }
        id
    }

    pub fn is_color(c: &str) -> bool {
        COLOR.is_match(c)
    }

    pub fn parse_color(c: &str) -> i32 {
        if Self::is_color(c) {
            (0xFF00_0000u32 | u32::from_str_radix(&c[1..], 16).unwrap_or(0)) as i32
        } else {
            0xFF88_8888u32 as i32
        }
    }
}

/// What `furigana` held when furigana were switched off, before there were two places for them
const FURIGANA_OFF: &str = "off";
pub const FURIGANA_UNKNOWN: &str = "unknown";
pub const FURIGANA_ALL: &str = "all";
pub const FURIGANA_MODES: [&str; 2] = [FURIGANA_UNKNOWN, FURIGANA_ALL];

pub const ON_SCREEN_ALL: &str = "all";
pub const ON_SCREEN_NOT_OCR: &str = "not_ocr";
pub const ON_SCREEN_TAPPED: &str = "tapped";
pub const ON_SCREEN_NONE: &str = "none";
pub const ON_SCREEN_MODES: [&str; 4] = [ON_SCREEN_ALL, ON_SCREEN_NOT_OCR, ON_SCREEN_TAPPED, ON_SCREEN_NONE];

pub const STYLES: [&str; 2] = ["background", "underline"];
pub const SYNC_MINUTES: [i32; 5] = [1, 5, 15, 60, 0];

/// The rule id of the looked-up mark ([MarkSettings::looked_up]), which no Anki rule can have (theirs have no spaces)
pub const LOOKED_UP: &str = "looked up";
pub const LOOKED_UP_COLOR: &str = "#e93d82";
pub const LOOKED_UP_MIN: std::ops::RangeInclusive<i32> = 2..=20;

/// Kotlin's DEFAULT_RULES
pub fn default_rules() -> Vec<MarkRule> {
    vec![
        MarkRule {
            enabled: false,
            ..MarkRule::new("leech", "Leech", "prop:lapses>=8", "#e5484d")
        },
        MarkRule::new("mature", "Mature", "prop:ivl>=21", "#28c85a"),
        MarkRule::new("learning", "Learning", "-is:new", "#ffa600"),
        MarkRule::new("new", "New", "is:new", "#408cff"),
    ]
}

// Yomitan puts every dictionary's entry into one Glossary field; some list the word's
// other spellings as "forms". The default field script.
pub const FORMS_SCRIPT: &str = r#"// Yomitan's Glossary field: add the spellings the dictionaries list as "forms".
const html = note.fields.Glossary;
if (!html) return [];
const doc = new DOMParser().parseFromString(html, "text/html");
const forms = [];
// Jitendex: <li data-sc-content="forms"> holding a list (or a table) of spellings
for (const el of doc.querySelectorAll('[data-sc-content="forms"] li, [data-sc-content="forms"] th')) {
  forms.push(el.textContent);
}
// JMdict: <li><i>(forms)</i> 刺（★） | 棘（★） | トゲ</li>
// (the cleaning drops the parentheses and splits at "|")
for (const label of doc.querySelectorAll("li > i")) {
  if (label.textContent === "(forms)") forms.push(label.parentElement.textContent);
}
return forms;
"#;

/// One-tap rules for the settings screen (Kotlin's EXAMPLES)
pub fn examples() -> Vec<MarkRule> {
    vec![
        MarkRule::new("", "Leech", "prop:lapses>=8", "#e5484d"),
        MarkRule::new("", "Due today", "is:due", "#b45cff"),
        MarkRule::new("", "Forgot this week", "rated:7:1", "#ff6b3d"),
        MarkRule::new("", "Suspended", "is:suspended", "#9a9aa3"),
        MarkRule::new("", "Low recall (FSRS)", "prop:r<0.8", "#e5484d"),
        MarkRule::new("", "Solid (FSRS)", "prop:s>=60", "#138a5e"),
        MarkRule::new("", "Long-term (FSRS)", "prop:s>=365", "#0b6e8a"),
        MarkRule::new("", "Tagged", "tag:important", "#00b3b3"),
        MarkRule::new("", "Everything else", "", "#9a9aa3"),
    ]
}

/// Full Anki search for one rule: base filter AND rule search; None if both are empty.
pub fn rule_query(base: &str, query: &str) -> Option<String> {
    let parts: Vec<&str> = [base, query].into_iter().map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.iter().map(|p| format!("({p})")).collect::<Vec<_>>().join(" "))
    }
}

/// Search matching every note any rule can match.
pub fn union_query(base: &str, rules: &[MarkRule]) -> Option<String> {
    let queries: Vec<String> = rules.iter().filter_map(|r| rule_query(base, &r.query)).collect();
    if queries.is_empty() {
        None
    } else {
        Some(queries.iter().map(|q| format!("({q})")).collect::<Vec<_>>().join(" OR "))
    }
}

/// `strings` sorted as Kotlin sorts strings: by UTF-16 units
pub(crate) fn sorted_utf16(strings: &[String]) -> Vec<String> {
    let mut sorted = strings.to_vec();
    sorted.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    sorted
}

/// `memory` only when on: turned off, the words synced before it are as good as ever. The text is
/// org.json's, as Kotlin writes it, so a signature kept by either compares equal.
pub fn sync_signature(base: &str, rules: &[MarkRule], fields: &[String], field_script: &str, memory: bool) -> String {
    let mut out = vec![
        Value::from(base.trim()),
        Value::Array(rules.iter().map(|r| json!([r.id, r.query.trim()])).collect()),
        Value::Array(sorted_utf16(fields).into_iter().map(Value::from).collect()),
    ];
    if !field_script.trim().is_empty() {
        out.push(field_script.trim().into());
    }
    if memory {
        out.push("memory".into());
    }
    let mut text = String::new();
    yomitan::write_json(&Value::Array(out), &mut text);
    text
}

/// The rules of a JSON array; None where Kotlin's parsing throws (a rule without a string id)
fn rules_from_json(array: &Value) -> Option<Vec<MarkRule>> {
    array
        .as_array()?
        .iter()
        .map(|r| {
            r.as_object()?;
            Some(MarkRule {
                id: r.get("id")?.as_str()?.to_string(),
                name: opt_string(r, "name"),
                query: opt_string(r, "query"),
                color: opt_string_or(r, "color", "#888888"),
                enabled: coerce_bool(r.get("enabled"), true),
            })
        })
        .collect()
}

/// Marking the words you have in Anki. The AnkiConnect address and API key are [AnkiSettings]'.
pub struct MarkSettings<'a> {
    prefs: &'a dyn KeyValueStore,
    anki: AnkiSettings<'a>,
}

impl<'a> MarkSettings<'a> {
    pub fn new(prefs: &'a dyn KeyValueStore, anki: AnkiSettings<'a>) -> Self {
        MarkSettings { prefs, anki }
    }

    fn string(&self, key: &str) -> Option<String> {
        self.prefs.get_string(key, None)
    }

    fn put_string(&self, key: &str, value: &str) {
        self.prefs.edit().put_string(key, Some(value)).apply()
    }

    fn put_boolean(&self, key: &str, value: bool) {
        self.prefs.edit().put_boolean(key, value).apply()
    }

    fn put_int(&self, key: &str, value: i32) {
        self.prefs.edit().put_int(key, value).apply()
    }

    pub fn enabled(&self) -> bool {
        self.prefs.get_boolean("enabled", true)
    }

    pub fn set_enabled(&self, value: bool) {
        self.put_boolean("enabled", value)
    }

    /// Package names of the apps marking is off for.
    pub fn excluded_apps(&self) -> StringSet {
        self.prefs.get_string_set("excluded_apps", None).unwrap_or_default()
    }

    pub fn set_excluded_apps(&self, value: StringSet) {
        self.prefs.edit().put_string_set("excluded_apps", Some(value)).apply()
    }

    /// Usually the deck; until it's set, the deck chosen for lookups.
    pub fn base_query(&self) -> String {
        self.string("base_query").unwrap_or_else(|| {
            let deck = self.anki.deck();
            if deck.is_empty() {
                String::new()
            } else {
                anki_backend::deck_query(&deck)
            }
        })
    }

    pub fn set_base_query(&self, value: &str) {
        self.put_string("base_query", value)
    }

    pub fn rules(&self) -> Vec<MarkRule> {
        self.string("rules")
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| rules_from_json(&v))
            .unwrap_or_else(default_rules)
    }

    pub fn set_rules(&self, value: &[MarkRule]) {
        let json = Value::Array(value.iter().map(MarkRule::to_json).collect());
        self.put_string("rules", &json.to_string())
    }

    /// Fields holding the word; none means each note's first field. Until set, the lookup's word
    /// field. (A list that isn't one of strings, which Kotlin throws on, is as none set.)
    pub fn fields(&self) -> Vec<String> {
        let stored = self.string("fields").and_then(|s| match serde_json::from_str::<Value>(&s).ok()? {
            Value::Array(a) => a.iter().map(|v| v.as_str().map(str::to_string)).collect::<Option<Vec<_>>>(),
            _ => None,
        });
        stored.unwrap_or_else(|| {
            let field = self.anki.field();
            if field.is_empty() { Vec::new() } else { vec![field] }
        })
    }

    pub fn set_fields(&self, value: &[String]) {
        self.put_string("fields", &Value::from(value.to_vec()).to_string())
    }

    /// JavaScript function body: note -> extra words (see FieldScript); [FORMS_SCRIPT] until set, "" for none.
    pub fn field_script(&self) -> String {
        self.string("field_script").unwrap_or_else(|| FORMS_SCRIPT.to_string())
    }

    pub fn set_field_script(&self, value: &str) {
        self.put_string("field_script", value)
    }

    /// Which furigana, over the screen's text ([Self::furigana_on_screen]) and in a box's text
    /// ([Self::furigana_in_text]): [FURIGANA_UNKNOWN] (the words you don't have in Anki, all of them if
    /// marking can't tell) or [FURIGANA_ALL]. One that was switched off before there were two
    /// places is the one it was before.
    pub fn furigana(&self) -> String {
        self.string("furigana")
            .filter(|f| FURIGANA_MODES.contains(&f.as_str()))
            .or_else(|| self.string("furigana_when_on").filter(|f| FURIGANA_MODES.contains(&f.as_str())))
            .unwrap_or_else(|| FURIGANA_UNKNOWN.to_string())
    }

    pub fn set_furigana(&self, value: &str) {
        self.put_string("furigana", value)
    }

    /// [Self::furigana] over the screen's text; off by default, a box's text having them
    pub fn furigana_on_screen(&self) -> bool {
        self.prefs.get_boolean("furigana_on_screen", false)
    }

    pub fn set_furigana_on_screen(&self, value: bool) {
        self.put_boolean("furigana_on_screen", value)
    }

    /// [Self::furigana] in a box's text, shown under the screen; on unless furigana were switched off before there were two places
    pub fn furigana_in_text(&self) -> bool {
        let off = self.string("furigana").as_deref() == Some(FURIGANA_OFF);
        self.prefs.get_boolean("furigana_in_text", !off)
    }

    pub fn set_furigana_in_text(&self, value: bool) {
        self.put_boolean("furigana_in_text", value)
    }

    /// Each word of the screen's text with a bracket of its own under it, so where words start and end shows; off by default
    pub fn words_on_screen(&self) -> bool {
        self.prefs.get_boolean("split_words", false)
    }

    pub fn set_words_on_screen(&self, value: bool) {
        self.put_boolean("split_words", value)
    }

    /// Each word of a box's text with a bracket of its own under it; on by default
    pub fn words_in_text(&self) -> bool {
        self.prefs.get_boolean("words_in_text", true)
    }

    pub fn set_words_in_text(&self, value: bool) {
        self.put_boolean("words_in_text", value)
    }

    /// Which boxes over the screen show their marks: [ON_SCREEN_ALL], [ON_SCREEN_NOT_OCR] (not the
    /// boxes OCR read, so its text drawn over the picture shows as it is), [ON_SCREEN_TAPPED]
    /// (but the box tapped shows its own, as with the others) or [ON_SCREEN_NONE] (only a box's
    /// text has them). A box's text always does.
    pub fn on_screen(&self) -> String {
        self.string("on_screen")
            .filter(|m| ON_SCREEN_MODES.contains(&m.as_str()))
            .unwrap_or_else(|| ON_SCREEN_ALL.to_string())
    }

    pub fn set_on_screen(&self, value: &str) {
        self.put_string("on_screen", value)
    }

    /// What the marks over the screen switched on again are: the [Self::on_screen] before they were switched off, never [ON_SCREEN_NONE]
    pub fn on_screen_when_on(&self) -> String {
        self.string("on_screen_when_on")
            .filter(|m| ON_SCREEN_MODES.contains(&m.as_str()) && m != ON_SCREEN_NONE)
            .unwrap_or_else(|| ON_SCREEN_ALL.to_string())
    }

    pub fn set_on_screen_when_on(&self, value: &str) {
        self.put_string("on_screen_when_on", value)
    }

    pub fn style(&self) -> String {
        self.string("style")
            .filter(|s| STYLES.contains(&s.as_str()))
            .unwrap_or_else(|| "background".to_string())
    }

    pub fn set_style(&self, value: &str) {
        self.put_string("style", value)
    }

    /// Background strength in percent
    pub fn opacity(&self) -> i32 {
        self.prefs.get_int("opacity", 35)
    }

    pub fn set_opacity(&self, value: i32) {
        self.put_int("opacity", value.clamp(10, 80))
    }

    pub fn conjugations(&self) -> bool {
        self.prefs.get_boolean("conjugations", true)
    }

    pub fn set_conjugations(&self, value: bool) {
        self.put_boolean("conjugations", value)
    }

    /// ゴミ also matches ごみ and vice versa
    pub fn kana_variants(&self) -> bool {
        self.prefs.get_boolean("kana_variants", true)
    }

    pub fn set_kana_variants(&self, value: bool) {
        self.put_boolean("kana_variants", value)
    }

    pub fn kana_min_len(&self) -> i32 {
        self.prefs.get_int("kana_min_len", 2)
    }

    pub fn set_kana_min_len(&self, value: i32) {
        self.put_int("kana_min_len", value.clamp(1, 10))
    }

    /// The overlay syncs when it opens and the last sync is older than this; 0 = only on demand.
    pub fn sync_minutes(&self) -> i32 {
        self.prefs.get_int("sync_minutes", 5)
    }

    pub fn set_sync_minutes(&self, value: i32) {
        self.put_int("sync_minutes", value)
    }

    /// Words looked up at least [Self::looked_up_min] times ([crate::stats::lookup_history])
    /// that aren't in Anki are marked too, in [Self::looked_up_color]: words you keep meeting, worth a card. Off by default.
    pub fn looked_up(&self) -> bool {
        self.prefs.get_boolean("looked_up", false)
    }

    pub fn set_looked_up(&self, value: bool) {
        self.put_boolean("looked_up", value)
    }

    pub fn looked_up_min(&self) -> i32 {
        self.prefs.get_int("looked_up_min", 3)
    }

    pub fn set_looked_up_min(&self, value: i32) {
        self.put_int("looked_up_min", value.clamp(*LOOKED_UP_MIN.start(), *LOOKED_UP_MIN.end()))
    }

    pub fn looked_up_color(&self) -> String {
        self.string("looked_up_color")
            .filter(|c| MarkRule::is_color(c))
            .unwrap_or_else(|| LOOKED_UP_COLOR.to_string())
    }

    pub fn set_looked_up_color(&self, value: &str) {
        self.put_string("looked_up_color", value)
    }

    /// The colour of each enabled rule and of the looked-up mark, by rule id
    pub fn mark_colors(&self) -> IndexMap<String, i32> {
        let mut colors: IndexMap<String, i32> = self
            .rules()
            .into_iter()
            .filter(|r| r.enabled)
            .map(|r| (r.id.clone(), r.argb()))
            .collect();
        colors.insert(LOOKED_UP.to_string(), MarkRule::parse_color(&self.looked_up_color()));
        colors
    }

    /// The results' Anki tag shows how well a word is known: its note's level by FSRS stability
    /// (by interval without FSRS), and tapped, more ([crate::marks::note_memory]). The sync searches it.
    pub fn memory_levels(&self) -> bool {
        self.prefs.get_boolean("memory_levels", true)
    }

    pub fn set_memory_levels(&self, value: bool) {
        self.put_boolean("memory_levels", value)
    }

    /// Notes per notesInfo request
    pub fn notes_batch(&self) -> i32 {
        self.prefs.get_int("notes_batch", 100)
    }

    pub fn set_notes_batch(&self, value: i32) {
        self.put_int("notes_batch", value.clamp(10, 1000))
    }

    pub fn matcher_options(&self) -> word_matcher::Options {
        word_matcher::Options {
            kana_min_len: self.kana_min_len().max(0) as usize,
            conjugations: self.conjugations(),
            kana_variants: self.kana_variants(),
        }
    }

    pub fn is_off_for(&self, app: Option<&str>) -> bool {
        !self.enabled() || app.is_some_and(|a| self.excluded_apps().contains(a))
    }

    /// Whether the screen shows marks over `app`: marking's on for it, and [Self::on_screen] isn't [ON_SCREEN_NONE]
    pub fn marks_on_screen(&self, app: Option<&str>) -> bool {
        !self.is_off_for(app) && self.on_screen() != ON_SCREEN_NONE
    }

    pub fn set_off_for(&self, app: &str, off: bool) {
        let mut apps = self.excluded_apps();
        if off {
            apps.insert(app.to_string());
        } else {
            apps.shift_remove(app);
        }
        self.set_excluded_apps(apps)
    }

    /// What a sync depends on; when this changes, the word list is stale.
    pub fn sync_signature(&self) -> String {
        sync_signature(
            &self.base_query(),
            &self.rules(),
            &self.fields(),
            &self.field_script(),
            self.memory_levels(),
        )
    }
}

#[cfg(test)]
#[path = "mark_settings_tests.rs"]
mod tests;
