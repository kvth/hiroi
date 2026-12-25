//! Port of the Kotlin core's `ScreenSource.kt`.

use std::sync::LazyLock;

use regex::Regex;

use crate::address_bar;

/// A rectangle on the screen, in pixels; its operations work as Android's Rect's
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Box {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Box {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Box { left, top, right, bottom }
    }

    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub fn area(&self) -> i64 {
        i64::from(self.width().max(0)) * i64::from(self.height().max(0))
    }

    pub fn is_empty(&self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    /// Kotlin's `contains(x: Int, y: Int)`
    pub fn contains_point(&self, x: i32, y: i32) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    /// Kotlin's `contains(x: Float, y: Float)`
    pub fn contains_point_f(&self, x: f32, y: f32) -> bool {
        x >= self.left as f32 && x < self.right as f32 && y >= self.top as f32 && y < self.bottom as f32
    }

    /// Whether `other` is inside this box; an empty box has nothing inside
    pub fn contains(&self, other: &Box) -> bool {
        !self.is_empty() && self.left <= other.left && self.top <= other.top && self.right >= other.right && self.bottom >= other.bottom
    }

    /// Whether the two overlap; touching edges don't
    pub fn intersects(&self, other: &Box) -> bool {
        self.left < other.right && other.left < self.right && self.top < other.bottom && other.top < self.bottom
    }

    /// The box around both; an empty one adds nothing
    pub fn union(&self, other: &Box) -> Box {
        if other.is_empty() {
            *self
        } else if self.is_empty() {
            *other
        } else {
            Box::new(
                self.left.min(other.left),
                self.top.min(other.top),
                self.right.max(other.right),
                self.bottom.max(other.bottom),
            )
        }
    }

    pub fn to_box_f(&self) -> BoxF {
        BoxF::new(self.left as f32, self.top as f32, self.right as f32, self.bottom as f32)
    }
}

/// A rectangle on the screen in fractional pixels, as apps say where their characters are; as Android's RectF
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BoxF {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl BoxF {
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        BoxF { left, top, right, bottom }
    }

    pub fn width(&self) -> f32 {
        self.right - self.left
    }

    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }

    pub fn center_x(&self) -> f32 {
        (self.left + self.right) / 2.0
    }

    pub fn center_y(&self) -> f32 {
        (self.top + self.bottom) / 2.0
    }

    /// Whether the two overlap; touching edges don't
    pub fn intersects(&self, other: &BoxF) -> bool {
        self.left < other.right && other.left < self.right && self.top < other.bottom && other.top < self.bottom
    }

    /// `by` bigger on every side
    pub fn outset(&self, by: f32) -> BoxF {
        BoxF::new(self.left - by, self.top - by, self.right + by, self.bottom + by)
    }
}

/// What the screen showed about where its text is from, besides the text: the page or book's
/// `title` for {document-title}, the page's `url` read off the address bar for {url}, where the
/// `pictures` are for {screenshot-picture}, and where a video was (`playback_time`) for {playback-time}.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScreenSource {
    pub title: Option<String>,
    pub url: Option<String>,
    pub pictures: Vec<Box>,
    pub playback_time: Option<String>,
}

impl ScreenSource {
    /// The picture the text in `area` is on (the manga page, a panel): the smallest one around its
    /// middle that's no smaller than it, so not an icon next to it. Without an area (all boxes),
    /// the biggest picture. None if there's none.
    pub fn picture_around(&self, area: Option<&Box>) -> Option<Box> {
        let Some(area) = area else {
            // The first of the biggest, as Kotlin's maxByOrNull
            let mut best: Option<Box> = None;
            for p in &self.pictures {
                if best.is_none_or(|b| p.area() > b.area()) {
                    best = Some(*p);
                }
            }
            return best;
        };
        let x = (area.left + area.right) / 2;
        let y = (area.top + area.bottom) / 2;
        self.pictures
            .iter()
            .filter(|p| p.contains_point(x, y) && p.area() >= area.area())
            .min_by_key(|p| p.area())
            .copied()
    }
}

