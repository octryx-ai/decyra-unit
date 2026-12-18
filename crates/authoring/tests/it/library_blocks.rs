//! Blocks of the library by name (`blocks: {<name>: {fuzzy: …}}`): as a
//! step with the call's settings over the library's, through `BLOCK` in a
//! formula set, unknown names, the overview; references relative to their
//! file.

use serde_json::{Value, json};

use crate::support::Solution;

const LIBRARY: &str = "library: cuc
blocks:
  risk_u20:
    fuzzy: {from: \"${input}\", model: \"./models/u20.yaml#\", fired: 2}
  cls_u07:
    classify: {model: \"./models/07.yaml#\"}
  spare:
    classify: {model: \"models/spare.json#\"}
formula_sets:
  scored:
    set: {via: \"BLOCK(\\\"risk_u20\\\", RECORD(\\\"amount\\\", event.amount))\"}
processor_resources:
  - label: u20
    version: 1
    processors:
      - {include: units/score.yaml}
";

const UNIT: &str = "- fuzzy: {name: direct, from: event, model: \"../models/u20.yaml#/model\"}
";

const STREAM: &str = "input: {http: POST /s}
pipeline:
  processors:
    - block: risk_u20
      from: event
      fired: 5
    - block: {use: cls_u07, name: kind, from: event}
    - formula: scored
    - resource: u20
";

fn solution(stream: &str) -> Solution {
    Solution::new(&[
        ("library/cuc/u20/blocks.yaml", LIBRARY),
        ("library/cuc/u20/units/score.yaml", UNIT),
        ("library/cuc/u20/models/u20.yaml", "model: {inputs: []}\n"),
        ("library/cuc/u20/models/07.yaml", "classifiers: []\n"),
        ("streams/s.yaml", stream),
    ])
}

fn body(step: &Value) -> &Value {
    step.as_object().unwrap().values().next().unwrap()
}

#[test]
fn a_library_block_is_a_step_with_the_call_settings_over_its_own() {
    let solution = solution(STREAM);
    let steps = solution.steps("s");
    let risk = body(&steps[0]);
    assert!(steps[0].get("fuzzy").is_some(), "{}", steps[0]);
    assert_eq!(
        (&risk["name"], &risk["from"], &risk["fired"], &risk["model"]),
        (
            &json!("risk_u20"),
            &json!("event"),
            &json!(5),
            &json!("library/cuc/u20/models/u20.yaml#")
        )
    );
    let kind = body(&steps[1]);
    assert!(steps[1].get("classify").is_some(), "{}", steps[1]);
    assert_eq!(
        (&kind["name"], &kind["from"]),
        (&json!("kind"), &json!("event"))
    );
    // A relative reference in an included unit is relative to the unit.
    assert_eq!(
        body(&steps[3])["model"],
        json!("library/cuc/u20/models/u20.yaml#/model")
    );
}

#[test]
fn formulas_link_only_required_models() {
    let solution = solution(STREAM);
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    let text = &compiled.files["decyra-compiled/library-blocks.yaml"];
    assert!(text.contains("kind: Models"), "{text}");
    assert!(
        text.contains("    risk_u20: {\"fuzzy\":{\"from\":\"${input}\",\"model\":\"library/cuc/u20/models/u20.yaml#\",\"fired\":2}}"),
        "{text}"
    );
    // Only the blocks something calls by name.
    assert!(
        !text.contains("cls_u07") && !text.contains("spare"),
        "{text}"
    );
    assert!(
        !compiled
            .files
            .contains_key("decyra-compiled/library-blocks.rhai")
    );
}

#[test]
fn an_unknown_library_block_is_a_problem_at_its_call() {
    let stream = "input: {http: POST /s}
pipeline:
  processors:
    - block: nope
";
    let solution = solution(stream);
    assert_eq!(
        solution.problems(),
        ["streams/s.yaml:4 unknown-resource no block 'nope' in the library (blocks:)"]
    );
}

#[test]
fn the_overview_lists_library_blocks_with_their_users() {
    let solution = solution(STREAM);
    let overview = decyra_authoring::overview(solution.path()).unwrap();
    let blocks = overview["blocks"].as_array().unwrap();
    let risk = &blocks[0];
    assert_eq!(
        (&risk["name"], &risk["block"]),
        (&json!("risk_u20"), &json!("fuzzy"))
    );
    assert_eq!(
        risk["usedBy"],
        json!([
            {"stream": "s", "file": "streams/s.yaml", "line": 4, "step": "risk_u20"},
            {"formulaSet": "scored", "file": "library/cuc/u20/blocks.yaml", "line": 10}
        ])
    );
    assert_eq!(blocks[1]["usedBy"][0]["step"], json!("kind"));
    assert_eq!(
        (&blocks[2]["name"], &blocks[2]["unused"]),
        (&json!("spare"), &json!(true))
    );
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    let warned: Vec<&str> = (compiled.warnings.iter())
        .map(|d| d.message.as_str())
        .collect();
    assert!(
        warned.contains(&"library block 'spare' is not used by any stream (directly, through another resource or a block of the library); call it or remove it"),
        "{warned:?}"
    );
}

#[test]
fn a_relative_reference_may_not_leave_the_solution() {
    let library = "library: x
blocks:
  far: {classify: {model: \"../../../../x.yaml#\"}}
";
    let solution = Solution::new(&[("library/x.yaml", library)]);
    let problems = solution.problems();
    assert!(
        problems.contains(
            &"library/x.yaml:3 authoring '../../../../x.yaml#': outside the solution and its shared folders".to_owned()
        ),
        "{problems:?}"
    );
}
