//! What the project form could not say before: a block implemented by a
//! library resource, the bundle of one role, the profiles of each step,
//! formula sets in the overview and large library files.

use serde_json::{Value, json};

use crate::support::Solution;

const CHAIN: &str = "library: models
processor_resources:
  - label: chain
    version: 1
    reads: [request]
    processors:
      - script: s/score.rhai
      - metric: {name: counted, with: {name: scored}, value: score.points}
blocks:
  chain:
    version: 1.0.0
    inputs: {request: {type: map}}
    outputs: {points: {type: number}}
    implementation: {resource: chain@1, output: {points: \"${nodes.score.points}\"}}
";

#[test]
fn a_library_resource_implements_a_block() {
    let solution = Solution::new(&[
        ("library/models.yaml", CHAIN),
        ("s/score.rhai", "#{points: nodes.request.amount * 2}"),
    ]);
    let compiled =
        decyra_authoring::compile(solution.path(), None).unwrap_or_else(|p| panic!("{p:?}"));
    let text = &compiled.files["decyra-compiled/blocks.yaml"];
    let doc: Value = serde_saphyr::from_str(text).unwrap();
    assert_eq!(
        (&doc["kind"], &doc["metadata"]["name"]),
        (&json!("Block"), &json!("chain"))
    );
    let spec: decyra_model::block::BlockSpec = serde_json::from_value(doc["spec"].clone()).unwrap();
    assert_eq!(spec.library, "models");
    let nodes = &doc["spec"]["implementation"]["composite"]["nodes"];
    let ids: Vec<&str> = nodes
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["request", "score", "counted"]);
    assert_eq!(nodes[0]["scriptRef"], "decyra-input-request");
    assert_eq!(nodes[2]["name"], "scored");
    assert_eq!(nodes[2]["value"], "${nodes.score.points}");
    assert_eq!(nodes[2]["dependsOn"], json!(["score"]));
    assert_eq!(
        compiled.files["decyra-compiled/inputs/request.rhai"],
        "event.input.request\n"
    );
    assert!(compiled.files["decyra-compiled/scripts.yaml"].contains("decyra-input-request"));
}

/// Settings that name fields, not values, stay names in the block's nodes:
/// `fields: [request]` of a `data` step is a column, not the input.
#[test]
fn field_names_of_a_resource_step_stay_names() {
    let chain = CHAIN.replace(
        "      - script: s/score.rhai\n",
        "      - data: {name: table, file: t.json, fields: [request, factor]}\n      - script: s/score.rhai\n",
    );
    let solution = Solution::new(&[
        ("library/models.yaml", &chain),
        (
            "s/score.rhai",
            "#{points: nodes.request.amount * nodes.table.factor}",
        ),
        ("t.json", "{\"request\": 1, \"factor\": 2}"),
    ]);
    let compiled =
        decyra_authoring::compile(solution.path(), None).unwrap_or_else(|p| panic!("{p:?}"));
    let doc: Value =
        serde_saphyr::from_str(&compiled.files["decyra-compiled/blocks.yaml"]).unwrap();
    let nodes = doc["spec"]["implementation"]["composite"]["nodes"]
        .as_array()
        .unwrap()
        .clone();
    let table = nodes.iter().find(|n| n["id"] == "table").unwrap();
    assert_eq!(table["fields"], json!(["request", "factor"]));
}

#[test]
fn a_block_names_its_resource_with_a_version() {
    let solution = Solution::new(&[
        (
            "library/models.yaml",
            &CHAIN.replace("resource: chain@1", "resource: chain"),
        ),
        ("s/score.rhai", "#{points: 1}"),
    ]);
    let problems = solution.problems();
    assert!(
        problems[0].contains("expected `implementation: {resource: <label>@<version>"),
        "{problems:?}"
    );
}

/// Two roles: `api` with stream `a`, `ops` with `b`; each uses its own
/// store and resource (with tests) and has a test suite.
fn two_roles() -> Solution {
    let resource = |label: &str, store: &str| {
        format!(
            "  - label: {label}\n    version: 1\n    processors:\n      - {{data: {{name: {label}, file: t.json, if: \"'{store}' != ''\"}}}}\n      - {{lookup: {{name: {label}_l, datasourceRef: {store}}}}}\n    tests: [{{name: c, request: {{payload: {{}}}}}}]\n"
        )
    };
    let library = format!(
        "library: l\nprocessor_resources:\n{}{}",
        resource("ra", "sa"),
        resource("rb", "sb")
    );
    let suite = |stream: &str| {
        format!(
            "apiVersion: decyra.io/v1alpha1\nkind: TestSuite\nmetadata: {{name: {stream}}}\nspec:\n  pipeline: {stream}\n  cases: []\n"
        )
    };
    let solution = Solution::new(&[
        ("t.json", "{}"),
        ("library/l.yaml", &library),
        (
            "streams/a.yaml",
            "input: {http: POST /a}\npipeline: {processors: [{resource: ra}]}\n",
        ),
        (
            "streams/b.yaml",
            "input: {http: POST /b}\npipeline: {processors: [{resource: rb}]}\n",
        ),
        ("tests/a.yaml", &suite("a")),
        ("tests/b.yaml", &suite("b")),
    ]);
    solution.write(
        "server.yaml",
        "server: demo\nroles: {api: [a], ops: [b]}\nstores: {sa: {type: memory}, sb: {type: memory}}\n",
    );
    solution
}

#[test]
fn the_bundle_of_a_role_holds_only_what_its_streams_use() {
    let solution = two_roles();
    let all = decyra_authoring::compile(solution.path(), None).unwrap_or_else(|p| panic!("{p:?}"));
    assert!(
        all.files
            .contains_key("decyra-compiled/resources/resource-rb-1.yaml")
    );
    let api =
        decyra_authoring::compile(solution.path(), Some("api")).unwrap_or_else(|p| panic!("{p:?}"));
    let files: Vec<&String> = api.files.keys().collect();
    assert_eq!(
        files,
        [
            "decyra-compiled/resources/resource-ra-1.yaml",
            "decyra-compiled/scripts.yaml",
            "decyra-compiled/server.yaml",
            "decyra-compiled/sources.json",
            "decyra-compiled/streams/a.yaml",
            "decyra-compiled/unset.rhai",
        ]
    );
    let stores = &api.files["decyra-compiled/server.yaml"];
    assert!(
        stores.contains("\"sa\"") && !stores.contains("\"sb\""),
        "{stores}"
    );
    assert_eq!(api.copies, ["t.json", "tests/a.yaml"]);
}

#[test]
fn every_step_names_the_profiles_it_touches() {
    let read = "{profile_read: {name: r, datasourceRef: p, schemaRef: p.json, keys: [{profile: card, entity: x}], overlay: {}}}";
    let update = "{profile_update: {name: u, datasourceRef: p, schemaRef: p.json, mode: replace, changes: [{profile: card}, {profile: device}]}}";
    let take = "{profile_pending_take: {name: t, datasourceRef: held}}";
    let stream = format!(
        "input: {{http: POST /s}}\npipeline: {{processors: [{read}, {update}, {take}, {{script: s/x.rhai}}]}}\n"
    );
    let solution = Solution::new(&[
        ("p.json", "{}"),
        ("s/x.rhai", "1"),
        ("streams/s.yaml", &stream),
    ]);
    let model = decyra_authoring::stream_model(solution.path(), "s")
        .unwrap()
        .unwrap();
    let profiles: Vec<&Value> = (model["processors"].as_array().unwrap().iter())
        .map(|n| &n["profiles"])
        .collect();
    assert_eq!(
        profiles,
        [
            &json!([{"schema": "p.json", "store": "p", "profile": "card", "mode": "read", "reason": "with held contributions (overlay)"}]),
            &json!([{"schema": "p.json", "store": "p", "profile": "card", "mode": "write"},
                    {"schema": "p.json", "store": "p", "profile": "device", "mode": "write"}]),
            &json!([{"schema": null, "store": "held", "profile": null, "mode": "take", "reason": "takes held contributions (profile_pending_take)"}]),
            &json!([]),
        ]
    );
}

#[test]
fn the_overview_lists_formula_sets_with_their_consumers() {
    let library = "library: f\nformula_sets:\n  price: {version: 2, set: {net: \"event.amount * 2\"}, outputs: [net]}\n";
    let stream = "input: {http: POST /s}\npipeline: {processors: [{formula: price}]}\n";
    let solution = Solution::new(&[("library/f.yaml", library), ("streams/s.yaml", stream)]);
    let overview = decyra_authoring::overview(solution.path()).unwrap();
    assert_eq!(
        overview["formulaSets"],
        json!([{"name": "price", "version": "2", "source": {"file": "library/f.yaml", "line": 3},
                "consumers": [{"stream": "s", "file": "streams/s.yaml", "line": 2}], "unused": false}])
    );
    let steps = solution.steps("s");
    assert!(steps[0]["formula"].get("version").is_none(), "{steps:?}");
}

/// A library file of `lists` lists of `items` numbers each.
fn numbers(lists: usize, items: usize) -> String {
    let list = format!("[{}0]\n", "0,".repeat(items - 1));
    let mut text = String::from("library: big\nformula_sets:\n  big:\n    tables:\n");
    for _ in 0..lists {
        text.push_str("      - ");
        text.push_str(&list);
    }
    text
}

#[test]
fn a_large_library_file_compiles_and_one_too_large_says_what_to_do() {
    let solution = Solution::new(&[("library/big.yaml", &numbers(3, 100_000))]);
    assert_eq!(solution.problems(), Vec::<String>::new());
    solution.write("library/big.yaml", &numbers(21, 100_000));
    let problems = solution.problems();
    assert!(
        problems[0].starts_with("library/big.yaml:")
            && problems[0].contains("one file per resource"),
        "{problems:?}"
    );
}

#[test]
fn sections_name_the_phase_of_every_step() {
    let library = "library: l\nprocessor_resources:\n  - label: hist\n    version: 1\n    section: Historien\n    processors:\n      - script: s/a.rhai\n      - {section: Merkmale, script: s/b.rhai}\n";
    let stream = "input: {http: POST /s}\npipeline:\n  processors:\n    - {section: Vorverarbeitung, script: s/c.rhai}\n    - resource: hist\n    - {section: Scores, resource: hist2}\n";
    let other = library
        .replace("label: hist\n", "label: hist2\n")
        .replace("s/a.rhai", "s/d.rhai")
        .replace("s/b.rhai", "s/e.rhai");
    let solution = Solution::new(&[
        ("library/l.yaml", library),
        ("library/m.yaml", &other.replace("library: l", "library: m")),
        ("s/a.rhai", "1"),
        ("s/b.rhai", "1"),
        ("s/c.rhai", "1"),
        ("s/d.rhai", "1"),
        ("s/e.rhai", "1"),
        ("streams/s.yaml", stream),
    ]);
    let model = decyra_authoring::stream_model(solution.path(), "s")
        .unwrap()
        .unwrap();
    let nodes = &model["processors"];
    let sections = |n: &Value| -> Vec<Value> {
        (n["children"].as_array().unwrap().iter())
            .map(|c| c["section"].clone())
            .collect()
    };
    assert_eq!(nodes[0]["section"], "Vorverarbeitung");
    assert_eq!(sections(&nodes[1]), [json!("Historien"), json!("Merkmale")]);
    assert_eq!(nodes[2]["section"], "Scores");
    assert_eq!(sections(&nodes[2]), [json!("Historien"), json!("Merkmale")]);
    let steps = solution.steps("s");
    assert!(
        steps.iter().all(|s| !s.to_string().contains("section")),
        "{steps:?}"
    );
}
