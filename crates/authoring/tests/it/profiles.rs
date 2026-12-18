//! Every profile access resolved to schema and profile type: types written
//! as text, named in the script that produces `keys`/`changes` (also in a
//! module it imports), set by a setting, chosen at run time with
//! candidates, taken from held contributions, inside library resources and
//! blocks of the solution; and the overview per profile type, with the
//! documentation of a documented schema.

use serde_json::{Value, json};

use crate::support::Solution;

const SCHEMA: &str = r#"{"card": {}, "device": {}, "email": {}, "merchant": {}}"#;

const SCRIPTS: &str = "apiVersion: decyra.io/v1alpha1
kind: Script
metadata: {name: kinds}
spec: {file: s/kinds.rhai}
";

/// A stream reading `keys` from `keys.rhai` and writing `changes` from
/// `changes.rhai` (which imports `kinds`), with a setting and a take.
fn solution() -> Solution {
    let read =
        "{profile_read: {name: r, datasourceRef: p, schemaRef: p.json, keys: \"${keys.list}\"}}";
    let write =
        "{profile_update: {name: w, datasourceRef: p, schemaRef: p.json, changes: \"${changes}\"}}";
    let by_setting = "{profile_read: {name: s, datasourceRef: p, schemaRef: p.json, keys: [{profile: \"${setting:kind}\", entity: x}]}}";
    let take = "{profile_pending_take: {name: t, datasourceRef: held}}";
    let swept = "{profile_update: {name: u, datasourceRef: p, schemaRef: p.json, changes: \"${t.changes}\"}}";
    let stream = format!(
        "input: {{http: POST /s}}\npipeline: {{processors: [{{script: s/keys.rhai}}, {read}, {{script: s/changes.rhai}}, {write}, {by_setting}, {take}, {swept}]}}\n"
    );
    let keys = "// card only\nlet list = [#{profile: \"card\", entity: event.card}];\nfor kind in [\"device\", \"email\"] { list.push(#{profile: kind, entity: event[kind]}); }\n#{list: list}";
    let changes = "import \"kinds\" as kinds;\nlet out = [];\nfor k in kinds::all() { out.push(#{profile: k, entity: event[k]}); }\nout";
    let solution = Solution::new(&[
        ("p.json", SCHEMA),
        ("scripts.yaml", SCRIPTS),
        ("s/keys.rhai", keys),
        ("s/changes.rhai", changes),
        (
            "s/kinds.rhai",
            "fn all() { [\"merchant\", \"not-a-type\"] }",
        ),
        ("streams/s.yaml", &stream),
    ]);
    solution.write(
        "server.yaml",
        "server: demo\nsettings: {kind: [card, device]}\n",
    );
    solution
}

fn step_profiles(model: &Value) -> Vec<(String, Value)> {
    (model["processors"].as_array().unwrap().iter())
        .map(|n| {
            (
                n["name"].as_str().unwrap().to_owned(),
                n["profiles"].clone(),
            )
        })
        .collect()
}

#[test]
fn each_step_resolves_its_profile_types() {
    let solution = solution();
    let model = decyra_authoring::stream_model(solution.path(), "s")
        .unwrap()
        .unwrap();
    let found = step_profiles(&model);
    let of = |name: &str| &found.iter().find(|(n, _)| n == name).unwrap().1;
    assert_eq!(
        of("r"),
        &json!([
            {"schema": "p.json", "store": "p", "profile": "card", "mode": "read", "reason": "named in s/keys.rhai"},
            {"schema": "p.json", "store": "p", "profile": null, "mode": "read",
             "reason": "chosen at run time from keys.list (script s/keys.rhai)",
             "candidates": ["device", "email"], "exhaustive": true}
        ])
    );
    assert_eq!(
        of("w"),
        &json!([{"schema": "p.json", "store": "p", "profile": null, "mode": "update",
                 "reason": "chosen at run time from changes (script s/changes.rhai)",
                 "candidates": ["merchant"], "exhaustive": false, "confidence": "low"}])
    );
    assert_eq!(
        of("s"),
        &json!([{"schema": "p.json", "store": "p", "profile": null, "mode": "read",
                 "reason": "chosen at run time from setting kind",
                 "candidates": ["card", "device"], "exhaustive": true}])
    );
    assert_eq!(
        of("u"),
        &json!([{"schema": "p.json", "store": "p", "profile": null, "mode": "update",
                 "reason": "chosen at run time from t.changes (held contributions taken)"}])
    );
}

