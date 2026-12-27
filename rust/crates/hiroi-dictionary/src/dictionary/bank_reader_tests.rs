use super::*;
use crate::dictionary::yomitan::{self, TermEntry};

fn rows(json: &str) -> Result<Vec<Vec<Value>>, BankError> {
    let mut out = Vec::new();
    BankReader::of_text(json).for_each_row(|row| {
        out.push(row);
        Ok::<(), BankError>(())
    })?;
    Ok(out)
}

fn s(text: &str) -> Value {
    Value::String(text.to_string())
}

#[test]
fn reads_values_and_keeps_nested_json_as_written() {
    let glossary = r#"[{"type":"structured-content","content":{"tag":"span","content":"a \"b\" ]}["}}, "x"]"#;
    let row = rows(&format!(
        r#"[["食べる", "たべる", null, "v1", -10, {glossary}, 123, "P", true, 1.5, 2e3]]"#
    ))
    .unwrap()
    .remove(0);
    assert_eq!(vec![s("食べる"), s("たべる"), Value::Null, s("v1"), Value::Long(-10)], row[..5]);
    assert_eq!(Value::Raw(glossary.to_string()), row[5]);
    assert_eq!(
        vec![
            Value::Long(123),
            s("P"),
            Value::Bool(true),
            Value::Double(1.5),
            Value::Double(2000.0)
        ],
        row[6..]
    );
}

#[test]
fn decodes_escapes() {
    let row = rows(r#"[["a\"b\\c\/d\n\t猫😀"]]"#).unwrap().remove(0);
    assert_eq!(s("a\"b\\c/d\n\t猫😀"), row[0]);
    // A character outside the BMP written as two escapes
    assert_eq!(s("😀x"), rows(r#"[["😀x"]]"#).unwrap()[0][0]);
}

#[test]
fn reads_empty_banks_rows_and_whitespace() {
    assert!(rows(" [ ] ").unwrap().is_empty());
    assert_eq!(vec![vec![], vec![s("a")]], rows("\u{feff}[\n [ ],\r\n\t[ \"a\" ]\n]").unwrap());
}

/// Gives one byte at a time, so that every value is read across many refills
struct Trickle {
    text: Vec<u8>,
    at: usize,
}

impl Read for Trickle {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.text.len() || buffer.is_empty() {
            return Ok(0);
        }
        buffer[0] = self.text[self.at];
        self.at += 1;
        Ok(1)
    }
}

#[test]
fn reads_a_stream_as_its_text() {
    let part = r#"長い説明 \"quoted\" "#;
    let glossary = format!(r#"[{{"type":"structured-content","content":"{}"}}]"#, part.repeat(5000));
    let bank_rows: Vec<String> = (0..300i64)
        .map(|i| {
            format!(
                r#"["語{i}","ご{i}","",null,{i},{glossary},{},"あ\n",true,1.5e3]"#,
                i * 1_000_000_000
            )
        })
        .collect();
    let bank = format!("\u{feff}[{}]", bank_rows.join(",\n"));
    let from_text = rows(&bank).unwrap();
    let mut from_stream = Vec::new();
    BankReader::new(Trickle {
        text: bank.clone().into_bytes(),
        at: 0,
    })
    .for_each_row(|row| {
        from_stream.push(row);
        Ok::<(), BankError>(())
    })
    .unwrap();
    assert_eq!(300, from_text.len());
    assert_eq!(from_text, from_stream);
    assert_eq!(s("あ\n"), from_stream[7][7]);
    let without_bom = bank.strip_prefix('\u{feff}').unwrap();
    let mut terms: Vec<Vec<TermEntry>> = Vec::new();
    yomitan::parse_term_bank_from(without_bom.as_bytes(), 3, 128, |chunk| {
        terms.push(chunk);
        Ok::<(), yomitan::YomitanError>(())
    })
    .unwrap();
    assert_eq!(vec![128, 128, 44], terms.iter().map(Vec::len).collect::<Vec<_>>());
    assert_eq!(yomitan::parse_term_bank(without_bom, 3).unwrap(), terms.concat());
}

#[test]
fn fails_on_broken_json() {
    assert!(rows(r#"[["a", ]]"#).is_err());
    assert!(rows(r#"[["a"]"#).is_err());
    assert!(rows(r#"{"a": 1}"#).is_err());
    assert!(rows(r#"[["unterminated]]"#).is_err());
}

#[test]
fn writes_values_back_as_json() {
    let values = [
        s("猫 \"x\""),
        Value::Long(12),
        Value::Double(1.5),
        Value::Bool(true),
        Value::Null,
        Value::Raw(r#"{"a":[1]}"#.to_string()),
    ];
    let json = format!("[{}]", values.iter().map(|v| json(v).into_owned()).collect::<Vec<_>>().join(","));
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(r#"["猫 \"x\"",12,1.5,true,null,{"a":[1]}]"#, parsed.to_string());
}

#[test]
fn writes_doubles_as_kotlin() {
    assert_eq!("12", [Value::Double(12.0)].str(0));
    assert_eq!("12.5", [Value::Double(12.5)].str(0));
    assert_eq!(3, [s(" 3.7 ")].int(0));
}
