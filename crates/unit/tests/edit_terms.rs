//! `edit`: a change to an input or a term of a rule set becomes what has to
//! be written, in the short forms the input files use.

mod common;
use common::*;
use serde_json::{Value, json};

#[test]
fn a_term_is_written_in_the_short_form_the_input_files_use() {
    let add = |name: &str, shape: Value| {
        let answer =
            edit(&json!({"kind": "term.add", "input": "amount", "name": name, "shape": shape}));
        assert_eq!(
            answer["edits"][0]["path"],
            json!(["inputs", "amount", "terms"]),
            "{answer}"
        );
        assert_eq!(answer["edits"][0]["action"], json!("set"));
        assert_eq!(answer["edits"][0]["key"], json!(name));
        answer["edits"][0]["value"].clone()
    };
    assert_eq!(
        add("small", json!({"kind": "ramp", "params": [50, 10]})),
        json!({"ramp": [50, 10]})
    );
    assert_eq!(
        add("over", json!({"kind": "compare", "op": ">", "value": 250})),
        json!("x > 250")
    );
    assert_eq!(
        add("calm", json!({"kind": "not", "of": ["big"]})),
        json!("not big")
    );
    assert_eq!(
        add("both", json!({"kind": "allOf", "of": ["big", "huge"]})),
        json!({"allOf": ["big", "huge"]})
    );
    // A free curve: value → degree, as the files write it.
    assert_eq!(
        add(
            "bend",
            json!({"kind": "points", "params": [[5, 1], [30, 0.8], [32, 0]]})
        ),
        json!({"points": {"5": 1, "30": 0.8, "32": 0}})
    );
}

#[test]
fn an_input_of_classes_gets_its_terms_with_the_first_term() {
    let first = edit(
        &json!({"kind": "term.add", "input": "risk", "name": "risky",
        "shape": {"kind": "oneOf", "of": ["medium", "high"]}}),
    );
    assert_eq!(
        first["edits"][0]["path"],
        json!(["inputs", "risk"]),
        "{first}"
    );
    assert_eq!(first["edits"][0]["key"], json!("terms"));
    assert_eq!(
        first["edits"][0]["value"],
        json!({"risky": ["medium", "high"]})
    );
}

#[test]
fn a_term_changes_or_goes_only_where_nothing_depends_on_it() {
    let change = edit(
        &json!({"kind": "term.change", "input": "amount", "term": "big",
        "shape": {"kind": "ramp", "params": [200, 600]}}),
    );
    assert_eq!(
        change["edits"],
        json!([{"file": "sequence/02-rules/model.yaml", "action": "replace",
                "path": ["inputs", "amount", "terms", "big"], "value": {"ramp": [200, 600]}}]),
        "{change}"
    );
    // A rule asks for it: it stays until the rule is changed.
    let asked = edit(&json!({"kind": "term.remove", "input": "amount", "term": "huge"}));
    assert!(
        asked["error"]
            .as_str()
            .unwrap()
            .contains("1 rules ask for 'huge'"),
        "{asked}"
    );
    // A class is a term without being written: nothing to change.
    let class = edit(
        &json!({"kind": "term.change", "input": "risk", "term": "low", "shape": {"kind": "direct"}}),
    );
    assert!(
        class["error"].as_str().unwrap().contains("is a class"),
        "{class}"
    );
    let bad = edit(
        &json!({"kind": "term.add", "input": "amount", "name": "odd", "shape": {"kind": "ramp", "params": [1]}}),
    );
    assert!(
        bad["error"]
            .as_str()
            .unwrap()
            .contains("a ramp has 2 values"),
        "{bad}"
    );
}

/// The example with the inputs of its rule set in a part file (`inputs: {include: [inputs-a.yaml]}`).
fn with_input_parts() -> std::path::PathBuf {
    let parts = broken(
        "sequence/02-rules/model.yaml",
        "  risk:\n    categories: [low, medium, high]\n    unknown: {default: low}\n",
        "",
    );
    let model = parts.join("sequence/02-rules/model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let from = text.find("inputs:").unwrap();
    let to = text.find("outputs:").unwrap();
    std::fs::write(
        parts.join("sequence/02-rules/inputs-a.yaml"),
        text[from + 8..to].replace("\n  ", "\n").trim_start(),
    )
    .unwrap();
    std::fs::write(
        &model,
        format!(
            "{}inputs: {{include: [inputs-a.yaml]}}\n{}",
            &text[..from],
            &text[to..]
        ),
    )
    .unwrap();
    parts
}

#[test]
fn a_new_input_goes_where_the_rule_set_writes_its_inputs() {
    let op = json!({"kind": "input.add", "name": "age_days", "range": [0, 3650],
        "terms": [{"name": "young", "shape": {"kind": "ramp", "params": [90, 30]}}]});
    let answer = edit(&op);
    assert_eq!(
        answer["edits"],
        json!([{"file": "sequence/02-rules/model.yaml", "action": "set", "path": ["inputs"], "key": "age_days",
                "value": {"range": [0, 3650], "terms": {"young": {"ramp": [90, 30]}}},
                "block": [[], ["terms"]]}]),
        "{answer}"
    );
    // Inputs kept in part files: the new input goes into the last of them.
    let parts = with_input_parts();
    let answer = edit_in(&parts, &op);
    assert_eq!(
        answer["edits"][0]["file"],
        json!("sequence/02-rules/inputs-a.yaml"),
        "{answer}"
    );
    assert_eq!(answer["edits"][0]["path"], json!([]));
    // An input a rule asks about stays.
    let asked = edit(&json!({"kind": "input.remove", "input": "amount"}));
    assert!(
        asked["error"]
            .as_str()
            .unwrap()
            .contains("2 rules ask about 'amount'"),
        "{asked}"
    );
}
