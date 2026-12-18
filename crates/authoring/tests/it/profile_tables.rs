//! Profile types chosen at run time, narrowed by what the model can follow:
//! a field of a `data` step (a table of the bundle) read from its file,
//! only the texts that flow into `profile:`, a table alias passed to a
//! module (a guess, marked), a table field written in the step, and the
//! types a take returns from the steps holding them in the same store.

use serde_json::{Value, json};

use crate::support::Solution;

const SCHEMA: &str = r#"{"card": {}, "device": {}, "email": {}, "ip": {}, "merchant": {}}"#;

/// The table file: one field of types (and a foreign value), one of other
/// settings.
const TABLE: &str =
    r#"{"kinds": ["device", "email", "not-a-type"], "ids": {"ip": 1}, "hourly": 3600}"#;

const SCRIPTS: &str = "apiVersion: decyra.io/v1alpha1
kind: Script
metadata: {name: parts}
spec: {file: s/parts.rhai}
";

fn solution(stream: &str, scripts: &[(&str, &str)]) -> Solution {
    let mut files = vec![
        ("p.json", SCHEMA),
        ("t/tables.json", TABLE),
        ("scripts.yaml", SCRIPTS),
        ("streams/s.yaml", stream),
    ];
    files.extend_from_slice(scripts);
    Solution::new(&files)
}

fn profiles_of(solution: &Solution, step: &str) -> Value {
    let model = decyra_authoring::stream_model(solution.path(), "s")
        .unwrap()
        .unwrap();
    let nodes = model["processors"].as_array().unwrap();
    let node = nodes.iter().find(|n| n["name"] == step).unwrap();
    node["profiles"].clone()
}

const DATA: &str = "{data: {name: tables, file: t/tables.json}}";
const READ: &str =
    "{profile_read: {name: r, datasourceRef: p, schemaRef: p.json, keys: \"${keys}\"}}";

#[test]
fn a_table_field_that_flows_into_the_type_gives_its_types() {
    // `kind` comes from the event, guarded by the table's list; the second
    // loop adds a text. "card" is a text of the script but not a type.
    let keys = "let types = nodes.tables.kinds; let out = [];\n\
        for kind in event.keys.keys() { if !types.contains(kind) { continue; } out.push(#{profile: kind, entity: event.keys[kind]}); }\n\
        if event.keys.contains(\"card\") { for kind in [\"merchant\"] { out.push(#{profile: kind, entity: event.keys.card}); } }\nout";
    let stream = format!(
        "input: {{http: POST /s}}\npipeline: {{processors: [{DATA}, {{script: s/keys.rhai}}, {READ}]}}\n"
    );
    let solution = solution(&stream, &[("s/keys.rhai", keys)]);
    assert_eq!(
        profiles_of(&solution, "r"),
        json!([{"schema": "p.json", "store": "p", "profile": null, "mode": "read",
                "reason": "chosen at run time from keys (script s/keys.rhai)",
                "candidates": ["device", "email", "merchant"], "exhaustive": true,
                "source": "table tables.kinds"}])
    );
    let overview = decyra_authoring::overview(solution.path()).unwrap();
    assert_eq!(overview["profiles"][0]["unresolved"], json!([]));
}

#[test]
fn a_table_passed_to_a_module_is_a_marked_guess() {
    // The type goes through a list of parts: not followed, so every type
    // the scripts name or hold in a table field they read, marked low.
    let keys = "import \"parts\" as parts;\nlet tb = nodes.tables;\nparts::of(event, tb)";
    let module = "fn of(e, tb) { let out = []; for kind in tb.ids { out.push([kind, e[kind]]); }\n\
        if e.card != () { out.push([\"card\", e.card]); }\n\
        let keys = []; for p in out { keys.push(#{profile: p[0], entity: p[1]}); } keys }";
    let stream = format!(
        "input: {{http: POST /s}}\npipeline: {{processors: [{DATA}, {{script: s/keys.rhai}}, {READ}]}}\n"
    );
    let solution = solution(&stream, &[("s/keys.rhai", keys), ("s/parts.rhai", module)]);
    assert_eq!(
        profiles_of(&solution, "r"),
        json!([{"schema": "p.json", "store": "p", "profile": null, "mode": "read",
                "reason": "chosen at run time from keys (script s/keys.rhai)",
                "candidates": ["card", "ip"], "exhaustive": false,
                "source": "table tables.ids", "confidence": "low"}])
    );
}

