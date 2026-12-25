//! The app's texts (its strings.xml, built in), so the results say what they say on the phone (the
//! Kotlin app's Texts.kt). A [LookupText] is the string of its name in lower case.

use std::collections::HashMap;
use std::sync::LazyLock;

use hiroi_core::lookup_session::{LookupText, TextArg};

const STRINGS_XML: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../app/src/main/res/values/strings.xml"));

static STRINGS: LazyLock<HashMap<String, String>> = LazyLock::new(|| parse(STRINGS_XML));

/// Each `<string name="…">` of a resources file and its text (as the DOM's textContent: tags
/// left out, entities and CDATA read), unescaped as Android reads it
fn parse(xml: &str) -> HashMap<String, String> {
    let mut strings = HashMap::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<string") {
        rest = &rest[start + "<string".len()..];
        // `<string-array` and the like are other elements
        if !rest.starts_with([' ', '\t', '\n', '\r', '>']) {
            continue;
        }
        let Some(tag_end) = rest.find('>') else { break };
        let attributes = &rest[..tag_end];
        rest = &rest[tag_end + 1..];
        if attributes.ends_with('/') {
            continue;
        }
        let Some(end) = close_of(rest) else { break };
        let content = &rest[..end];
        rest = &rest[end + "</string>".len()..];
        if let Some(name) = attribute(attributes, "name") {
            strings.insert(name, unescape(&text_content(content)));
        }
    }
    strings
}

/// Where `</string>` is, CDATA sections passed over
fn close_of(content: &str) -> Option<usize> {
    let mut at = 0;
    loop {
        let next_close = content[at..].find("</string>")? + at;
        match content[at..].find("<![CDATA[").map(|it| it + at) {
            Some(cdata) if cdata < next_close => at = content[cdata..].find("]]>")? + cdata + 3,
            _ => return Some(next_close),
        }
    }
}

fn attribute(attributes: &str, name: &str) -> Option<String> {
    let at = attributes.find(&format!("{name}=\""))? + name.len() + 2;
    let end = attributes[at..].find('"')? + at;
    Some(entities(&attributes[at..end]))
}

/// The text of an element's content: CDATA as it is, tags left out, entities read
fn text_content(content: &str) -> String {
    let mut out = String::new();
    let mut rest = content;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("<![CDATA[") {
            let end = after.find("]]>").unwrap_or(after.len());
            out.push_str(&after[..end]);
            rest = after.get(end + 3..).unwrap_or("");
        } else if rest.starts_with('<') {
            let end = rest.find('>').map_or(rest.len(), |it| it + 1);
            rest = &rest[end..];
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            out.push_str(&entities(&rest[..end]));
            rest = &rest[end..];
        }
    }
    out
}

fn entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';').filter(|it| *it <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => name
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|it| it.parse().ok()))
                .and_then(char::from_u32),
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// As Android reads a string resource: without the quotes around it, with \n, \' and \" as what they stand for
pub fn unescape(text: &str) -> String {
    let trimmed = text.trim();
    let trimmed = if trimmed.chars().count() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    };
    let mut out = String::with_capacity(trimmed.len());
    let mut chars = trimmed.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some(&next)) => {
                chars.next();
                out.push(match next {
                    'n' => '\n',
                    't' => '\t',
                    other => other,
                });
            }
            _ => out.push(c),
        }
    }
    out
}

/// The string `name` with `args` put in (Java's `String.format`); the name if there's none, the
/// text as it is if the arguments don't fit it
pub fn get(name: &str, args: &[TextArg]) -> String {
    let Some(text) = STRINGS.get(name) else {
        return name.to_owned();
    };
    if args.is_empty() {
        return text.clone();
    }
    format(text, args).unwrap_or_else(|| text.clone())
}

pub fn lookup(text: LookupText, args: &[TextArg]) -> String {
    get(&text.name().to_lowercase(), args)
}

