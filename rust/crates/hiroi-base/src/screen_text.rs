//! Port of the Kotlin core's `ScreenText.kt`.
//!
//! Positions in text (`text_offset`, `selection`, `cursor`, the indices into `characters`,
//! rubies' and links') are char indices, as everywhere in the port.

use std::ops::RangeInclusive;
use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;

use crate::japanese::japanese;
use crate::page_markup::PageLink;
use crate::paragraphs;
use crate::ruby::Ruby;
use crate::screen_source::{Box, BoxF, ScreenSource, ScreenSourceCollector, SourceNode};

/// A piece of text on screen and where it is: core's side of the app's TextBlock. `characters` are
/// where its source text's characters are, if known; `text_offset` is where `text` starts in that
/// source text. `ocr`: read from the screenshot rather than from the app. `selection`: the
/// characters of its source text selected in the app, if any; `cursor`: where the cursor is in
/// it, if it's the field being typed in. `rubies`: the furigana a web page wrote over its source text,
/// `links`: the links it made of it, and `anchor`: the HTML id of the heading it's under, for a link
/// to its section. `look`: how OCR's text looks in the screenshot. `edited`: the text as corrected
/// by hand, if it was (the overlay's Edit); `text` is as it was read. `area`: the area OCR read it
/// from by hand (the overlay's Read area, or Read again), if it was. `removed`: a box marked by
/// hand as not text (the overlay's Not text), which a saved screen keeps to leave it out again.
/// `description`: `text` is what the app says of a view for screen readers, not text it says it
/// draws; where OCR reads it as text on screen, the box placed there no longer has it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScreenBlock {
    pub text: String,
    pub bounds: Box,
    pub characters: Option<Vec<Option<BoxF>>>,
    pub text_offset: usize,
    pub ocr: bool,
    pub selection: Option<RangeInclusive<usize>>,
    pub rubies: Vec<Ruby>,
    pub cursor: Option<usize>,
    pub look: Option<TextLook>,
    pub links: Vec<PageLink>,
    pub anchor: Option<String>,
    pub edited: Option<String>,
    pub area: Option<Box>,
    pub removed: bool,
    pub description: bool,
}

impl ScreenBlock {
    pub fn new(text: impl Into<String>, bounds: Box) -> Self {
        ScreenBlock {
            text: text.into(),
            bounds,
            ..Default::default()
        }
    }

    pub fn has_japanese(&self) -> bool {
        self.text.chars().any(japanese::is_japanese)
    }
}

/// How text OCR read looks in the screenshot, so what was read can be drawn over it looking
/// alike: the colour of its `ink` (the strokes' fill) and of the `background` around it (ARGB),
/// and where each character's ink is (`glyphs`, indexed as the block's characters are; None where
/// it has none), its outline included. `stroke`: how thick the fill's strokes are, in pixels
/// (bold text's are thicker). `outline`: the colour of the outline around the strokes, if they
/// have one (a subtitle's), `outline_width` pixels wide; `shadow` the colour of a soft shadow
/// around them instead, if they have one (a subtitle's on a video). `angle`: how far the text's rows or columns are
/// turned, in degrees clockwise (a sign photographed at a slant); each glyph's box is then as it
/// is upright, centred where its ink is. `alternatives`: what else each character may be, the
/// recognizer's next likeliest readings of it, likeliest first (indexed as `glyphs`), for
/// correcting a character it read wrong (未 for 末).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextLook {
    pub ink: i32,
    pub background: i32,
    pub glyphs: Vec<Option<BoxF>>,
    pub stroke: f32,
    pub outline: Option<i32>,
    pub outline_width: f32,
    pub angle: f32,
    pub shadow: Option<i32>,
    pub alternatives: Vec<Vec<String>>,
}

/// A view of the accessibility tree as it was captured, with what reading the screen takes from
/// it: `view_id` is the whole resource name ("com.android.chrome:id/url_bar"); `state` what a
/// control says about its state; `hint`: its text is only the hint of an empty field;
/// `characters` where its text's characters are, as the app reported them (asked for visible
/// views with Japanese text); `selection` the characters of its text selected (not a cursor);
/// `cursor` where the cursor is in its text, if it's the focused field and has text, not a hint;
/// `extras` what else the app said about it, as text: Chrome (and its WebView) says what each
/// element is ([RawNode::CHROME_ROLE]), a <ruby>'s reading ([RawNode::CHROME_HINT]) and a link's or an image's
/// address ([RawNode::CHROME_URL]), and has an element's HTML id as its `view_id`. An
/// invisible view's children aren't captured, except in a web page where none of the views
/// beside it shows, as what's in an element can show outside it: Chrome calls an element off
/// screen by its own box, and the mobile Wikipedia's page is in one a screen high at the top, the
/// article overflowing it. Then only those that show, or have some in them that do, are captured.
/// Also captured: the last heading of a web page before what shows, found among what doesn't,
/// with what's in it (AccessibilityCapture.headingAbove), for the section the text at the top is in.
#[derive(Debug, Clone, PartialEq)]
pub struct RawNode {
    pub class_name: Option<String>,
    pub view_id: Option<String>,
    pub text: Option<String>,
    pub description: Option<String>,
    pub state: Option<String>,
    pub r#box: Box,
    pub visible: bool,
    pub editable: bool,
    pub clickable: bool,
    pub hint: bool,
    pub characters: Option<Vec<Option<BoxF>>>,
    pub selection: Option<RangeInclusive<usize>>,
    pub cursor: Option<usize>,
    pub extras: IndexMap<String, String>,
    pub children: Vec<RawNode>,
}

