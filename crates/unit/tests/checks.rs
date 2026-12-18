//! Check and failure-path tests on the example closed unit.

mod common;
use common::*;
use decyra_unit::workbench::command;
use serde_json::json;

#[test]
fn check_reports_a_broken_formula_with_its_place() {
    // A syntax error: the entry, file, line and column come out of check.
    let dir = broken(
        "sequence/03-score/step.yaml",
        "IF(suspicion >= 40, \"review\", \"allow\"))",
        "IF(suspicion >= 40, \"review\"",
    );
    let p = first_problem(&dir);
    assert_eq!(p["severity"], json!("error"), "{p}");
    assert_eq!(p["code"], json!("formula"), "{p}");
    assert_eq!(p["file"], json!("sequence/03-score/step.yaml"), "{p}");
    assert!(p["line"].as_u64().unwrap() >= 1, "{p}");
}

#[test]
fn check_reports_an_unknown_function() {
    // An unknown function is a compile error (an unread name reads as blank, so
    // it is not — the language has no "unknown name" error).
    let unknown_fn = broken(
        "sequence/03-score/step.yaml",
        "- score: ROUNDSCORE(suspicion)",
        "- score: NOSUCHFN(suspicion)",
    );
    let p = first_problem(&unknown_fn);
    assert_eq!(p["code"], json!("formula"), "{p}");
    assert!(p["message"].as_str().unwrap().contains("NOSUCHFN"), "{p}");
    assert_eq!(p["file"], json!("sequence/03-score/step.yaml"), "{p}");
}

#[test]
fn check_reports_a_broken_model_and_broken_yaml() {
    // A model file that no longer parses as its kind.
    let bad_model = broken(
        "sequence/00-classify-country/model.yaml",
        "classifiers:",
        "classifiers: not-a-list",
    );
    assert!(
        !first_problem(&bad_model)["message"]
            .as_str()
            .unwrap()
            .is_empty(),
        "a broken model is a problem"
    );
    // A file that is not valid YAML at all.
    let bad_yaml = broken(
        "sequence/03-score/step.yaml",
        "",
        "- score: [unterminated\n",
    );
    assert_eq!(first_problem(&bad_yaml)["severity"], json!("error"));
}

#[test]
fn check_warns_on_an_undeclared_type() {
    // Drop country's type; check warns the input has no declared type.
    let dir = broken(
        "types.yaml",
        "text: [country, risk, action]",
        "text: [risk, action]",
    );
    let warning = check(&dir)["problems"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["code"] == json!("undeclared-type"))
        .cloned()
        .unwrap_or_else(|| panic!("no undeclared-type warning"));
    assert_eq!(warning["severity"], json!("warning"));
    assert!(
        warning["message"].as_str().unwrap().contains("country"),
        "{warning}"
    );
}

#[test]
fn check_warns_on_a_name_set_nowhere_with_a_suggestion() {
    let dir = broken(
        "sequence/03-score/step.yaml",
        "- score: ROUNDSCORE(suspicion)",
        "- score: suspcion",
    );
    let warning = check(&dir)["problems"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["code"] == json!("unknown-name"))
        .cloned()
        .unwrap_or_else(|| panic!("no unknown-name warning"));
    assert_eq!(warning["severity"], json!("warning"));
    let message = warning["message"].as_str().unwrap();
    assert!(
        message.contains("suspcion") && message.contains("suspicion"),
        "{message}"
    );
}

#[test]
fn run_on_a_broken_unit_answers_with_problems_not_a_bare_error() {
    let dir = broken(
        "sequence/03-score/step.yaml",
        "- score: ROUNDSCORE(suspicion)",
        "- score: NOSUCHFN(suspicion)",
    );
    let r = command(&["run".to_owned(), dir.to_string_lossy().into_owned()]).0;
    assert!(r.get("problems").is_some(), "{r}");
    assert!(r.get("error").is_none(), "{r}");
}
