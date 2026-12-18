//! `model` on the example unit: each kind of step as a view draws it, every
//! element with the file and YAML path where it is written.

mod common;
use common::*;
use serde_json::{Value, json};

fn model(step: &str) -> Value {
    run(&["model", "--step", step])
}

#[test]
fn a_formula_step_gives_its_entries_with_places() {
    let m = model("03-score");
    assert_eq!(m["kind"], json!("formula step"));
    let entries = m["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2, "{m}");
    assert_eq!(entries[0]["name"], json!("score"));
    assert_eq!(entries[0]["formula"], json!("ROUNDSCORE(suspicion)"));
    assert_eq!(
        entries[1]["place"],
        json!({"file": "sequence/03-score/step.yaml", "path": [1, "action"]})
    );
    assert!(m.get("model").is_none());
}

#[test]
fn a_rule_set_gives_terms_with_curves_and_rules_with_places() {
    let m = model("02-rules");
    let inputs = m["model"]["inputs"].as_array().unwrap();
    let amount = inputs.iter().find(|i| i["name"] == "amount").unwrap();
    let big = &amount["terms"][0];
    assert_eq!(big["name"], json!("big"));
    assert_eq!(big["kind"], json!("ramp"));
    assert_eq!(
        big["points"],
        json!([[0.0, 0.0], [100.0, 0.0], [500.0, 1.0], [1000.0, 1.0]])
    );
    assert_eq!(
        big["place"],
        json!({"file": "sequence/02-rules/model.yaml", "path": ["inputs", "amount", "terms", "big"]})
    );
    let base = &m["model"]["ruleBases"][0];
    let rules = base["rules"].as_array().unwrap();
    assert_eq!(rules.len(), 3, "{base}");
    assert_eq!(
        rules[0]["then"],
        json!([{"output": "suspicion", "term": "watch", "weight": 60.0, "share": 0.6}])
    );
    assert_eq!(
        rules[2]["place"],
        json!({"file": "sequence/02-rules/model.yaml", "path": ["ruleBases", 0, "rules", 2]})
    );
}

#[test]
fn a_classifier_gives_its_rows() {
    let m = model("00-classify-country");
    let risk = &m["model"]["classifiers"][0];
    assert_eq!(risk["name"], json!("risk"));
    assert_eq!(risk["reads"], json!("country"));
    assert_eq!(risk["default"], json!("high"));
    assert_eq!(risk["rows"][0]["to"], json!("low"));
    assert_eq!(risk["rows"][0]["values"], json!(["CH", "AT", "DE"]));
    assert_eq!(risk["place"]["path"], json!(["classifiers", 0]));
    // A row written as `class: values` has its own place; so has the default.
    assert_eq!(
        risk["rows"][0]["place"]["path"],
        json!(["classifiers", 0, "entries", "low"])
    );
    assert_eq!(
        risk["defaultPlace"]["path"],
        json!(["classifiers", 0, "default"])
    );
}

#[test]
fn a_filter_gives_its_condition_and_what_it_counts() {
    let m = model("01-history-counts");
    let filter = &m["model"]["filters"][0];
    assert_eq!(filter["list"], json!("history"));
    assert_eq!(filter["where"], json!("status = \"settled\""));
    assert_eq!(filter["when"][0][0]["column"], json!("status"));
    assert_eq!(filter["outputs"][0]["name"], json!("recent_count"));
    assert_eq!(filter["outputs"][0]["function"], json!("COUNT"));
    assert_eq!(filter["place"]["path"], json!(["history", 0]));
}

#[test]
fn an_overlay_shows_the_model_of_a_proposed_change() {
    // The model of a change that is not written yet: a wider ramp.
    let file = "sequence/02-rules/model.yaml";
    let text = std::fs::read_to_string(example().join(file)).unwrap();
    let overlay =
        json!({file: text.replace("big:  {ramp: [100, 500]}", "big:  {ramp: [200, 600]}")});
    let m = run(&[
        "model",
        "--step",
        "02-rules",
        "--overlay",
        &overlay.to_string(),
    ]);
    let big = &m["model"]["inputs"][0]["terms"][0];
    assert_eq!(big["params"], json!([200.0, 600.0]), "{m}");
    // The answer says it is the answer for overlaid files.
    assert_eq!(m["overlay"], json!(true));
    assert!(model("02-rules").get("overlay").is_none());
}

#[test]
fn version_says_what_the_core_can_do() {
    let (v, code) = decyra_unit::workbench::command(&["version".to_owned()]);
    assert_eq!(code, 0);
    assert_eq!(v["version"], json!(env!("CARGO_PKG_VERSION")));
    assert_eq!(v["overlay"], json!(true));
    let commands = v["commands"].as_array().unwrap();
    assert!(commands.contains(&json!("model")), "{v}");
}

#[test]
fn an_unknown_step_is_an_error_with_a_code() {
    assert_eq!(model("99-nothing")["code"], json!("unknown-step"));
    assert_eq!(run(&["model"])["code"], json!("usage"));
}

#[test]
fn one_case_is_told_in_detail_all_cases_give_values_only() {
    let one = run(&["run", "--case", "high everything"]);
    let steps = one["results"][0]["steps"].as_array().unwrap();
    let detail = |id: &str| &steps.iter().find(|s| s["step"] == id).unwrap()["detail"];
    // The lookup: XX is in no row, the default holds.
    assert_eq!(
        detail("00-classify-country")["classifiers"][0],
        json!({"value": "XX", "class": "high", "row": null})
    );
    // The filter: the rows of its list and which of them counted.
    let filter = &detail("01-history-counts")["filters"][0];
    assert_eq!(filter["looked"], json!(4));
    assert_eq!(filter["counted"], json!([0, 1, 2, 3]));
    assert_eq!(
        detail("01-history-counts")["lists"]["history"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    // The rules: how far each held, what it gave, and what kept the third from firing.
    let rules = detail("02-rules")["rules"].as_array().unwrap();
    assert_eq!(rules[0]["degree"], json!(1.0));
    assert_eq!(rules[0]["result"], json!(0.6));
    assert_eq!(rules[2]["degree"], json!(0.0));
    assert_eq!(rules[2]["weakest"]["input"], json!("risk"));
    assert!(detail("03-score").is_null());
    // All cases at once: values only.
    let all = run(&["run"]);
    let any = (all["results"].as_array().unwrap().iter())
        .flat_map(|r| r["steps"].as_array().unwrap())
        .any(|s| s.get("detail").is_some());
    assert!(!any);
    // A what-if is one case: told in detail.
    let tried = run(&[
        "what-if",
        "--case",
        "high everything",
        "--input",
        r#"{"country": "CH"}"#,
    ]);
    let steps = tried["results"][0]["steps"].as_array().unwrap();
    assert_eq!(steps[0]["detail"]["classifiers"][0]["row"], json!(0));
}