impl Default for RawNode {
    fn default() -> Self {
        RawNode {
            class_name: None,
            view_id: None,
            text: None,
            description: None,
            state: None,
            r#box: Box::default(),
            visible: true,
            editable: false,
            clickable: false,
            hint: false,
            characters: None,
            selection: None,
            cursor: None,
            extras: IndexMap::new(),
            children: Vec::new(),
        }
    }
}

impl RawNode {
    pub const CHROME_ROLE: &'static str = "AccessibilityNodeInfo.chromeRole";
    pub const CHROME_HINT: &'static str = "AccessibilityNodeInfo.hint";
    pub const CHROME_URL: &'static str = "AccessibilityNodeInfo.targetUrl";
    pub const CHROME_DISPLAY: &'static str = "AccessibilityNodeInfo.cssDisplay";

    fn extra(&self, key: &str) -> Option<&str> {
        self.extras.get(key).map(String::as_str)
    }

    /// Whether this view or one in it is `predicate`'s
    pub fn any(&self, predicate: &impl Fn(&RawNode) -> bool) -> bool {
        predicate(self) || self.children.iter().any(|c| c.any(predicate))
    }

    /// The reading a web page wrote over its text, if it's a <ruby>'s base
    pub fn ruby_reading(&self) -> Option<&str> {
        self.extra(Self::CHROME_HINT)
            .filter(|h| self.extra(Self::CHROME_ROLE) == Some("ruby") && !is_blank(h))
    }

    /// The address a web page's link goes to, if it's one
    pub fn link_url(&self) -> Option<&str> {
        self.extra(Self::CHROME_URL)
            .filter(|u| self.extra(Self::CHROME_ROLE) == Some("link") && !is_blank(u))
    }

    /// Whether it's a web page's heading (<h1> to <h6>)
    pub fn is_heading(&self) -> bool {
        self.extra(Self::CHROME_ROLE) == Some("heading")
    }

    /// The HTML id a link to it would go to, if it's a web page's heading: its own (Wikipedia's
    /// <h2 id="沿革">), else the first of an element in it that Chrome passes on (<h2><span
    /// id="沿革">). Chrome gives an element's id as its view's ID, without a package; it leaves out
    /// Aozora Bunko's <h4><a id="midashi10">, an <a> without an href, so its headings have none.
    pub fn heading_id(&self) -> Option<&str> {
        if !self.is_heading() {
            return None;
        }
        self.html_id().or_else(|| Self::first_id(&self.children))
    }

    fn html_id(&self) -> Option<&str> {
        self.view_id.as_deref().filter(|id| !is_blank(id) && !id.contains(":id/"))
    }

    fn first_id(nodes: &[RawNode]) -> Option<&str> {
        nodes.iter().find_map(|n| n.html_id().or_else(|| Self::first_id(&n.children)))
    }

    /// Its text, unless that's only the name of the file it shows: Chrome names an image without
    /// alt text after it (960px-Fuji_Plain.jpg?utm_source=… on Wikipedia).
    pub fn shown_text(&self) -> Option<&str> {
        self.text
            .as_deref()
            .filter(|t| !(self.extra(Self::CHROME_ROLE) == Some("image") && self.extra(Self::CHROME_URL).is_some_and(|u| u.contains(t))))
    }
}

/// A window on screen, as Android's AccessibilityWindowInfo has it: its `window_type` is one of its TYPE_ constants
#[derive(Debug, Clone, PartialEq)]
pub struct RawWindow {
    pub window_type: i32,
    pub active: bool,
    pub title: Option<String>,
    pub package_name: Option<String>,
    pub r#box: Box,
    pub root: RawNode,
}

impl RawWindow {
    pub const TYPE_APPLICATION: i32 = 1;
    pub const TYPE_INPUT_METHOD: i32 = 2;
    pub const TYPE_SYSTEM: i32 = 3;
    pub const TYPE_MAGNIFICATION_OVERLAY: i32 = 6;
}

/// The screen's windows as the accessibility service captured them, top to bottom as Android
/// lists them, without Hiroi's overlay. `accessibility_button_label` is Hiroi's label, which Android's
/// accessibility button shows ([screen_text_reader::read] leaves that window out).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RawScreen {
    pub windows: Vec<RawWindow>,
    pub accessibility_button_label: Option<String>,
}

/// The text on screen as [screen_text_reader] read it, what the app showed about where it's from, and the areas OCR leaves out
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScreenText {
    pub blocks: Vec<ScreenBlock>,
    pub source: ScreenSource,
    pub ignored: Vec<Box>,
}

/// How many characters `s` has
pub fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// Kotlin's `isBlank()`: empty or only whitespace
pub fn is_blank(s: &str) -> bool {
    s.chars().all(char::is_whitespace)
}