/// A view of the app the text is from, as the accessibility tree or the assistant's view
/// structure has it: `view_id` is its ID's name without the package ("url_bar"); `hint`: its
/// text is only the hint of an empty field.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SourceNode {
    pub class_name: Option<String>,
    pub view_id: Option<String>,
    pub text: Option<String>,
    pub description: Option<String>,
    /// What a control says about its state (a seek bar's position, on Android 11 and later)
    pub state: Option<String>,
    pub r#box: Box,
    pub editable: bool,
    pub hint: bool,
}

/// Makes a [ScreenSource] from the views of the app the text is from, each `visit`ed before its
/// children; `in_toolbar` if it's inside a view `toolbar` said is one.
#[derive(Debug, Clone, Default)]
pub struct ScreenSourceCollector {
    web_title: Option<String>,
    toolbar_title: Option<String>,
    address_bar: Option<String>,
    links: Vec<String>,
    pictures: Vec<Box>,
    position_time: Option<String>,
    seek_bar_time: Option<String>,
    elapsed_time: Option<String>,
}

/// Java's `^[\w$]+(\.[\w$]+)+$`, its `\w` being ASCII's
static CLASS_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_$]+(\.[A-Za-z0-9_$]+)+$").unwrap());

impl ScreenSourceCollector {
    pub const WEB_VIEW: &'static str = "android.webkit.WebView";

