//! Port of the Kotlin core's `share/ShareTarget.kt`.

use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::{Value, json};

use crate::org_json::opt_string;

/// Somewhere to send text from the panel: `type_` "url" opens `url` with the text in it (in the
/// browser, or the app that handles those links: DeepL's, ChatGPT's, …), "app" sends it to one
/// app (its activity in `url`, taking `action`: Android's share or "process text"). `template`
/// is what's sent, e.g. a prompt around the text.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ShareTarget {
    pub type_: String,
    pub name: String,
    pub url: String,
    pub template: String,
    pub action: String,
}

pub const TEXT: &str = "{text}";

const EXPLAIN: &str = "Explain this Japanese text in {language}: its meaning, vocabulary and grammar.\n\n{text}";

static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{(text|target)\}").unwrap());

impl ShareTarget {
    /// A target with Kotlin's defaults: no url, the text as it is, no action
    pub fn new(type_: &str, name: &str) -> Self {
        ShareTarget {
            type_: type_.into(),
            name: name.into(),
            url: String::new(),
            template: TEXT.into(),
            action: String::new(),
        }
    }

    pub fn with_url(mut self, url: &str) -> Self {
        self.url = url.into();
        self
    }

    pub fn with_template(mut self, template: &str) -> Self {
        self.template = template.into();
        self
    }

    pub fn with_action(mut self, action: &str) -> Self {
        self.action = action.into();
        self
    }

    pub fn to_json(&self) -> Value {
        json!({"type": self.type_, "name": self.name, "url": self.url, "template": self.template, "action": self.action})
    }

    /// What's sent: `template` with {text} and {language} (the translation language's name) filled in.
    pub fn message(&self, text: &str, language: &str) -> String {
        let template = if crate::screen_text::is_blank(&self.template) {
            TEXT
        } else {
            &self.template
        };
        template.replace(TEXT, text).replace("{language}", language)
    }

    /// The URL to open: {text} is the [message](Self::message), {target} the translation
    /// language's code; both URL-encoded.
    pub fn link(&self, text: &str, target_code: &str, language: &str) -> String {
        PLACEHOLDER
            .replace_all(self.url.trim(), |m: &Captures| {
                encode(&if &m[1] == "text" {
                    self.message(text, language)
                } else {
                    target_code.to_string()
                })
            })
            .into_owned()
    }

    /// The target in `o`; None without a "type" (where org.json's `getString` throws)
    pub fn from_json(o: &Value) -> Option<Self> {
        let type_ = o.get("type")?.as_str()?;
        let template = match o.get("template") {
            None | Some(Value::Null) => TEXT.to_string(),
            Some(_) => opt_string(o, "template"),
        };
        Some(ShareTarget {
            type_: type_.into(),
            name: opt_string(o, "name"),
            url: opt_string(o, "url"),
            template: if template.is_empty() { TEXT.into() } else { template },
            action: opt_string(o, "action"),
        })
    }
}

/// Percent-encoding for any part of a URL (also the fragment DeepL reads): spaces as %20, / as %2F.
pub fn encode(value: &str) -> String {
    url_encoder_encode(value).replace('+', "%20")
}

/// Java's `URLEncoder.encode(value, "UTF-8")`: letters, digits and `.-*_` as they are, a space as
/// `+`, every other byte of the UTF-8 as `%XX`. Public for the other ports that use URLEncoder.
pub fn url_encoder_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'*' | b'_' => out.push(char::from(b)),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Ready-made targets to add (the user can change any of them).
pub static PRESETS: LazyLock<Vec<ShareTarget>> = LazyLock::new(|| {
    vec![
        ShareTarget::new("url", "DeepL").with_url("https://www.deepl.com/translator#ja/{target}/{text}"),
        ShareTarget::new("url", "Google Translate").with_url("https://translate.google.com/?sl=ja&tl={target}&text={text}&op=translate"),
        ShareTarget::new("url", "ChatGPT")
            .with_url("https://chatgpt.com/?q={text}")
            .with_template(EXPLAIN),
        ShareTarget::new("url", "Claude")
            .with_url("https://claude.ai/new?q={text}")
            .with_template(EXPLAIN),
        ShareTarget::new("url", "Jisho").with_url("https://jisho.org/search/{text}"),
        ShareTarget::new("url", "Google").with_url("https://www.google.com/search?q={text}"),
    ]
});

/// What the list starts with
pub fn defaults() -> Vec<ShareTarget> {
    vec![PRESETS[0].clone(), PRESETS[2].clone()]
}

#[cfg(test)]
#[path = "share_target_tests.rs"]
mod tests;