static LETTER_OR_DIGIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\p{L}\p{Nd}]$").unwrap());
static DIGIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\p{Nd}$").unwrap());

/// Kotlin's `Char.isLetterOrDigit()` (a letter or a decimal digit, not 〇 or ①, as Rust's
/// `is_alphanumeric` has them). Kotlin sees a character outside the BMP as two surrogates,
/// neither a letter, and so does this.
pub fn is_letter_or_digit(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphanumeric();
    }
    if u32::from(c) > 0xffff {
        return false;
    }
    LETTER_OR_DIGIT.is_match(c.encode_utf8(&mut [0; 4]))
}

/// Kotlin's `Char.isDigit()`: a decimal digit of any script (BMP only, as [is_letter_or_digit])
pub(crate) fn is_digit(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_digit();
    }
    u32::from(c) <= 0xffff && DIGIT.is_match(c.encode_utf8(&mut [0; 4]))
}

/// Reads the text on a captured screen: every visible view's text, in all windows. The app in
/// front (its active window) also tells where its text is from ([ScreenSource]).
pub mod screen_text_reader {
    use super::*;

    const SYSTEM_UI: &str = "com.android.systemui";

    /// Chrome's roles for what it gives no display: text, a <ruby>'s base and a <br>
    const INLINE_ROLES: [&str; 3] = ["staticText", "ruby", "lineBreak"];

