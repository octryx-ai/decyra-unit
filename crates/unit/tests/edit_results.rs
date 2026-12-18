//! `edit`: a new rule name, a result term and a new rule base become what
//! has to be written, where the result or the rule bases stand.

mod common;
use common::*;
use serde_json::json;

/// The example with the rule base in a part file listed as a file (`ruleBases: {include: [...]}`)
/// and a result that lists the rules that fired, with what is known of each.
fn with_parts_and_names() -> std::path::PathBuf {
    let dir = broken(
        "sequence/02-rules/model.yaml",
        "outputs:\n",
        "outputs:\n  fired:\n    defuzzify: list\n    threshold: 1\n    data:\n      columns: [hint, kind]\n      rows:\n        BigSpend: [a big spend, single]\n",
    );
    let model = dir.join("sequence/02-rules/model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let from = text.find("ruleBases:").unwrap();
    let base = text[from + 11..].replace("\n  ", "\n");
    std::fs::write(
        dir.join("sequence/02-rules/rule-base-a.yaml"),
        base.trim_start_matches('\n')
            .replacen("  - name", "- name", 1),
    )
    .unwrap();
    std::fs::write(
        &model,
        format!(
            "{}ruleBases:\n  include:\n    - rule-base-a.yaml\n",
            &text[..from]
        ),
    )
    .unwrap();
    dir
}

#[test]
fn a_result_term_goes_where_the_result_keeps_its_terms() {
    // A result with terms that have shapes: the new term needs one.
    let shaped = edit(
        &json!({"kind": "result.term.add", "output": "suspicion", "term": "note",
        "shape": {"kind": "singleton", "params": [25]}}),
    );
    assert_eq!(
        shaped["edits"][0]["path"],
        json!(["outputs", "suspicion", "terms"]),
        "{shaped}"
    );
    assert_eq!(shaped["edits"][0]["value"], json!({"singleton": 25}));
    // A result that lists fired rules: a new rule name is a row of its data, a cell per column.
    let dir = with_parts_and_names();
    let named = edit_in(
        &dir,
        &json!({"kind": "result.term.add", "output": "fired", "term": "ManyBuys",
        "data": {"hint": "many recent buys"}}),
    );
    assert_eq!(
        named["edits"],
        json!([{"file": "sequence/02-rules/model.yaml", "action": "set",
                "path": ["outputs", "fired", "data", "rows"], "key": "ManyBuys",
                "value": ["many recent buys", ""]}]),
        "{named}"
    );
    // A term a rule gives stays.
    let given =
        edit(&json!({"kind": "result.term.remove", "output": "suspicion", "term": "watch"}));
    assert!(
        given["error"]
            .as_str()
            .unwrap()
            .contains("2 rules give 'watch'"),
        "{given}"
    );
}

#[test]
fn a_new_rule_base_takes_the_settings_of_the_last_one() {
    let inline = edit(&json!({"kind": "base.add", "name": "extra_rules"}));
    assert_eq!(
        inline["edits"],
        json!([{"file": "sequence/02-rules/model.yaml", "action": "append", "path": ["ruleBases"],
                "value": {"name": "extra_rules", "and": "min", "or": "max", "aggregation": "max",
                          "weightScale": 100, "weighting": "product", "rules": []}}]),
        "{inline}"
    );
    // Rule bases kept as part files: a new file, and its name in the list of files.
    let parts = edit_in(
        &with_parts_and_names(),
        &json!({"kind": "base.add", "name": "Extra Rules"}),
    );
    assert_eq!(parts["edits"][0]["action"], json!("create"), "{parts}");
    assert_eq!(
        parts["edits"][0]["file"],
        json!("sequence/02-rules/rule-base-extra-rules.yaml")
    );
    assert_eq!(parts["edits"][0]["value"][0]["name"], json!("Extra Rules"));
    assert_eq!(
        parts["edits"][1],
        json!({"file": "sequence/02-rules/model.yaml", "action": "append",
               "path": ["ruleBases", "include"], "value": "rule-base-extra-rules.yaml"})
    );
    let twice = edit(&json!({"kind": "base.add", "name": "suspicion_rules"}));
    assert!(
        twice["error"]
            .as_str()
            .unwrap()
            .contains("already has a group"),
        "{twice}"
    );
}
