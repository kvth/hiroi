//! org.json's ways with JSON, which the Kotlin used everywhere: its `opt*` getters (their
//! defaults, and how they take a value of another type), `JSONObject.quote` and Java's
//! `Double.toString`, for JSON read or written as the Kotlin did.

use serde_json::Value;

/// org.json's `optString` of a value: "" for none or null, a string as it is, anything else as its JSON text
pub fn text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
    }
}

/// org.json's `optString`: "" if there's none (or null), any other value as text
pub fn opt_string(o: &Value, key: &str) -> String {
    text(o.get(key))
}

/// org.json's `optString(key, default)`: the default for none or null, any other value as text
pub fn opt_string_or(o: &Value, key: &str, default: &str) -> String {
    match o.get(key) {
        None | Some(Value::Null) => default.to_string(),
        v => text(v),
    }
}

/// org.json's `optInt`/`optLong`: a number (truncated) or a string of one, else `default`
pub fn coerce_int(v: Option<&Value>, default: i64) -> i64 {
    match v {
        Some(Value::Number(n)) => n.as_i64().unwrap_or_else(|| n.as_f64().map_or(default, |f| f as i64)),
        Some(Value::String(s)) => s.trim().parse::<f64>().map_or(default, |f| f as i64),
        _ => default,
    }
}

/// org.json's `optBoolean`: a boolean or "true"/"false" in any case, else `default`
pub fn coerce_bool(v: Option<&Value>, default: bool) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) if s.eq_ignore_ascii_case("true") => true,
        Some(Value::String(s)) if s.eq_ignore_ascii_case("false") => false,
        _ => default,
    }
}

/// [coerce_int] of object `o`'s `key`
pub fn opt_int(o: &Value, key: &str, default: i64) -> i64 {
    coerce_int(o.get(key), default)
}

/// org.json's `optLong(key)`: [coerce_int] of object `o`'s `key`, 0 by default
pub fn opt_long(o: &Value, key: &str) -> i64 {
    coerce_int(o.get(key), 0)
}

/// [coerce_bool] of object `o`'s `key`
pub fn opt_bool(o: &Value, key: &str, default: bool) -> bool {
    coerce_bool(o.get(key), default)
}

/// org.json's `optDouble`: a number or a string of one; None (NaN) otherwise
pub fn opt_double(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

/// `s` as a JSON string, escaped as org.json's `JSONObject.quote` (the JVM's org.json, which the
/// Kotlin tests run with): `"`, `\` and the `/` of `</` escaped, control characters, U+0080–U+009F
/// and U+2000–U+20FF as `\uxxxx`.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    let mut before = '\0';
    for c in s.chars() {
        match c {
            '\\' | '"' => {
                out.push('\\');
                out.push(c);
            }
            '/' => {
                if before == '<' {
                    out.push('\\');
                }
                out.push(c);
            }
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            _ if c < ' ' || matches!(c, '\u{80}'..'\u{a0}' | '\u{2000}'..'\u{2100}') => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            _ => out.push(c),
        }
        before = c;
    }
    out.push('"');
    out
}

/// `v` as Kotlin's (Java's) `Double.toString()` writes it: the shortest digits that read back as
/// `v`, as a decimal ("1.5", "2000.0", "0.001") from 10^-3 up to 10^7, else as "1.0E10", "1.5E-5".
pub fn kotlin_double(v: f64) -> String {
    if v.is_nan() {
        return "NaN".to_string();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    if v == 0.0 {
        return if v.is_sign_negative() { "-0.0" } else { "0.0" }.to_string();
    }
    let abs = v.abs();
    let sci = format!("{abs:e}");
    let (mantissa, exp) = sci.split_once('e').expect("an exponent");
    let exp: i32 = exp.parse().expect("an exponent");
    let digits: String = mantissa.chars().filter(|&c| c != '.').collect();
    let mut out = String::with_capacity(digits.len() + 8);
    if v < 0.0 {
        out.push('-');
    }
    if (1e-3..1e7).contains(&abs) {
        if exp >= 0 {
            let int_len = exp as usize + 1;
            if digits.len() <= int_len {
                out.push_str(&digits);
                out.extend(std::iter::repeat_n('0', int_len - digits.len()));
                out.push_str(".0");
            } else {
                out.push_str(&digits[..int_len]);
                out.push('.');
                out.push_str(&digits[int_len..]);
            }
        } else {
            out.push_str("0.");
            out.extend(std::iter::repeat_n('0', (-exp - 1) as usize));
            out.push_str(&digits);
        }
    } else {
        out.push_str(&digits[..1]);
        out.push('.');
        out.push_str(if digits.len() > 1 { &digits[1..] } else { "0" });
        out.push('E');
        out.push_str(&exp.to_string());
    }
    out
}

#[cfg(test)]
#[path = "org_json_tests.rs"]
mod tests;
