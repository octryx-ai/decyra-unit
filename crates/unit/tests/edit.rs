//! `edit`: a change to a rule becomes what has to be written, in the form the
//! rule base is written in. Nothing is written by the core.

mod common;
use common::*;
use serde_json::json;

/// The example's rule set with its second and third rule as a rule table.
fn with_table() -> std::path::PathBuf {
    broken(
        "sequence/02-rules/model.yaml",
        "      - if: {amount: huge}                    # a very large spend on its own
        then: {suspicion: [[block, 100]]}
      - if: {recent_count: many, risk: medium}
        then: {suspicion: [[watch, 40]]}",
        "    tables:
      - columns: [amount, recent_count, risk]
        then: suspicion
        rows:
          - [huge, '*', '*', block, 100]
          - ['*', many, medium, watch, 40]",
    )
}

#[test]
fn a_new_rule_is_written_as_the_rule_base_writes_rules() {
    let op = json!({"kind": "rule.add", "base": "suspicion_rules",
        "when": [{"input": "amount", "term": "big"}, {"input": "risk", "term": "medium", "not": true}],
        "then": [{"output": "suspicion", "term": "watch", "weight": 30}]});
    // Rules written as if / then: appended to `rules`, "is not" as `!term`.
    let answer = edit(&op);
    assert_eq!(
        answer["edits"],
        json!([{"file": "sequence/02-rules/model.yaml", "action": "append",
                "path": ["ruleBases", 0, "rules"],
                "value": {"if": {"amount": "big", "risk": "!medium"}, "then": {"suspicion": ["watch", 30]}}}]),
        "{answer}"
    );
    // A rule table that holds all of its inputs: a row, `*` for an input it does not ask.
    let answer = edit_in(&with_table(), &op);
    assert_eq!(
        answer["edits"][0]["path"],
        json!(["ruleBases", 0, "tables", 0, "rows"]),
        "{answer}"
    );
    assert_eq!(
        answer["edits"][0]["value"],
        json!(["big", "*", "!medium", "watch", 30])
    );
}

#[test]
fn a_changed_rule_replaces_the_rule_where_it_stands() {
    let op = json!({"kind": "rule.change", "index": 1,
        "when": [{"input": "amount", "term": "huge"}, {"input": "recent_count", "term": "many"}],
        "then": [{"output": "suspicion", "term": "block", "weight": 80}]});
    let answer = edit(&op);
    assert_eq!(answer["edits"][0]["action"], json!("replace"), "{answer}");
    assert_eq!(
        answer["edits"][0]["path"],
        json!(["ruleBases", 0, "rules", 1])
    );
    assert_eq!(
        answer["edits"][0]["value"],
        json!({"if": {"amount": "huge", "recent_count": "many"}, "then": {"suspicion": ["block", 80]}})
    );
    // In a table the row is replaced (rule 1 is the table's first row there).
    let answer = edit_in(&with_table(), &op);
    assert_eq!(
        answer["edits"][0]["path"],
        json!(["ruleBases", 0, "tables", 0, "rows", 0]),
        "{answer}"
    );
    assert_eq!(
        answer["edits"][0]["value"],
        json!(["huge", "many", "*", "block", 80])
    );
}

#[test]
fn a_removed_rule_names_its_place() {
    let answer = edit(&json!({"kind": "rule.remove", "index": 2}));
    assert_eq!(
        answer["edits"],
        json!([{"file": "sequence/02-rules/model.yaml", "action": "remove", "path": ["ruleBases", 0, "rules", 2]}]),
        "{answer}"
    );
}

#[test]
fn what_cannot_be_written_is_said_in_a_sentence() {
    let unknown = edit(&json!({"kind": "rule.add", "base": "suspicion_rules",
        "when": [{"input": "amount", "term": "gigantic"}],
        "then": [{"output": "suspicion", "term": "watch"}]}));
    assert_eq!(unknown["code"], json!("edit"));
    assert!(
        unknown["error"]
            .as_str()
            .unwrap()
            .contains("no term 'gigantic'"),
        "{unknown}"
    );
    let nothing =
        edit(&json!({"kind": "rule.add", "base": "suspicion_rules", "when": [], "then": []}));
    assert!(
        nothing["error"]
            .as_str()
            .unwrap()
            .contains("at least one result"),
        "{nothing}"
    );
    let missing = edit(&json!({"kind": "rule.remove", "index": 99}));
    assert!(
        missing["error"].as_str().unwrap().contains("no rule 99"),
        "{missing}"
    );
    // A rule change is no change of a formula step.
    let wrong = edit_step(
        &example(),
        "03-score",
        &json!({"kind": "rule.remove", "index": 0}),
    );
    assert_eq!(wrong["code"], json!("edit"), "{wrong}");
}