#[test]
fn the_overview_names_the_steps_per_profile_type() {
    let solution = solution();
    let overview = decyra_authoring::overview(solution.path()).unwrap();
    let types = overview["profileTypes"].as_array().unwrap();
    let names: Vec<&str> = types.iter().map(|t| t["type"].as_str().unwrap()).collect();
    assert_eq!(names, ["card", "device", "email", "merchant"]);
    assert_eq!(
        types[0]["readers"],
        json!([{"stream": "s", "step": "r", "mode": "read", "reason": "named in s/keys.rhai"}])
    );
    let steps = |list: &Value| -> Vec<String> {
        (list.as_array().unwrap().iter())
            .map(|a| a["step"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(steps(&types[1]["candidates"]), ["r", "s"]);
    assert_eq!(steps(&types[3]["candidates"]), ["w"]);
    // Run-time choices that are not closed lists: no type known to be safe.
    assert_eq!(steps(&overview["profiles"][0]["unresolved"]), ["w", "u"]);
}

const LIBRARY: &str = "library: demo
processor_resources:
  - label: lookup
    version: 1
    processors:
      - script: s/keys.rhai
      - profile_read: {name: r, datasourceRef: p, schemaRef: p.json, keys: \"${keys}\"}
";

const BLOCK: &str = "apiVersion: decyra.io/v1alpha1
kind: Block
metadata: {name: hubs}
spec:
  implementation:
    composite:
      nodes:
        - {id: rows, type: rhai, scriptRef: hub_rows}
        - {id: w, type: profile_update, datasourceRef: p, schemaRef: p.json, mode: replace, changes: \"${nodes.rows.changes}\"}
---
apiVersion: decyra.io/v1alpha1
kind: Script
metadata: {name: hub_rows}
spec: {file: s/hub_rows.rhai}
";

#[test]
fn resources_and_blocks_carry_the_profiles_of_their_steps() {
    let solution = Solution::new(&[
        ("p.json", SCHEMA),
        ("library/demo.yaml", LIBRARY),
        ("blocks.yaml", BLOCK),
        (
            "s/keys.rhai",
            "[#{profile: \"device\", entity: event.device}]",
        ),
        (
            "s/hub_rows.rhai",
            "#{changes: [#{profile: \"merchant\", entity: \"m\"}]}",
        ),
        (
            "streams/s.yaml",
            "input: {http: POST /s}\npipeline: {processors: [{resource: lookup}, {block: {name: hubs, block: hubs@1.0.0}}]}\n",
        ),
    ]);
    let model = decyra_authoring::stream_model(solution.path(), "s")
        .unwrap()
        .unwrap();
    let lookup = &model["processors"][0];
    assert_eq!(
        lookup["profiles"],
        json!([{"schema": "p.json", "store": "p", "profile": "device", "mode": "read",
                "reason": "named in s/keys.rhai", "step": "r"}])
    );
    assert_eq!(
        model["processors"][1]["profiles"],
        json!([{"schema": "p.json", "store": "p", "profile": "merchant", "mode": "write",
                "reason": "through block hubs: named in s/hub_rows.rhai"}])
    );
    let overview = decyra_authoring::overview(solution.path()).unwrap();
    let types = overview["profileTypes"].as_array().unwrap();
    assert_eq!(
        types[1]["readers"],
        json!([{"stream": "s", "step": "r", "mode": "read", "resource": "lookup@1", "reason": "named in s/keys.rhai"}])
    );
    assert_eq!(types[3]["writers"][0]["step"], "hubs");
}

#[test]
fn the_overview_shows_a_documented_schema() {
    let schema = "card:
  description: one document per card
  key: card id and tenant
  fields:
    hist:
      description: the payments, newest first
      rs: Card_Hist
      type: recent
      n: 10
      written by: {payment: new row, refund: [sets the mark, keeps the row]}
      housekeeping: rows older than a year
      columns:
        Amount: {type: U32, from: event.amount}
        Kind: {type: TEXT, one of: [a, b]}
    count: {type: counter, outcome: allow or review}
device:
  seen: {type: counter, doc: older description}
";
    let read = "{profile_read: {name: r, datasourceRef: p, schemaRef: p.yaml, keys: [{profile: card, entity: x}, {profile: device, entity: x}]}}";
    let stream = format!("input: {{http: POST /s}}\npipeline: {{processors: [{read}]}}\n");
    let solution = Solution::new(&[("p.yaml", schema), ("streams/s.yaml", &stream)]);
    let overview = decyra_authoring::overview(solution.path()).unwrap();
    let types = overview["profileTypes"].as_array().unwrap();
    let doc = |t: &Value| json!([t["description"], t["key"], t["fields"]]);
    assert_eq!(
        doc(&types[0]),
        json!(["one document per card", "card id and tenant", [
            {"name": "hist", "type": "recent", "description": "the payments, newest first",
             "sourceNote": "Card_Hist",
             "columns": {"Amount": {"type": "U32", "from": "event.amount"},
                         "Kind": {"type": "TEXT", "one of": ["a", "b"]}},
             "writtenBy": {"payment": "new row", "refund": ["sets the mark", "keeps the row"]},
             "housekeeping": "rows older than a year"},
            {"name": "count", "type": "counter", "outcome": "allow or review"}]])
    );
    assert_eq!(
        doc(&types[1]),
        json!([null, null, [{"name": "seen", "type": "counter", "description": "older description"}]])
    );
}

#[test]
fn the_overview_shows_lifetimes_and_limits_as_written() {
    let schema = "card:
  key: card id
  expire: 1y
  time unit: {perSecond: 100000}
  fields:
    hist: {type: recent, n: 10, expire: 90d, maxAge: 5y}
    days: {type: bucketsByKey, bucketSeconds: 86400, keep: 10, crowded: {rows: 50, maxAge: 90d}}
    count: {type: counter}
";
    let read = "{profile_read: {name: r, datasourceRef: p, schemaRef: p.yaml, keys: [{profile: card, entity: x}]}}";
    let stream = format!("input: {{http: POST /s}}\npipeline: {{processors: [{read}]}}\n");
    let solution = Solution::new(&[("p.yaml", schema), ("streams/s.yaml", &stream)]);
    let overview = decyra_authoring::overview(solution.path()).unwrap();
    let card = &overview["profileTypes"][0];
    assert_eq!(
        (&card["expire"], &card["timeUnit"]),
        (&json!("1y"), &json!({"perSecond": 100_000}))
    );
    assert_eq!(
        card["fields"],
        json!([
            {"name": "hist", "type": "recent", "expire": "90d", "limits": {"maxAge": "5y"}},
            {"name": "days", "type": "bucketsByKey", "limits": {"crowded": {"rows": 50, "maxAge": "90d"}}},
            {"name": "count", "type": "counter"}])
    );
}