/// Java's `String.format` for what Android's strings have: `%s`, `%d`, `%1$s`, `%.1f`, `%%`.
/// None where Java would throw (a missing argument, text for `%d`).
pub fn format(text: &str, args: &[TextArg]) -> Option<String> {
    let mut out = String::with_capacity(text.len() + 16);
    let mut next = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut spec = String::new();
        let conversion = loop {
            let c = chars.next()?;
            if c.is_ascii_alphabetic() || c == '%' {
                break c;
            }
            spec.push(c);
        };
        if conversion == '%' {
            out.push('%');
            continue;
        }
        let (index, precision) = match spec.split_once('$') {
            Some((n, rest)) => (n.parse::<usize>().ok()?.checked_sub(1)?, rest.to_owned()),
            None => {
                next += 1;
                (next - 1, spec)
            }
        };
        let arg = args.get(index)?;
        let precision: Option<usize> = match precision.strip_prefix('.') {
            Some(p) => Some(p.parse().ok()?),
            None if precision.is_empty() => None,
            None => return None,
        };
        match (conversion, arg) {
            ('s', arg) => out.push_str(&arg.to_string()),
            ('d', TextArg::Number(n)) => out.push_str(&n.to_string()),
            ('f', TextArg::Number(n)) => out.push_str(&format!("{:.*}", precision.unwrap_or(6), *n as f64)),
            _ => return None,
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_lookup_text_has_the_apps_string() {
        use LookupText::*;
        let all = [
            SearchPreparingSuffix,
            SectionJapanese,
            SectionMeaning,
            SectionDidYouMean,
            SectionCompletions,
            SectionTypedAndCompletions,
            NoMatch,
            SearchMeaningUnavailable,
            NoDictionaries,
            NoEnabledDictionaries,
            NotJapanese,
            LookupFailed,
            AudioNoTts,
            AudioMenuNone,
            AudioMenuTitle,
            AnkiInDeck,
            AnkiUnreachable,
            AnkiDuplicate,
            AnkiOverwrite,
            AnkiAddAgain,
            AnkiOpenNotes,
            AnkiContextOne,
            AnkiContexts,
            AnkiContextsDetails,
            AnkiNoContext,
            AnkiOtherForms,
            AnkiOpen,
            AnkiOverwriting,
            AnkiReplace,
            AnkiReplacing,
            AnkiReplaced,
            AnkiAdding,
            AnkiTemplateErrors,
            DedupUpdateFailedToast,
            DedupUpdatedToast,
            DedupChangedToast,
            AnkiOverwritten,
            AnkiAdded,
            AnkiAdd,
            AnkiAddFailed,
            AnkiCardOf,
            CommentTitle,
            CommentHint,
        ];
        for text in all {
            assert_ne!(lookup(text, &[]), text.name().to_lowercase(), "{text:?}");
        }
        assert_eq!(lookup(NoMatch, &[]), "No dictionary entry found");
        assert_eq!(lookup(AnkiContexts, &[TextArg::Number(3)]), "3 contexts");
    }

    #[test]
    fn androids_escapes_are_undone() {
        assert_eq!(unescape("Hiroi\\'s overlay"), "Hiroi's overlay");
        assert_eq!(unescape("two\\nlines"), "two\nlines");
        assert_eq!(unescape("\"  kept  \""), "  kept  ");
    }

    #[test]
    fn javas_format_is_followed() {
        let args = [TextArg::Text("a".into()), TextArg::Number(2)];
        assert_eq!(format("%1$s and %2$d, %s %d%%", &args).as_deref(), Some("a and 2, a 2%"));
        assert_eq!(format("%.1f", &[TextArg::Number(3)]).as_deref(), Some("3.0"));
        assert_eq!(format("%d", &[TextArg::Text("x".into())]), None);
        assert_eq!(format("%3$s", &args), None);
    }

    #[test]
    fn markup_and_entities_are_read() {
        let xml = r#"<resources><string name="a">Tom &amp; Jerry</string><string-array name="x"><item>no</item></string-array>
            <string name="b" translatable="false"><![CDATA[<a href="u">link</a></string>]]></string><string name="c"><b>bold</b> text</string></resources>"#;
        let strings = parse(xml);
        assert_eq!(strings["a"], "Tom & Jerry");
        assert_eq!(strings["b"], "<a href=\"u\">link</a></string>");
        assert_eq!(strings["c"], "bold text");
        assert_eq!(strings.len(), 3);
    }
}
