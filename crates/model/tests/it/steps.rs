//! Steps: lowering to nodes, the contract check with slots and types, and
//! the rewrite of step names in expressions.

use decyra_model::contract::{Contract, Param, ValueType};
use decyra_model::steps::{Slot, Step, check, rewrite};
use decyra_model::{Bundle, Code, Position, load_dir, load_dir_partly};
use serde_json::json;

use crate::support::dir_with;

const PIPELINE: &str = r#"apiVersion: decyra.io/v1alpha1
kind: Pipeline
metadata: {name: assess}
spec:
  defaults: {timeoutMs: 40, onError: skip}
  steps:
    - lookup: {name: country, source: places, key: event.country}
    - score: {amount: event.amount, country: country.code}
    - zone@1: {score: score.points, review_from: 600, if: "country.found && score.points > 1"}
    - respond: {body: {zone: "${zone.zone}", n: "${score.points}"}, timeoutMs: 5}
"#;

const BLOCK: &str = r"apiVersion: decyra.io/v1alpha1
kind: Block
metadata: {name: zone}
spec:
  library: risk
  version: 1.2.0
  inputs: {score: {type: number}}
  outputs: {zone: {type: text}}
  settings: {review_from: {type: number, default: 600}}
  implementation: {rhai: {scriptRef: zone}}
";

const OTHERS: &str = "apiVersion: decyra.io/v1alpha1\nkind: Script\nmetadata: {name: zone}\nspec: {file: zone.rhai}\n---\napiVersion: decyra.io/v1alpha1\nkind: Datasource\nmetadata: {name: places}\nspec: {type: memory}\n";

fn bundle(pipeline: &str) -> Bundle {
    let files = [
        ("pipeline.yaml", pipeline),
        ("block.yaml", BLOCK),
        ("others.yaml", OTHERS),
        ("zone.rhai", "#{}"),
    ];
    load_dir(&dir_with(&files)).expect("bundle loads")
}

/// The contracts a registry would give, for the check.
fn contracts(_: usize, step: &Step) -> Result<Contract, String> {
    let number = ValueType::Number;
    Ok(match step.block_name() {
        "lookup" => Contract::new("lookup", "1.0.0")
            .input("key", ValueType::Text)
            .param("source", Param::new(ValueType::Text).refers_to_source())
            .output("found", ValueType::Bool)
            .output("code", ValueType::Text),
        "score" => (Contract::new("score", "1.0.0")
            .input("amount", number)
            .input("country", ValueType::Text))
        .output("points", number),
        "respond" => {
            Contract::new("respond", "1.0.0").param("body", Param::new(ValueType::Any).dynamic())
        }
        "zone" => Contract::of_block("zone", &bundle(PIPELINE).blocks["zone@1.2.0"].spec),
        other => return Err(format!("no block '{other}'")),
    })
}

#[test]
fn steps_are_lowered_to_nodes_in_order() {
    let bundle = bundle(PIPELINE);
    let nodes = &bundle.pipelines["assess"].spec.nodes;
    let ids: Vec<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["country", "score", "zone", "respond"]);
    assert_eq!(nodes[1].depends_on, ["country"]);
    assert_eq!(nodes[1].timeout_ms, Some(40), "defaults apply");
    // The bundle block, resolved to its version; step names in the condition.
    assert_eq!(
        (nodes[2].kind.as_str(), &nodes[2].config["block"]),
        ("block", &json!("zone@1.2.0"))
    );
    assert_eq!(
        nodes[2].when.as_deref(),
        Some("nodes.country.found && nodes.score.points > 1")
    );
    assert_eq!(nodes[2].depends_on, ["country", "score"]);
    // The answer waits for every earlier step; its own deadline wins.
    assert_eq!(nodes[3].depends_on, ["country", "score", "zone"]);
    assert_eq!(
        nodes[3].config["body"],
        json!({"zone": "${nodes.zone.zone}", "n": "${nodes.score.points}"})
    );
    assert_eq!(nodes[3].timeout_ms, Some(5));
}

#[test]
fn the_check_resolves_inputs_to_slots() {
    let bundle = bundle(PIPELINE);
    let layout = check(&bundle, &bundle.pipelines["assess"], &contracts).expect("fits");
    let score = &layout[1];
    assert_eq!(score.inputs[0].slot, Slot::Event(vec!["amount".into()]));
    assert_eq!(
        score.inputs[1].slot,
        Slot::Step {
            index: 0,
            path: vec!["code".into()]
        }
    );
    assert_eq!(score.inputs[1].found, ValueType::Text);
    assert_eq!(
        score.inputs[1].slot.expression(&layout),
        "nodes.country.code"
    );
    assert_eq!(
        layout[2].inputs[0].slot.expression(&layout),
        "nodes.score.points"
    );
    assert_eq!(layout[2].value, ValueType::Record);
}

fn problems(pipeline: &str) -> Vec<(Code, Option<Position>, String)> {
    let bundle = bundle(pipeline);
    let found = check(&bundle, &bundle.pipelines["assess"], &contracts).expect_err("problems");
    found
        .into_iter()
        .map(|d| (d.code, d.position, d.message))
        .collect()
}

