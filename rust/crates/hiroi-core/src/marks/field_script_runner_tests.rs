use indexmap::IndexMap;

use super::*;

fn note() -> Note {
    let fields: IndexMap<String, String> = [("Word", "食べる"), ("Glossary", "<b>to eat</b> \"x\" </i>")]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    Note {
        id: 1700000000123,
        fields,
        model_name: "Vocab".into(),
        tags: vec!["n5".into(), "日本".into()],
        mod_time: 0,
    }
}

#[test]
fn the_script_runs_the_code_on_the_notes() {
    let script = script("return note.fields.Word;\n// \"quoted\" </script>", &[note()]);
    assert!(script.starts_with("(function () {\n\"use strict\";\n\nfunction wordList(value) {\n"));
    assert!(script.ends_with(
        "\nreturn run(\"return note.fields.Word;\\n// \\\"quoted\\\" <\\/script>\", [{\"noteId\":1700000000123,\"modelName\":\"Vocab\",\"tags\":[\"n5\",\"日本\"],\"fields\":{\"Word\":\"食べる\",\"Glossary\":\"<b>to eat<\\/b> \\\"x\\\" <\\/i>\"}}]);\n})()"
    ));
    assert!(script.contains("  return {\n    results: notes.map((note) => {\n"));
}

#[test]
fn reads_the_answer() {
    assert_eq!(
        vec![
            ScriptResult::words(vec!["食べる".into(), "喰べる".into()]),
            ScriptResult::error("boom")
        ],
        results(Some(r#"{"results":[{"words":["食べる","喰べる"]},{"error":"boom"}]}"#)).unwrap()
    );
    let error = results(Some(r#"{"error":"SyntaxError: Unexpected token"}"#)).unwrap_err();
    assert!(AnkiException::is(&error));
    assert_eq!("SyntaxError: Unexpected token", error.to_string());
    assert_eq!("No answer from the field script.", results(Some("null")).unwrap_err().to_string());
    assert_eq!("No answer from the field script.", results(None).unwrap_err().to_string());
    assert!(results(Some("{")).is_err());
}
