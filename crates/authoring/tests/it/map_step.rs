//! The `map` step in the project form: it compiles to a step as written,
//! and the stream model names what it reads (sources, merged maps,
//! templates — not the keys it renames or drops) and the keys each
//! operation touches.

use serde_json::json;

use crate::support::Solution;

const STREAM: &str = "input: {http: POST /s}
pipeline:
  processors:
    - {data: {name: request_in, file: t.json}}
    - {data: {name: pre, file: t.json}}
    - {data: {name: total, file: t.json}}
    - {data: {name: drop_me, file: t.json}}
    - map:
        name: stream_after
        from: request_in
        merge: [pre]
        copy: {A: A2}
        rename: {OLD: NEW}
        set: {MODE: S, TOTAL: \"${total.x * 100}\", WORD: drop_me}
        default: {CHANNEL: \"02\"}
        drop: [drop_me, TEMP]
output:
  sync_response: {body: stream_after}
";

fn solution() -> Solution {
    Solution::new(&[("t.json", "{}"), ("streams/s.yaml", STREAM)])
}

#[test]
fn a_map_step_compiles_as_written() {
    let solution = solution();
    let steps = solution.steps("s");
    let map = steps.iter().find(|s| s.get("map").is_some()).unwrap();
    let body = &map["map"];
    assert_eq!(body["from"], "request_in");
    assert_eq!(body["merge"], json!(["pre"]));
    assert_eq!(body["rename"], json!({"OLD": "NEW"}));
    assert_eq!(body["drop"], json!(["drop_me", "TEMP"]));
    assert_eq!(solution.problems(), Vec::<String>::new());
}

#[test]
fn the_model_names_reads_writes_and_fields() {
    let solution = solution();
    let model = decyra_authoring::stream_model(solution.path(), "s")
        .unwrap()
        .unwrap();
    let node = &model["processors"][4];
    assert_eq!(
        (
            node["kind"].as_str(),
            node["block"].as_str(),
            node["level"].as_str()
        ),
        (Some("step"), Some("map"), Some("form"))
    );
    // `drop_me` is a key to drop and a literal text, not a read.
    assert_eq!(node["reads"], json!(["pre", "request_in", "total"]));
    assert_eq!(node["writes"], json!(["stream_after"]));
    assert_eq!(
        node["fields"],
        json!({"set": ["MODE", "TOTAL", "WORD"], "renamed": {"OLD": "NEW"}, "copied": {"A": "A2"},
               "dropped": ["drop_me", "TEMP"], "defaulted": ["CHANNEL"]})
    );
}

#[test]
fn a_map_in_a_lane_may_not_merge_a_parallel_lane() {
    let stream = "input: {http: POST /s}
pipeline:
  processors:
    - {data: {name: a, file: t.json}}
    - branch:
        - {data: {name: b, file: t.json}}
        - {map: {name: m, from: a, merge: [b]}}
";
    let solution = Solution::new(&[("t.json", "{}"), ("streams/s.yaml", stream)]);
    assert_eq!(
        solution.problems(),
        ["streams/s.yaml:7 lane-read 'm' reads 'b', which a parallel lane of the branch writes"]
    );
}