    /// App bars' IDs: Material's and AppCompat's toolbar, the framework's action bar, and titles in them
    pub const TOOLBAR_IDS: [&'static str; 3] = ["toolbar", "action_bar", "toolbar_title"];

    /// Video players' elapsed time: ExoPlayer's and Media3's (most players on Android), VLC's
    pub const PLAYER_POSITION_IDS: [&'static str; 2] = ["exo_position", "player_overlay_time"];

    const MAX_PICTURES: usize = 500;
    const MAX_LINKS: usize = 2000;

    pub fn new() -> Self {
        Self::default()
    }

    /// Whether `node` is an app bar, whose first text is the title of what's open (a book, an episode)
    pub fn toolbar(&self, node: &SourceNode) -> bool {
        node.view_id.as_deref().is_some_and(|id| Self::TOOLBAR_IDS.contains(&id))
    }

    pub fn visit(&mut self, node: &SourceNode, in_toolbar: bool) {
        let text = node.text.as_deref().map(str::trim).filter(|t| !t.is_empty() && !node.hint);
        let description = node.description.as_deref().map(str::trim).filter(|d| !d.is_empty());
        let class_name = node.class_name.as_deref().unwrap_or("");
        let view_id = node.view_id.as_deref();
        // A browser's page (Chrome's, or a WebView in an app) is named after its <title>
        if class_name == Self::WEB_VIEW && self.web_title.is_none() {
            self.web_title = text.or(description).map(str::to_string);
        }
        if in_toolbar
            && self.toolbar_title.is_none()
            && !node.editable
            && let Some(t) = text
        {
            self.toolbar_title = Some(t.to_string());
        }
        if view_id.is_some_and(|id| address_bar::VIEW_IDS.contains(&id))
            && self.address_bar.is_none()
            && let Some(t) = text.filter(|t| address_bar::url(t).is_some())
        {
            self.address_bar = Some(t.to_string());
        }
        if class_name.contains("Image")
            && !class_name.contains("Button")
            && self.pictures.len() < Self::MAX_PICTURES
            && node.r#box.area() > 0
        {
            self.pictures.push(node.r#box);
        }
        if view_id.is_some_and(|id| Self::PLAYER_POSITION_IDS.contains(&id))
            && self.position_time.is_none()
            && let Some(t) = text
        {
            self.position_time = playback_time::first(t);
        }
        if (class_name.contains("SeekBar") || class_name.contains("Slider")) && self.seek_bar_time.is_none() {
            self.seek_bar_time = [description, node.state.as_deref(), text]
                .into_iter()
                .flatten()
                .find_map(playback_time::first);
        }
        if self.elapsed_time.is_none()
            && let Some(t) = text
        {
            self.elapsed_time = playback_time::elapsed_of_total(t);
        }
    }

    /// An address on the page (`url`: a link's, an image's), shown or not: they say what the
    /// address bar leaves out of the page's own ([address_bar::url_with_links]).
    pub fn address(&mut self, url: &str) {
        if self.links.len() < Self::MAX_LINKS {
            self.links.push(url.to_string());
        }
    }

    /// What was found, with the app window's `window_title` as the title if the views had none
    pub fn result(&self, window_title: Option<&str>) -> ScreenSource {
        ScreenSource {
            title: [self.web_title.as_deref(), self.toolbar_title.as_deref(), window_title]
                .into_iter()
                .find_map(Self::title),
            url: self
                .address_bar
                .as_deref()
                .and_then(|bar| address_bar::url_with_links(bar, &self.links)),
            pictures: self.pictures.clone(),
            playback_time: self
                .position_time
                .clone()
                .or_else(|| self.seek_bar_time.clone())
                .or_else(|| self.elapsed_time.clone()),
        }
    }

    /// `candidate` if it's a title: not an activity's class name or an address, which windows and pages without one show
    fn title(candidate: Option<&str>) -> Option<String> {
        let t = candidate?.trim();
        (!t.is_empty() && !CLASS_NAME.is_match(t) && address_bar::url(t).is_none()).then(|| t.to_string())
    }
}

/// Where a video (or audio) was, read from its player's controls
pub mod playback_time {
    /// The ends of a time (12:34 or 1:02:03) starting at `i` of `c`, as Kotlin's
    /// `(?<![\d:])(\d{1,2}:)?\d{1,2}:\d{2}(?![\d:])` matches there (the regex crate has no
    /// lookaround), in the order its backtracking tries them.
    fn time_ends(c: &[char], i: usize) -> Vec<usize> {
        let digit = |k: usize| c.get(k).is_some_and(|ch| ch.is_ascii_digit());
        let colon = |k: usize| c.get(k) == Some(&':');
        let free = |k: usize| !c.get(k).is_some_and(|ch| ch.is_ascii_digit() || *ch == ':');
        if i > 0 && !free(i - 1) {
            return Vec::new();
        }
        // \d{1,2}, greedy: the longer first
        let digits = |k: usize| -> Vec<usize> {
            let mut out = Vec::new();
            if digit(k) && digit(k + 1) {
                out.push(k + 2);
            }
            if digit(k) {
                out.push(k + 1);
            }
            out
        };
        // \d{1,2}:\d{2}(?![\d:]) from k
        let rest = |k: usize| -> Vec<usize> {
            digits(k)
                .into_iter()
                .filter(|&m| colon(m) && digit(m + 1) && digit(m + 2) && free(m + 3))
                .map(|m| m + 3)
                .collect()
        };
        let mut ends = Vec::new();
        for g in digits(i) {
            if colon(g) {
                ends.extend(rest(g + 1));
            }
        }
        ends.extend(rest(i));
        ends
    }

    /// The first time (12:34 or 1:02:03) in `text`: a seek bar's "12:34 of 23:40" or the elapsed time's "12:34"
    pub fn first(text: &str) -> Option<String> {
        let c: Vec<char> = text.chars().collect();
        (0..c.len()).find_map(|i| time_ends(&c, i).first().map(|&end| c[i..end].iter().collect()))
    }

    /// Java's `\s`
    fn is_space(c: char) -> bool {
        matches!(c, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r')
    }

    /// The elapsed time from text that's just "elapsed / total", as players show it: "12:34 / 23:40"
    pub fn elapsed_of_total(text: &str) -> Option<String> {
        // ^\s*(TIME)\s*/\s*TIME\s*$
        let c: Vec<char> = text.chars().collect();
        let skip = |mut k: usize| {
            while k < c.len() && is_space(c[k]) {
                k += 1;
            }
            k
        };
        let start = skip(0);
        for end in time_ends(&c, start) {
            let slash = skip(end);
            if c.get(slash) != Some(&'/') {
                continue;
            }
            let second = skip(slash + 1);
            if time_ends(&c, second).into_iter().any(|e| skip(e) == c.len()) {
                return Some(c[start..end].iter().collect());
            }
        }
        None
    }
}

#[cfg(test)]
#[path = "screen_source_tests.rs"]
mod tests;
