use serde_json::json;

use super::*;

#[test]
fn opt_getters_take_values_as_org_json() {
    let o = json!({"s": "x", "n": 3.7, "ns": " 12 ", "b": "TRUE", "null": null, "a": [1, "b"]});
    assert_eq!("x", opt_string(&o, "s"));
    assert_eq!("3.7", opt_string(&o, "n"));
    assert_eq!("[1,\"b\"]", opt_string(&o, "a"));
    assert_eq!("", opt_string(&o, "null"));
    assert_eq!("", opt_string(&o, "none"));
    assert_eq!("d", opt_string_or(&o, "null", "d"));
    assert_eq!("d", opt_string_or(&o, "none", "d"));
    assert_eq!("x", opt_string_or(&o, "s", "d"));
    assert_eq!(3, opt_int(&o, "n", -1));
    assert_eq!(12, opt_int(&o, "ns", -1));
    assert_eq!(-1, opt_int(&o, "s", -1));
    assert_eq!(0, opt_long(&o, "a"));
    assert!(opt_bool(&o, "b", false));
    assert!(opt_bool(&o, "s", true));
    assert_eq!(Some(12.0), opt_double(o.get("ns")));
    assert_eq!(None, opt_double(o.get("s")));
}

#[test]
fn quotes_as_org_json() {
    assert_eq!(r#""a\"b\\c</x>""#.replace("</", "<\\/"), quote("a\"b\\c</x>"));
    assert_eq!("\"\\n\\t\\u0001\\u0085\\u2028\"", quote("\n\t\u{1}\u{85}\u{2028}"));
    assert_eq!("\"猫/犬\"", quote("猫/犬"));
}

#[test]
fn writes_doubles_as_kotlin() {
    let cases = [
        (1.5, "1.5"),
        (2000.0, "2000.0"),
        (0.001, "0.001"),
        (1e7, "1.0E7"),
        (1.5e-5, "1.5E-5"),
        (-123.25, "-123.25"),
        (1234567.0, "1234567.0"),
        (0.1, "0.1"),
        (1e100, "1.0E100"),
    ];
    for (v, text) in cases {
        assert_eq!(text, kotlin_double(v));
    }
}