#[test]
fn a_list_that_grows_is_not_followed() {
    // `list` starts with one text, then grows from the event: unsure, so
    // the guess with every type the script names.
    let keys = "let list = [\"card\"]; list.push(event.kind);\n\
        if event.x == \"email\" { } for kind in list { #{profile: kind} }";
    let stream = format!(
        "input: {{http: POST /s}}\npipeline: {{processors: [{{script: s/keys.rhai}}, {READ}]}}\n"
    );
    let solution = solution(&stream, &[("s/keys.rhai", keys)]);
    let found = profiles_of(&solution, "r");
    assert_eq!(found[0]["candidates"], json!(["card", "email"]));
    assert_eq!(found[0]["confidence"], "low");
}

#[test]
fn a_table_field_written_in_the_step_gives_its_types() {
    let read = "{profile_read: {name: r, datasourceRef: p, schemaRef: p.json, keys: [{profile: \"${tables.kinds}\", entity: x}]}}";
    let stream = format!("input: {{http: POST /s}}\npipeline: {{processors: [{DATA}, {read}]}}\n");
    let solution = solution(&stream, &[]);
    assert_eq!(
        profiles_of(&solution, "r"),
        json!([{"schema": "p.json", "store": "p", "profile": null, "mode": "read",
                "reason": "chosen at run time from tables.kinds",
                "candidates": ["device", "email"], "exhaustive": true,
                "source": "table tables.kinds"}])
    );
}

#[test]
fn a_take_may_return_the_types_held_in_its_store() {
    let hold = "{profile_pending_add: {name: hold, datasourceRef: held, schemaRef: p.json, changes: \"${changes}\"}}";
    let changes =
        "[#{profile: \"card\", entity: event.card}, #{profile: \"device\", entity: event.device}]";
    let take = "{profile_pending_take: {name: take, datasourceRef: held}}";
    let write = "{profile_update: {name: w, datasourceRef: p, schemaRef: p.json, changes: \"${take.changes}\"}}";
    let stream = format!(
        "input: {{http: POST /s}}\npipeline: {{processors: [{{script: s/changes.rhai}}, {hold}]}}\n"
    );
    let solution = solution(&stream, &[("s/changes.rhai", changes)]);
    solution.write(
        "streams/sweep.yaml",
        &format!("input: {{http: POST /sweep}}\npipeline: {{processors: [{take}, {write}]}}\n"),
    );
    let model = decyra_authoring::stream_model(solution.path(), "sweep")
        .unwrap()
        .unwrap();
    assert_eq!(
        model["processors"][1]["profiles"],
        json!([{"schema": "p.json", "store": "p", "profile": null, "mode": "update",
                "reason": "chosen at run time from take.changes (held contributions taken)",
                "candidates": ["card", "device"], "exhaustive": true,
                "source": "held in held by s/hold"}])
    );
}

/// The model and the overview of a solution whose schema and table are
/// `schema` and `table` (paths, texts).
fn typed_by(schema: (&str, &str), table: (&str, &str)) -> (Value, Value) {
    let keys = "let types = nodes.tables.kinds; let out = [];\n\
        for kind in event.keys.keys() { if types.contains(kind) { out.push(#{profile: kind, entity: event.keys[kind]}); } }\nout";
    let stream = format!(
        "input: {{http: POST /s}}\npipeline: {{processors: [{DATA}, {{script: s/keys.rhai}}, {READ}]}}\n"
    )
    .replace("p.json", schema.0)
    .replace("t/tables.json", table.0);
    let solution = Solution::new(&[
        schema,
        table,
        ("scripts.yaml", SCRIPTS),
        ("streams/s.yaml", &stream),
        ("s/keys.rhai", keys),
    ]);
    let overview = decyra_authoring::overview(solution.path()).unwrap();
    (
        profiles_of(&solution, "r"),
        overview["profileTypes"].clone(),
    )
}

/// Schema and table in YAML: the same types as from the JSON files.
#[test]
fn a_yaml_schema_and_table_give_the_same_types() {
    let json = typed_by(("p.json", SCHEMA), ("t/tables.json", TABLE));
    let yaml_schema = "card: {}\ndevice: {}\nemail: {}\nip: {}\nmerchant: {}\n";
    let yaml_table = "kinds: [device, email, not-a-type]\nids: {ip: 1}\nhourly: 3600\n";
    let (profiles, types) = typed_by(("p.yaml", yaml_schema), ("t/tables.yml", yaml_table));
    let renamed = |v: &Value| v.to_string().replace("p.json", "p.yaml");
    assert_eq!(profiles.to_string(), renamed(&json.0));
    assert_eq!(types.to_string(), renamed(&json.1));
    let names: Vec<&str> = (types.as_array().unwrap().iter())
        .map(|t| t["type"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["card", "device", "email", "ip", "merchant"]);
    assert_eq!(profiles[0]["candidates"], json!(["device", "email"]));
    assert_eq!(profiles[0]["source"], "table tables.kinds");
}