    pub fn read(screen: &RawScreen) -> ScreenText {
        let mut found: Vec<Found> = Vec::new();
        let mut source = ScreenSourceCollector::new();
        let mut window_title: Option<&str> = None;
        let mut ignored: Vec<Box> = Vec::new();
        let label = screen.accessibility_button_label.as_deref();
        let whole = screen.windows.iter().fold(Box::default(), |acc, w| acc.union(&w.r#box));
        let short_side = whole.width().min(whole.height());
        // The windows above the one read now, which cover what's under them
        let mut above: Vec<Box> = Vec::new();
        // For each view found, the windows above its own
        let mut covered_by: Vec<Vec<Box>> = Vec::new();
        for window in &screen.windows {
            let system = window.window_type == RawWindow::TYPE_SYSTEM;
            let wb = window.r#box;
            // Android's accessibility button (floating, with Hiroi's icon) lists its features by
            // their labels, Hiroi's (Hiroi 拾い screen text) and others' (拡大): none of it is text
            // on screen. It's the system's window that has Hiroi's label.
            if system && label.is_some_and(|l| window.root.any(&|n: &RawNode| n.description.as_deref() == Some(l))) {
                ignored.push(wb);
                above.push(wb);
                continue;
            }
            // The status and navigation bars, thin and across the screen: OCR reads their icons
            // as text (20:06イb), so it leaves them out; their text (the clock) is read as any other.
            let bar = wb.width().min(wb.height()) <= short_side / 6 && wb.width().max(wb.height()) >= short_side;
            if system && window.package_name.as_deref() == Some(SYSTEM_UI) && bar {
                ignored.push(wb);
            }
            let app = window.active && window.window_type == RawWindow::TYPE_APPLICATION;
            if app {
                window_title = window.title.as_deref();
            }
            // An app's icons: OCR reads a symbol as a character (the back arrow as 个) and would draw it over the icon
            if !system {
                icons(&window.root, short_side, &mut ignored);
            }
            let first = found.len();
            let labels = Labels {
                in_window: !system,
                short_side,
            };
            let mut sections = Sections::default();
            collect(
                &window.root,
                &mut found,
                app.then_some(&mut source),
                false,
                &labels,
                &mut sections,
                false,
                None,
                None,
            );
            for _ in first..found.len() {
                covered_by.push(above.clone());
            }
            // The magnifier's frame is drawn around the screen, over nothing
            if window.window_type != RawWindow::TYPE_MAGNIFICATION_OVERLAY {
                above.push(wb);
            }
        }
        // A dialog's or a floating button's window hides the text under it, which a tap there
        // would otherwise find (the smallest box under it); the status bar, a list scrolled under it.
        let shown: Vec<Found> = found
            .iter()
            .zip(&covered_by)
            .filter_map(|(f, covers)| f.uncovered(covers))
            .collect();
        let blocks: Vec<ScreenBlock> = shown
            .iter()
            .map(|f| {
                if let Some(text) = &f.text {
                    let len = char_len(text);
                    ScreenBlock {
                        text: text.clone(),
                        bounds: f.r#box,
                        characters: f.characters.clone(),
                        selection: f.node.selection.clone().filter(|s| *s.end() < len),
                        rubies: f.node.ruby_reading().map(|r| Ruby::new(0, len, r)).into_iter().collect(),
                        cursor: f.node.cursor.filter(|&c| c <= len),
                        links: f.link.as_ref().map(|l| PageLink::new(0, len, l.clone())).into_iter().collect(),
                        anchor: f.anchor.clone(),
                        ..Default::default()
                    }
                } else {
                    let description = f.description.clone().unwrap();
                    let len = char_len(&description);
                    ScreenBlock {
                        links: f.link.as_ref().map(|l| PageLink::new(0, len, l.clone())).into_iter().collect(),
                        anchor: f.anchor.clone(),
                        description: true,
                        ..ScreenBlock::new(description, f.r#box)
                    }
                }
            })
            .collect();
        let mut groups: IndexMap<i64, Vec<usize>> = IndexMap::new();
        for (i, f) in shown.iter().enumerate() {
            let key = f.lines.map_or(-1 - i as i64, |l| l as i64);
            groups.entry(key).or_default().push(i);
        }
        let joined = groups
            .values()
            .flat_map(|group| {
                let placed = group
                    .iter()
                    .all(|&i| shown[i].node.extra(RawNode::CHROME_DISPLAY) == Some("inline-block"));
                join_lines(group.iter().map(|&i| blocks[i].clone()).collect(), placed)
            })
            .collect();
        ScreenText {
            blocks: joined,
            source: source.result(window_title),
            ignored,
        }
    }

    /// The boxes the overlay shows of `raw`: without invisible characters ([visible]), trimmed,
    /// only those with Japanese text, one per text and place, no containers that only repeat
    /// a box inside them, and a box per paragraph ([paragraphs]).
    pub fn boxes(raw: &[ScreenBlock]) -> Vec<ScreenBlock> {
        let trimmed: Vec<ScreenBlock> = raw
            .iter()
            .map(visible)
            .map(|b| {
                let lead = char_len(&b.text) - char_len(b.text.trim_start());
                ScreenBlock {
                    text: b.text.trim().to_string(),
                    text_offset: b.text_offset + lead,
                    ..b
                }
            })
            .filter(|b| b.has_japanese() && !b.bounds.is_empty())
            .collect();
        without_repeats(without_duplicates(trimmed))
            .iter()
            .flat_map(paragraphs::split)
            .collect()
    }

    /// `block` without the characters that show nothing ([japanese::is_invisible]), so a word can be
    /// looked up across them. What's left is its source text: its characters' positions,
    /// selection, cursor, furigana and links are where they were in that; a selection, furigana or
    /// link over nothing else goes.
    pub(crate) fn visible(block: &ScreenBlock) -> ScreenBlock {
        let text: Vec<char> = block.text.chars().collect();
        if !text.iter().any(|&c| japanese::is_invisible(c)) {
            return block.clone();
        }
        let kept: Vec<usize> = (0..text.len()).filter(|&i| !japanese::is_invisible(text[i])).collect();
        let offset = block.text_offset;
        // Where the character at `source` (or the cursor before it) is in what's left
        let at = |source: usize| -> usize {
            let i = source as i64 - offset as i64;
            let mut n = 0;
            while n < kept.len() && (kept[n] as i64) < i {
                n += 1;
            }
            n
        };
        // Those from `start` up to `end` (exclusive), if any, and all inside the text
        let range = |start: usize, end: usize| -> Option<RangeInclusive<usize>> {
            let (from, to) = (at(start), at(end));
            (from < to && start >= offset && end <= offset + text.len()).then(|| from..=to - 1)
        };
        ScreenBlock {
            text: kept.iter().map(|&i| text[i]).collect(),
            characters: block
                .characters
                .as_ref()
                .map(|cs| kept.iter().map(|&i| cs.get(offset + i).copied().flatten()).collect()),
            text_offset: 0,
            selection: block.selection.as_ref().and_then(|s| range(*s.start(), s.end() + 1)),
            cursor: block.cursor.filter(|c| (offset..=offset + text.len()).contains(c)).map(at),
            rubies: block
                .rubies
                .iter()
                .filter_map(|r| range(r.start, r.end).map(|k| Ruby::new(*k.start(), k.end() + 1, r.reading.clone())))
                .collect(),
            links: block
                .links
                .iter()
                .filter_map(|l| range(l.start, l.end).map(|k| PageLink::new(*k.start(), k.end() + 1, l.url.clone())))
                .collect(),
            ..block.clone()
        }
    }

    /// Every character in the same place, which is no answer: Chrome's before it has loaded them.
    pub fn placeholder(characters: Option<&[Option<BoxF>]>) -> bool {
        characters.is_some_and(|c| c.len() > 1 && c.iter().all(|x| *x == c[0]))
    }

    /// A view with text (or, for want of it, a description). Views that are the `lines` of one web
    /// page element share its number. `box` and `characters` are the view's, less what's covered.
    /// `link`: the address of the web page's link it's in; `anchor`: the HTML id of the heading it's under.
    #[derive(Clone)]
    struct Found<'a> {
        node: &'a RawNode,
        text: Option<String>,
        description: Option<String>,
        lines: Option<usize>,
        link: Option<String>,
        anchor: Option<String>,
        r#box: Box,
        characters: Option<Vec<Option<BoxF>>>,
    }

    impl<'a> Found<'a> {
        fn new(
            node: &'a RawNode,
            text: Option<&str>,
            description: Option<&str>,
            lines: Option<usize>,
            link: Option<&str>,
            anchor: Option<String>,
        ) -> Self {
            Found {
                node,
                text: text.map(str::to_string),
                description: description.map(str::to_string),
                lines,
                link: link.map(str::to_string),
                anchor,
                r#box: node.r#box,
                characters: node.characters.clone(),
            }
        }

        /// What of it `covers` leave to be seen: its box cut down ([uncovered]), and no position
        /// for a character whose middle is covered, which a tap there can't mean. None if
        /// nothing's left: the box, or every character it knew the position of.
        fn uncovered(&self, covers: &[Box]) -> Option<Found<'a>> {
            let b = uncovered(&self.r#box, covers)?;
            let characters: Option<Vec<Option<BoxF>>> = self.characters.as_ref().map(|cs| {
                cs.iter()
                    .map(|c| c.filter(|c| !covers.iter().any(|cover| cover.contains_point_f(c.center_x(), c.center_y()))))
                    .collect()
            });
            if let (Some(now), Some(before)) = (&characters, &self.characters)
                && before.iter().any(Option::is_some)
                && now.iter().all(Option::is_none)
            {
                return None;
            }
            Some(Found {
                r#box: b,
                characters,
                ..self.clone()
            })
        }
    }

    /// What's left to see of `box` under `covers`: None if one hides all of it; cut down to the
    /// rest where one covers it from side to side up to an edge (the status bar over the top of a
    /// paragraph), else as it is (a floating button over its corner, a band over its middle).
    pub(crate) fn uncovered(b: &Box, covers: &[Box]) -> Option<Box> {
        let mut rest = *b;
        for cover in covers {
            if !cover.intersects(&rest) {
                continue;
            }
            if cover.contains(&rest) {
                return None;
            }
            let across = cover.left <= rest.left && cover.right >= rest.right;
            let down = cover.top <= rest.top && cover.bottom >= rest.bottom;
            if across && cover.top <= rest.top {
                rest.top = cover.bottom;
            } else if across && cover.bottom >= rest.bottom {
                rest.bottom = cover.top;
            } else if down && cover.left <= rest.left {
                rest.left = cover.right;
            } else if down && cover.right >= rest.right {
                rest.right = cover.left;
            }
        }
        Some(rest)
    }

    /// Which descriptions to take, for want of text: none in the system's windows (the status
    /// bar's 電波状態:レベル3), and none that [is_label] says are only for screen readers.
    /// `short_side`: the screen's shorter side.
    struct Labels {
        in_window: bool,
        short_side: i32,
    }

    /// Whether `description` of `node` is only what a screen reader says, not text on screen: an
    /// icon's (the back arrow; Instagram's heart, いいね！, a small square button), or one that
    /// would have to be drawn huge to fill its view (Instagram's リール動画です。ダブルタップで再生… over
    /// the whole reel), as no text is.
    pub(crate) fn is_label(node: &RawNode, description: &str, short_side: i32) -> bool {
        if node.class_name.as_deref().is_some_and(|c| c.contains("Image")) {
            return true;
        }
        let b = node.r#box;
        let long = b.width().max(b.height());
        if node.clickable && long <= short_side / 7 && long * 2 <= b.width().min(b.height()) * 3 {
            return true;
        }
        largest_character(description, &b) > f64::from(short_side) / 10.0
    }

    /// Whether `node` is an icon: an image the app names for screen readers, small, about square
    /// and tapped (the back arrow, Share, Delete under a photo), whatever OCR would read in it
    /// being a symbol, not text. Not in a web page, whose images are pictures as any other.
    pub(crate) fn is_icon(node: &RawNode, short_side: i32) -> bool {
        let b = node.r#box;
        let long = b.width().max(b.height());
        node.visible
            && node.clickable
            && node.class_name.as_deref().is_some_and(|c| c.contains("Image") && c != "android.widget.Image")
            && node.shown_text().is_none_or(is_blank)
            && node.description.as_deref().is_some_and(|d| !is_blank(d))
            && !b.is_empty()
            && long <= short_side / 7
            && long * 2 <= b.width().min(b.height()) * 3
    }

    /// The [is_icon] views in `node` and what shows in it, not in a web page's
    fn icons(node: &RawNode, short_side: i32, out: &mut Vec<Box>) {
        if !node.visible || node.class_name.as_deref() == Some(ScreenSourceCollector::WEB_VIEW) {
            return;
        }
        if is_icon(node, short_side) {
            out.push(node.r#box);
        }
        for child in &node.children {
            icons(child, short_side, out);
        }
    }

    /// The biggest characters `text` could be drawn in to fit in `box`, in as many lines as
    /// that takes: square, a line apart, and half as wide outside Japanese (Latin letters, digits).
    pub(crate) fn largest_character(text: &str, b: &Box) -> f64 {
        let size: f64 = text
            .chars()
            .map(|c| {
                if c.is_whitespace() {
                    0.0
                } else if japanese::is_japanese(c) {
                    1.0
                } else {
                    0.5
                }
            })
            .sum();
        if size == 0.0 || b.is_empty() {
            return 0.0;
        }
        (1..=size.ceil() as i64)
            .map(|lines| {
                let lines = lines as f64;
                (f64::from(b.height()) / lines).min(f64::from(b.width()) / (size / lines).ceil())
            })
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// The section of a web page the views collected now are in: the HTML id of the last heading
    /// before them, as headings come in the page ([RawNode::heading_id]); None before the first, or
    /// after one without an id, whose section can't be linked to.
    #[derive(Default)]
    struct Sections {
        anchor: Option<String>,
    }

    /// `source`: the app in front's window, whose views also go there; `in_toolbar`: `node` is in its
    /// app bar; `labels`: which descriptions count; `sections`: the window's, which `node`'s section
    /// is in, as far as it's been read; `web`: it's in a web page; `lines`: it's a line of the
    /// element with that number; `link`: it's in a web page's link to that address.
    fn collect<'a>(
        node: &'a RawNode,
        out: &mut Vec<Found<'a>>,
        mut source: Option<&mut ScreenSourceCollector>,
        in_toolbar: bool,
        labels: &Labels,
        sections: &mut Sections,
        web: bool,
        lines: Option<usize>,
        link: Option<&str>,
    ) {
        if node.class_name.as_deref() == Some(ScreenSourceCollector::WEB_VIEW) {
            sections.anchor = None;
        }
        if web && node.is_heading() {
            sections.anchor = node.heading_id().map(str::to_string);
        }
        // Every address on the page tells what its address bar leaves out
        if web && let (Some(s), Some(url)) = (source.as_deref_mut(), node.extra(RawNode::CHROME_URL)) {
            s.address(url);
        }
        // A <br> among a paragraph's pieces is where its text breaks: Chrome says it's off
        // screen, as it's no wider than the cursor
        if lines.is_some() && is_line_break(node) {
            out.push(Found::new(node, Some("\n"), None, lines, link, sections.anchor.clone()));
            return;
        }
        // An element of a web page off screen can have what shows in it (see RawNode): not its
        // own text, but theirs
        if !node.visible {
            if web {
                for child in &node.children {
                    collect(child, out, source.as_deref_mut(), in_toolbar, labels, sections, true, None, None);
                }
            }
            return;
        }
        let in_web = web || node.class_name.as_deref() == Some(ScreenSourceCollector::WEB_VIEW);
        let in_link = node.link_url().or(link);
        let text = node.shown_text();
        // A link around an image named after its file is described by that name too
        let description = node.description.as_deref().filter(|d| {
            labels.in_window
                && !is_label(node, d, labels.short_side)
                && !node.any(&|n: &RawNode| n.text.as_deref() == Some(*d) && n.shown_text().is_none())
        });
        let blank = |s: Option<&str>| s.is_none_or(is_blank);
        let has_text = !blank(text) || !blank(description);
        // Chrome reports a block's lines as nodes of their own when the page sets each line
        // apart, as mokuro's speech bubbles do: one text-less node with only lines in it. It
        // also cuts a paragraph into pieces around each <ruby> (今日は, 漢字, を…), and a link
        // among them is a node with its own pieces in it, which are the paragraph's too. An
        // element with blocks in it as well has each run of pieces in a line between them as a
        // paragraph's (an Anki card's word, <ruby>聞</ruby>こえる, before the <div> of its meaning).
        let pieces = in_web && blank(text) && !node.children.is_empty() && node.children.iter().all(is_piece);
        let child_lines = if pieces && lines.is_some() {
            lines
        } else if pieces && node.children.len() > 1 {
            Some(out.len())
        } else {
            None
        };
        // A link's description only repeats its pieces' text
        if has_text && child_lines.is_none() {
            let anchor = sections.anchor.clone().filter(|_| in_web);
            out.push(Found::new(node, text.filter(|t| !is_blank(t)), description, lines, in_link, anchor));
        }
        let mut toolbar = in_toolbar;
        if let Some(s) = source.as_deref_mut() {
            let view = SourceNode {
                class_name: node.class_name.clone(),
                view_id: node
                    .view_id
                    .as_deref()
                    .map(|id| id.split_once(":id/").map_or(id, |(_, after)| after).to_string()),
                text: node.text.clone(),
                description: node.description.clone(),
                state: node.state.clone(),
                r#box: node.r#box,
                editable: node.editable,
                hint: node.hint,
            };
            toolbar = in_toolbar || s.toolbar(&view);
            s.visit(&view, toolbar);
        }
        let runs = in_web && blank(text) && !pieces;
        let mut run: Option<usize> = None;
        for child in &node.children {
            let in_run = runs && is_piece(child) && in_line(child);
            if !in_run {
                run = None;
            } else if run.is_none() {
                run = Some(out.len());
            }
            collect(
                child,
                out,
                source.as_deref_mut(),
                toolbar,
                labels,
                sections,
                in_web,
                if runs { run } else { child_lines },
                in_link,
            );
        }
    }

    /// A web page's <br>
    fn is_line_break(node: &RawNode) -> bool {
        node.extra(RawNode::CHROME_ROLE) == Some("lineBreak") && node.children.is_empty()
    }

    /// Set in a line: text, a <ruby>, a <br>, or an element displayed inline (a <span>, a link), not a block or a table's cell
    fn in_line(node: &RawNode) -> bool {
        node.extra(RawNode::CHROME_ROLE).is_some_and(|r| INLINE_ROLES.contains(&r))
            || node.extra(RawNode::CHROME_DISPLAY).is_some_and(|d| d.starts_with("inline"))
    }

    /// Plain text with nothing in it: not a link, a button or a field
    fn is_line(node: &RawNode) -> bool {
        node.visible && node.children.is_empty() && node.shown_text().is_some_and(|t| !is_blank(t)) && !node.clickable && !node.editable
    }

    /// A line, or a link or an element in a line (<sup>, <span>) with only pieces in it (its text
    /// is theirs): Wikipedia's [28] is a link in a <sup>, its [, 28 and ] in a <span>. Also such a
    /// line or element scrolled off screen, with nothing in it captured: the rest of a paragraph
    /// that runs on past the screen's edge. And a <br> between them.
    fn is_piece(node: &RawNode) -> bool {
        let display = node.extra(RawNode::CHROME_DISPLAY);
        let text_blank = node.shown_text().is_none_or(is_blank);
        is_line(node)
            || is_line_break(node)
            || (!node.visible && node.children.is_empty() && (display == Some("inline") || !text_blank))
            || (node.visible
                && (node.clickable || display == Some("inline"))
                && !node.editable
                && text_blank
                && !node.children.is_empty()
                && node.children.iter().all(is_piece))
    }

    /// Joins the `lines` of one element into a block, if they read on from each other ([reads_on]):
    /// each line within three quarters of a character of the next (the next column of a bubble, the
    /// next row; mokuro sets a column in a smaller font where it's narrower), so paragraphs, a line
    /// apart, stay apart. If none knows where its characters are, they stay as they are.
    ///
    /// Lines the page `placed` one by one (each an inline-block) are where the page put them, as
    /// mokuro's reader puts each line of a bubble where it found it in the picture: those are a
    /// block by the page's own reckoning, a character and a half apart at most, as a scan's columns
    /// can be (お and 来てるな of one bubble, 0.8 characters apart).
    ///
    /// Chrome may not have loaded where some pieces' characters are by the time the capture stops
    /// waiting (a Jitendex example sentence's もっと and べきです。 around its <ruby>, the first time
    /// it's on screen): those pieces still join, each with its characters spread over its box
    /// ([estimated]), so a word across pieces (果物) isn't cut.
    ///
    /// A <br>'s line break among them is in the text, but not where the lines are: Chrome puts it
    /// anywhere in the element. Without the lines around it, it goes.
    fn join_lines(lines: Vec<ScreenBlock>, placed: bool) -> Vec<ScreenBlock> {
        let shown: Vec<&ScreenBlock> = lines.iter().filter(|l| !is_blank(&l.text)).collect();
        if shown.len() < 2 {
            return shown.into_iter().cloned().collect();
        }
        let known: Vec<BoxF> = shown
            .iter()
            .flat_map(|b| b.characters.iter().flatten().flatten().copied())
            .collect();
        if known.is_empty() {
            return shown.into_iter().cloned().collect();
        }
        let mut sizes: Vec<f32> = known.iter().map(|b| b.width().min(b.height())).collect();
        sizes.sort_by(f32::total_cmp);
        let size = sizes[known.len() / 2];
        let slack = if placed { size * 3.0 / 2.0 } else { size * 3.0 / 4.0 };
        if !shown
            .windows(2)
            .all(|w| reads_on(&w[0].bounds.to_box_f(), &w[1].bounds.to_box_f(), slack))
        {
            return shown.into_iter().cloned().collect();
        }
        let mut text = String::new();
        let mut text_len = 0usize;
        let mut joined: Vec<Option<BoxF>> = Vec::new();
        let mut selection: Option<RangeInclusive<usize>> = None;
        let mut rubies: Vec<Ruby> = Vec::new();
        let mut links: Vec<PageLink> = Vec::new();
        let mut bounds = shown[0].bounds;
        for piece in &lines {
            if is_blank(&piece.text) {
                let n = char_len(&piece.text);
                text.push_str(&piece.text);
                text_len += n;
                joined.extend(std::iter::repeat_n(None, n));
                continue;
            }
            let line = if piece.characters.is_none() && piece.has_japanese() {
                estimated(piece, size)
            } else {
                piece.clone()
            };
            let first = line.text.chars().next().unwrap();
            // A space only between two words in Latin script, never inside Japanese
            if let Some(last) = text.chars().next_back()
                && is_letter_or_digit(last)
                && is_letter_or_digit(first)
                && !japanese::is_japanese(last)
                && !japanese::is_japanese(first)
            {
                text.push(' ');
                text_len += 1;
                joined.push(None);
            }
            // The first selected: a selection is in one view
            if selection.is_none() {
                selection = line.selection.as_ref().map(|s| s.start() + text_len..=s.end() + text_len);
            }
            rubies.extend(
                line.rubies
                    .iter()
                    .map(|r| Ruby::new(r.start + text_len, r.end + text_len, r.reading.clone())),
            );
            links.extend(
                line.links
                    .iter()
                    .map(|l| PageLink::new(l.start + text_len, l.end + text_len, l.url.clone())),
            );
            let n = char_len(&line.text);
            text.push_str(&line.text);
            joined.extend((0..n).map(|i| line.characters.as_ref().and_then(|c| c.get(i).copied().flatten())));
            text_len += n;
            bounds = bounds.union(&line.bounds);
        }
        vec![ScreenBlock {
            characters: Some(joined),
            selection,
            rubies,
            links,
            anchor: shown[0].anchor.clone(),
            ..ScreenBlock::new(text, bounds)
        }]
    }

    /// Whether `b` reads on from `a`, `slack` apart at most: they touch, given the slack (the next
    /// piece of a row, the next column of a bubble), or `b` starts the next row, wherever on it, as
    /// a wrapped paragraph's does after a <ruby> at the end of a row (a centred one's further left
    /// than that ruby): just under `a`, starting left of it. Likewise the next column: just left
    /// of `a`, starting higher up.
    pub(crate) fn reads_on(a: &BoxF, b: &BoxF, slack: f32) -> bool {
        a.outset(slack).intersects(b)
            || ((b.top - a.bottom).abs() <= slack && b.left < a.left)
            || ((a.left - b.right).abs() <= slack && b.top < a.top)
    }

    /// `line` with where its characters would be if it's one line (`size`: a character's, as the
    /// others' are): its box shared out along its length, a share for each full-width character
    /// (kana, kanji, 。, Ｃ), half one for others (Latin letters, digits, ｶﾅ), a quarter for a space.
    /// A line that wraps (its box two lines high) keeps not knowing, as it's unknown where it breaks.
    pub(crate) fn estimated(line: &ScreenBlock, size: f32) -> ScreenBlock {
        let b = line.bounds.to_box_f();
        if b.width().min(b.height()) >= size * 2.0 {
            return line.clone();
        }
        let shares: Vec<f32> = line
            .text
            .chars()
            .map(|c| {
                if matches!(c, '\u{3000}'..='\u{30FF}' | '\u{FF01}'..='\u{FF60}') || (japanese::is_japanese(c) && !matches!(c, 'ｦ'..='ﾟ'))
                {
                    1.0
                } else if c.is_whitespace() {
                    0.25
                } else {
                    0.5
                }
            })
            .collect();
        let total: f32 = shares.iter().sum();
        if total <= 0.0 {
            return line.clone();
        }
        // A column at least two characters long; a short piece is taken as a row's
        let vertical = b.height() >= size * 2.0;
        let length = if vertical { b.height() } else { b.width() };
        let mut at = 0f32;
        let characters = shares
            .iter()
            .map(|share| {
                let from = at;
                at += length * share / total;
                Some(if vertical {
                    BoxF::new(b.left, b.top + from, b.right, b.top + at)
                } else {
                    BoxF::new(b.left + from, b.top, b.left + at, b.bottom)
                })
            })
            .collect();
        ScreenBlock {
            characters: Some(characters),
            ..line.clone()
        }
    }

    /// One box per text and place: the first, or the first that knows where its characters are
    /// (a web page's link has its text as a description, the text node inside it the positions),
    /// with the selection and links of either.
    fn without_duplicates(blocks: Vec<ScreenBlock>) -> Vec<ScreenBlock> {
        let mut kept: IndexMap<(String, Box), ScreenBlock> = IndexMap::new();
        for block in blocks {
            let key = (block.text.clone(), block.bounds);
            match kept.get(&key) {
                None => {
                    kept.insert(key, block);
                }
                Some(other) if other.characters.is_none() && block.characters.is_some() => {
                    let selection = block.selection.clone().or_else(|| other.selection.clone());
                    let links = if block.links.is_empty() {
                        other.links.clone()
                    } else {
                        block.links.clone()
                    };
                    kept.insert(key, ScreenBlock { selection, links, ..block });
                }
                Some(other) if other.selection.is_none() && block.selection.is_some() => {
                    let replaced = ScreenBlock {
                        selection: block.selection,
                        ..other.clone()
                    };
                    kept.insert(key, replaced);
                }
                Some(_) => {}
            }
        }
        kept.into_values().collect()
    }

    /// Drops containers that only repeat the text of a box inside them (a toolbar around its
    /// title, a link around its text); of two in the same place, the one without character positions.
    fn without_repeats(blocks: Vec<ScreenBlock>) -> Vec<ScreenBlock> {
        let drop: Vec<bool> = blocks
            .iter()
            .enumerate()
            .map(|(o, outer)| {
                blocks.iter().enumerate().any(|(i, inner)| {
                    i != o
                        && inner.text == outer.text
                        && outer.bounds.contains(&inner.bounds)
                        && (outer.bounds != inner.bounds || (outer.characters.is_none() && inner.characters.is_some()))
                })
            })
            .collect();
        blocks.into_iter().zip(drop).filter(|(_, d)| !d).map(|(b, _)| b).collect()
    }
}

#[cfg(test)]
#[path = "screen_text_reader_tests.rs"]
mod screen_text_reader_tests;

#[cfg(test)]
#[path = "mokuro_reader_tests.rs"]
mod mokuro_reader_tests;

#[cfg(test)]
#[path = "saved_screen_fixtures_tests.rs"]
mod saved_screen_fixtures_tests;
