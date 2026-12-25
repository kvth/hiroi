use super::*;

/// As Jitendex has 掛ける: one glossary item, its senses in a list after the part-of-speech tags, then its forms
const JITENDEX: &str = r#"[{"type":"structured-content","content":[
    {"tag":"ul","data":{"content":"sense-groups"},"content":[
      {"tag":"li","data":{"content":"sense-group"},"content":[
        {"tag":"span","data":{"class":"tag","content":"part-of-speech-info"},"content":"1-dan"},
        {"tag":"ol","content":[
          {"tag":"li","style":{"listStyleType":"\"①\""},"data":{"content":"sense"},"content":[
            {"tag":"ul","data":{"content":"glossary"},"content":[{"tag":"li","content":"to hang up"},{"tag":"li","content":"to let hang"}]}]},
          {"tag":"li","style":{"listStyleType":"\"②\""},"data":{"content":"sense"},"content":[
            {"tag":"ul","data":{"content":"glossary"},"content":[{"tag":"li","content":"to put on"},{"tag":"li","content":"to cover"}]}]}
        ]}
      ]},
      {"tag":"li","data":{"content":"sense-group"},"content":[
        {"tag":"span","data":{"class":"tag","content":"part-of-speech-info"},"content":"suffix"},
        {"tag":"ol","content":[{"tag":"li","data":{"content":"sense"},"content":"to be partway doing"}]}
      ]}
    ]},
    {"tag":"div","data":{"content":"forms"},"content":"掛ける・懸ける"}
]}]"#;

fn entry(glossary: &str, dictionary: &str) -> TermEntry {
    TermEntry { dictionary: dictionary.to_string(), ..TermEntry::new("掛ける", "かける", "", "v1", 1, glossary, 1, "") }
}

fn the_term() -> TermGroup {
    TermGroup {
        more: vec![entry(r#"["to multiply"]"#, "Other")],
        ..TermGroup::new(
            "掛ける",
            "かける",
            "掛ける",
            Vec::new(),
            vec![entry(JITENDEX, "Jitendex"), entry(r#"["to hang","to put on"]"#, "JMdict")],
            Vec::new(),
        )
    }
}

fn glossary_of(marks: &[Mark]) -> String {
    term(&the_term(), marks).unwrap().entries[0].glossary.clone()
}

/// The text of `glossary`, its lists' items each on a line of their own
fn text(glossary: &str) -> String {
    fn walk(node: Option<&Value>, out: &mut String) {
        match node {
            Some(Value::String(s)) => out.push_str(s),
            Some(Value::Array(a)) => a.iter().for_each(|n| walk(Some(n), out)),
            Some(n @ Value::Object(_)) => {
                if opt_string(n, "tag") == "li" {
                    out.push('\n');
                }
                walk(n.get("content"), out);
            }
            _ => {}
        }
    }
    let mut out = String::new();
    walk(Some(&serde_json::from_str(glossary).unwrap()), &mut out);
    out.trim().to_string()
}

#[test]
fn nothing_marked_is_nothing() {
    assert_eq!(None, term(&the_term(), &[]));
    assert_eq!(None, term(&the_term(), &[Mark::definition(9)]));
}

#[test]
fn a_whole_definition_is_kept_as_it_is() {
    let marked = term(&the_term(), &[Mark::definition(1)]).unwrap();
    assert_eq!(vec!["JMdict"], marked.entries.iter().map(|e| e.dictionary.as_str()).collect::<Vec<_>>());
    assert_eq!(1, marked.entries.len());
    assert_eq!(r#"["to hang","to put on"]"#, marked.entries[0].glossary);
}

#[test]
fn a_glossary_item_is_kept_alone() {
    let marked = term(&the_term(), &[Mark::new(1, 1, -1)]).unwrap();
    assert_eq!(1, marked.entries.len());
    assert_eq!(r#"["to put on"]"#, marked.entries[0].glossary);
}

#[test]
fn a_sense_keeps_its_tags_but_not_the_other_senses_nor_the_forms() {
    // The list items counted in order: sense-group 0, ① 1, its glosses 2 and 3, ② 4…
    assert_eq!("1-dan\n\nto put on\nto cover", text(&glossary_of(&[Mark::new(0, 0, 4)])));
    // The sense keeps its own number
    let glossary = glossary_of(&[Mark::new(0, 0, 4)]);
    assert!(glossary.contains('②') && !glossary.contains('①'), "{glossary}");
}

#[test]
fn senses_of_several_groups_are_kept_in_order() {
    // ① and the suffix group's only sense (sense-group 7, its sense 8)
    assert_eq!(
        "1-dan\n\nto hang up\nto let hang\nsuffix\nto be partway doing",
        text(&glossary_of(&[Mark::new(0, 0, 8), Mark::new(0, 0, 1)]))
    );
}

#[test]
fn definitions_come_in_the_results_order_the_full_entrys_last() {
    let marked = term(&the_term(), &[Mark::definition(2), Mark::new(0, 0, 4), Mark::definition(1)]).unwrap();
    assert_eq!(vec!["Jitendex", "JMdict", "Other"], marked.entries.iter().map(|e| e.dictionary.as_str()).collect::<Vec<_>>());
    assert_eq!(Vec::<TermEntry>::new(), marked.more);
}

#[test]
fn reads_the_marks_the_page_sends() {
    let json: Value =
        serde_json::from_str(r#"[{"definition":0},{"definition":1,"item":2},{"definition":0,"item":0,"li":4},{"item":1}]"#).unwrap();
    assert_eq!(vec![Mark::definition(0), Mark::new(1, 2, -1), Mark::new(0, 0, 4)], Mark::list(Some(&json)));
}
