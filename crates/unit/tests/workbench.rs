//! The workbench commands on the example closed unit (calc.yaml + sequence/):
//! describe, check, cases, run and what-if give the documented shapes.

mod common;
use common::*;
use serde_json::json;

#[test]
fn describe_maps_the_flow_to_the_sequence_folders() {
    let d = run(&["describe"]);
    assert_eq!(d["unit"]["set"], json!("shop_score"));
    // Every content step is mapped to its sequence folder, in order, each with
    // its kind and the title from the file's leading comment.
    let steps = d["steps"].as_array().unwrap();
    let ids: Vec<&str> = steps.iter().map(|s| s["id"].as_str().unwrap()).collect();
    assert_eq!(
        ids,
        [
            "00-classify-country",
            "01-history-counts",
            "02-rules",
            "03-score"
        ],
        "{d}"
    );
    let kinds: Vec<&str> = steps.iter().map(|s| s["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["classifier", "filter", "rule set", "formula step"]);
    let rules = steps.iter().find(|s| s["id"] == json!("02-rules")).unwrap();
    // The title is the worded folder name; the heading is the file's first line.
    assert_eq!(rules["title"], json!("Rules"));
    assert!(
        rules["heading"]
            .as_str()
            .unwrap()
            .contains("how suspicious"),
        "{rules}"
    );
    assert_eq!(rules["file"], json!("sequence/02-rules/model.yaml"));
}

#[test]
fn describe_gives_the_unit_header() {
    let u = run(&["describe"])["unit"].clone();
    assert_eq!(u["set"], json!("shop_score"));
    assert_eq!(u["name"], json!("shop-score"));
    assert_eq!(u["title"], json!("Shop risk score"));
    assert_eq!(u["version"], json!(1));
    assert_eq!(u["steps"], json!(4));
    assert_eq!(u["inputs"], json!(3));
    assert_eq!(u["outputs"], json!(5));
    assert_eq!(u["cases"], json!(2));
    assert!(
        u["heading"].as_str().unwrap().contains("shop-risk score"),
        "{u}"
    );
    assert!(
        u["description"]
            .as_str()
            .unwrap()
            .contains("purchase history"),
        "{u}"
    );
}

#[test]
fn describe_types_the_inputs() {
    let d = run(&["describe"]);
    let names: Vec<&str> = d["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["country", "amount", "history"]);
    // An input carries the stream name it maps from and its declared type.
    assert_eq!(find(&d, "inputs", "country")["stream"], json!("country"));
    assert_eq!(find(&d, "inputs", "country")["type"], json!("text"));
    assert_eq!(find(&d, "inputs", "amount")["type"], json!("number"));
}

#[test]
fn describe_types_the_outputs() {
    let d = run(&["describe"]);
    let names: Vec<&str> = d["outputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["risk", "recent_count", "suspicion", "score", "action"]
    );
    assert_eq!(
        find(&d, "outputs", "score")["type"],
        json!("whole number 0-100")
    );
    assert_eq!(
        find(&d, "outputs", "recent_count")["type"],
        json!("whole number 0-255")
    );
    assert_eq!(find(&d, "outputs", "action")["type"], json!("text"));
}

#[test]
fn check_has_no_problems_for_the_example() {
    // No false unknown-name warnings on a correct unit, either.
    assert_eq!(run(&["check"]), json!({"problems": []}));
}

#[test]
fn cases_run_and_what_if_answer() {
    let cases = run(&["cases"]);
    assert_eq!(cases["cases"].as_array().unwrap().len(), 2);

    let all = run(&["run"]);
    let results = all["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert!(results.iter().all(|r| r["equal"] == json!(true)), "{all}");
    let high = results
        .iter()
        .find(|r| r["case"] == json!("high everything"))
        .unwrap();
    assert_eq!(
        high["outputs"],
        json!({"risk": "high", "recent_count": 4.0, "suspicion": 81.0, "score": 81.0, "action": "block"})
    );
    // Per-step values are keyed by the sequence/NN id; the rule set gives suspicion.
    let rules_step = high["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["step"] == json!("02-rules"))
        .unwrap();
    assert_eq!(rules_step["values"], json!({"suspicion": 81.0}), "{high}");

    // what-if: a huge amount alone blocks, even from a safe country.
    let whatif = run(&[
        "what-if",
        "--case",
        "low risk home country",
        "--input",
        "{\"amount\": 900}",
    ]);
    let r = &whatif["results"][0];
    assert_eq!(
        r["outputs"],
        json!({"risk": "low", "recent_count": 1.0, "suspicion": 100.0, "score": 100.0, "action": "block"})
    );
    assert_eq!(r["equal"], json!(false));
}

#[test]
fn an_overlay_previews_a_change_without_touching_the_folder() {
    let overlay =
        "{\"sequence/03-score/step.yaml\": \"# score\\n- score: 7\\n- action: {text: hold}\\n\"}";
    let r = run(&["run", "--case", "high everything", "--overlay", overlay]);
    let out = &r["results"][0]["outputs"];
    assert_eq!(out["score"], json!(7.0), "{r}");
    assert_eq!(out["action"], json!("hold"), "{r}");
    // The folder on disk is unchanged: a plain run still scores 81.
    let plain = run(&["run", "--case", "high everything"]);
    assert_eq!(plain["results"][0]["outputs"]["score"], json!(81.0));
}

#[test]
fn functions_lists_platform_and_unit_functions() {
    let d = run(&["functions"]);
    let fns = d["functions"].as_array().unwrap();
    // A platform function: full signature, examples, no unit scope.
    let round = fns.iter().find(|f| f["name"] == json!("ROUND")).unwrap();
    assert_eq!(round["scope"], json!(null));
    assert!(
        round["signature"].as_str().unwrap().contains("ROUND"),
        "{round}"
    );
    assert!(round["examples"][0]["formula"].is_string());
    assert_eq!(round["params"][0]["name"], json!("x"));
    // The unit's own function: origin "unit", a scope marker, where it is
    // defined, and the real place the unit calls it.
    let own = fns
        .iter()
        .find(|f| f["name"] == json!("ROUNDSCORE"))
        .unwrap();
    assert_eq!(own["origin"], json!("unit"), "{own}");
    assert_eq!(own["scope"], json!("shop-score"), "{own}");
    assert_eq!(own["definedIn"]["file"], json!("functions.yaml"));
    assert_eq!(own["usedBy"]["count"], json!(1));
    assert_eq!(
        own["usedBy"]["places"][0]["file"],
        json!("sequence/03-score/step.yaml")
    );
}

#[test]
fn names_indexes_who_sets_and_reads_a_name() {
    // One name: the rule set sets suspicion, the score step reads it.
    let s = run(&["names", "--name", "suspicion"]);
    assert_eq!(s["type"], json!("whole number 0-100"));
    assert_eq!(s["setBy"][0]["step"], json!("02-rules"));
    assert_eq!(s["readBy"][0]["step"], json!("03-score"));
    assert!(s["readBy"][0]["line"].as_u64().unwrap() >= 1, "{s}");
    // The full index lists many names for search.
    let all = run(&["names"]);
    assert!(all["names"].as_array().unwrap().len() > 5, "{all}");
}

#[test]
fn a_missing_case_is_an_error_not_a_panic() {
    let r = run(&["run", "--case", "no such case"]);
    assert!(r["error"].as_str().is_some(), "{r}");
}
