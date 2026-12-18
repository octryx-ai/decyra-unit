//! `formula: {set, name, bind}`: one library set called per entity, each
//! call reading its own steps; reads, lanes and the overview see the bound
//! names.

use serde_json::json;

use crate::support::Solution;

const LIBRARY: &str = "library: f
formula_sets:
  update: {set: {total: \"entity_in.amount * 2\"}}
";

const STREAM: &str = "input: {http: POST /s}
pipeline:
  processors:
    - formula: {name: card_in, formula: \"event.card\"}
    - formula: {name: wire_in, formula: \"event.wire\"}
    - branch:
        - formula: {set: update, name: card_update, bind: {entity_in: card_in}}
        - formula: {set: update, name: wire_update, bind: {entity_in: wire_in}}
";

fn solution(stream: &str) -> Solution {
    Solution::new(&[("library/f.yaml", LIBRARY), ("streams/s.yaml", stream)])
}

#[test]
fn each_call_is_a_step_with_its_name_and_bind() {
    let solution = solution(STREAM);
    let steps = solution.steps("s");
    let card = &steps[2]["formula"];
    assert_eq!(
        (&card["name"], &card["bind"], &card["set"], &card["after"]),
        (
            &json!("card_update"),
            &json!({"entity_in": "card_in"}),
            &json!({"total": "entity_in.amount * 2"}),
            &json!(["wire_in"])
        )
    );
    assert_eq!(steps[3]["formula"]["bind"], json!({"entity_in": "wire_in"}));
    let model = decyra_authoring::stream_model(solution.path(), "s")
        .unwrap()
        .unwrap();
    let lanes = &model["processors"][2]["lanes"];
    assert_eq!(
        (
            &lanes[0][0]["reads"],
            &lanes[1][0]["reads"],
            &lanes[0][0]["set"]
        ),
        (&json!(["card_in"]), &json!(["wire_in"]), &json!("update"))
    );
    let overview = decyra_authoring::overview(solution.path()).unwrap();
    let consumers = &overview["formulaSets"][0]["consumers"];
    assert_eq!(
        consumers[1],
        json!({"stream": "s", "file": "streams/s.yaml", "line": 8,
               "name": "wire_update", "bind": {"entity_in": "wire_in"}})
    );
}

#[test]
fn a_bound_step_of_a_parallel_lane_is_a_lane_read() {
    let stream = "input: {http: POST /s}
pipeline:
  processors:
    - branch:
        - formula: {name: card_in, formula: \"event.card\"}
        - formula: {set: update, name: card_update, bind: {entity_in: card_in}}
";
    assert_eq!(
        solution(stream).problems(),
        [
            "streams/s.yaml:6 lane-read 'card_update' reads 'card_in', which a parallel lane of the branch writes"
        ]
    );
}

#[test]
fn a_call_takes_only_name_bind_and_if() {
    let stream = "input: {http: POST /s}
pipeline:
  processors:
    - formula: {set: update, bind: [card_in], outputs: [total]}
    - formula: {set: nothing, name: x}
";
    assert_eq!(
        solution(stream).problems(),
        [
            "streams/s.yaml:4 authoring unknown key 'outputs'; expected one of [name, bind, bindOptional, if]",
            "streams/s.yaml:4 authoring bind: expected a mapping of step names, `{read: instead}`",
            "streams/s.yaml:5 unknown-resource no formula set 'nothing' in the library (formula_sets:)",
        ]
    );
}