#[test]
fn types_names_and_order_are_checked_where_declared() {
    let wrong = PIPELINE
        .replace("country: country.code}", "country: country.found}")
        .replace("score: score.points,", "score: later.x,")
        .replace("source: places,", "source: nowhere, colour: red,");
    let found = problems(&wrong);
    let by = |code: Code| found.iter().find(|p| p.0 == code).expect("reported");
    let mut codes: Vec<&str> = found.iter().map(|p| p.0.as_str()).collect();
    codes.sort_unstable();
    assert_eq!(
        codes,
        [
            "missing-ref",
            "type-mismatch",
            "unknown-field",
            "unknown-value"
        ]
    );
    let at = |line, column| Some(Position { line, column });
    let mismatch = by(Code::TypeMismatch);
    assert_eq!(mismatch.1, at(8, 37));
    assert!(
        mismatch.2.contains("expected text, found bool"),
        "{}",
        mismatch.2
    );
    assert!(
        by(Code::UnknownValue)
            .2
            .contains("[event, meta, country, score]")
    );
    assert_eq!(by(Code::UnknownField).1, at(7, 48));
}

#[test]
fn a_later_value_points_at_both_places() {
    let late = PIPELINE.replace("amount: event.amount", "amount: zone.zone");
    let found = problems(&late);
    assert_eq!(found[0].0, Code::LateValue);
    assert_eq!(
        found[1].1,
        Some(Position { line: 9, column: 7 }),
        "where zone is declared"
    );
}

#[test]
fn missing_inputs_and_literal_types_are_reported() {
    let found = problems(
        &PIPELINE
            .replace("amount: event.amount, ", "")
            .replace("review_from: 600", "review_from: high"),
    );
    let codes: Vec<Code> = found.iter().map(|p| p.0).collect();
    assert_eq!(codes, [Code::MissingInput, Code::TypeMismatch]);
}

#[test]
fn step_names_are_unique_and_not_reserved() {
    let twice = PIPELINE.replace("score: {amount", "lookup: {name: country, amount");
    let dir = dir_with(&[
        ("p.yaml", &twice),
        ("block.yaml", BLOCK),
        ("o.yaml", OTHERS),
        ("zone.rhai", ""),
    ]);
    let (_, diagnostics) = load_dir_partly(&dir).unwrap();
    assert_eq!(diagnostics[0].code, Code::Duplicate);
    assert_eq!(
        diagnostics[0].position,
        Some(Position { line: 8, column: 7 })
    );
    let reserved = PIPELINE.replace("name: country", "name: event");
    let dir = dir_with(&[
        ("p.yaml", &reserved),
        ("block.yaml", BLOCK),
        ("o.yaml", OTHERS),
        ("zone.rhai", ""),
    ]);
    assert_eq!(load_dir_partly(&dir).unwrap().1[0].code, Code::Name);
}

#[test]
fn a_step_is_one_block_call() {
    let two = PIPELINE.replace("- respond: {", "- respond: {}\n      score: {");
    let dir = dir_with(&[
        ("p.yaml", &two),
        ("block.yaml", BLOCK),
        ("o.yaml", OTHERS),
        ("zone.rhai", ""),
    ]);
    let found = &load_dir_partly(&dir).unwrap().1[0];
    assert_eq!(found.code, Code::Spec);
    assert!(
        found.message.contains("expected one block call"),
        "{}",
        found.message
    );
}

#[test]
fn rewrite_touches_only_step_names() {
    let known = |n: &str| matches!(n, "country" | "score");
    let (text, used) = rewrite::expression(
        r#"country.found && x.country == "country" && size(score) > 0 && #{country: score} != () // country"#,
        &known,
    );
    assert_eq!(
        text,
        r#"nodes.country.found && x.country == "country" && size(nodes.score) > 0 && #{country: nodes.score} != () // country"#
    );
    assert_eq!(used.into_iter().collect::<Vec<_>>(), ["country", "score"]);
    let (text, _) = rewrite::template(r"id-${country.code}-\${score}-`${score}`", &known);
    // In a template, text outside `${…}` is text, backticks too.
    assert_eq!(text, r"id-${nodes.country.code}-\${score}-`${nodes.score}`");
    let (text, _) = rewrite::expression("`n ${score.points} country`", &known);
    assert_eq!(text, "`n ${nodes.score.points} country`");
    // A setting placeholder names a setting, not a value.
    let (text, used) = rewrite::template("${setting:country-rate} = ${score}", &known);
    assert_eq!(text, "${setting:country-rate} = ${nodes.score}");
    assert_eq!(used.into_iter().collect::<Vec<_>>(), ["score"]);
}

#[test]
fn the_schema_has_a_step_form_per_block() {
    let blocks = [
        contracts(0, &step("lookup")).unwrap(),
        contracts(0, &step("score")).unwrap(),
    ];
    let schema = decyra_model::schema::bundle_schema(&blocks);
    let alternatives = schema["definitions"]["Step"]["anyOf"].as_array().unwrap();
    assert_eq!(alternatives.len(), 3);
    let lookup = &alternatives[0]["patternProperties"]["^lookup(@[0-9][0-9.]*)?$"];
    assert_eq!(lookup["required"], json!(["key", "source"]));
    assert_eq!(lookup["additionalProperties"], json!(false));
    assert!(
        schema["properties"]["kind"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("TestSuite"))
    );
    assert!(schema["definitions"]["PipelineSpec"]["properties"]["steps"].is_object());
}

fn step(block: &str) -> Step {
    serde_json::from_value(json!({ block: {} })).unwrap()
}
