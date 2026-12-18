//! `steps:` in a resource and a pipeline: written as processors named
//! after the resource (`<label>__<n>`, its last version `<label>`); a
//! malformed step is a problem that names it.

use crate::support::Solution;

const LIBRARY: &str = "library: l
processor_resources:
  - label: clean-up
    version: 1
    steps:
      - rename: {a: b}
      - dropEmpty: true
";

#[test]
fn a_resource_in_steps_ends_with_its_label() {
    let stream =
        "input: {http: POST /s}\npipeline:\n  steps:\n    - resource: clean-up\n    - drop: [x]\n";
    let s = Solution::new(&[("library/l.yaml", LIBRARY), ("streams/s.yaml", stream)]);
    let steps = s.steps("s");
    let names: Vec<&str> = (steps.iter())
        .map(|st| st["map"]["name"].as_str().unwrap())
        .collect();
    // The input is passed on first: a formula inside may bind the stream.
    assert_eq!(names, ["stream__1", "clean_up__1", "clean_up", "stream"]);
    assert_eq!(steps[0]["map"]["from"], "event");
    assert_eq!(steps[1]["map"]["from"], "stream__1");
    assert_eq!(steps[3]["map"]["from"], "clean_up");
}

#[test]
fn a_step_with_two_main_keys_is_a_problem() {
    let stream =
        "input: {http: POST /s}\npipeline:\n  steps:\n    - {drop: [x], resource: clean-up}\n";
    let s = Solution::new(&[("library/l.yaml", LIBRARY), ("streams/s.yaml", stream)]);
    let problems = decyra_authoring::compile(s.path(), None).unwrap_err();
    let text: Vec<String> = problems.iter().map(|p| p.message.clone()).collect();
    assert!(
        text.iter()
            .any(|m| m.contains("steps[0]: a step has one main key")),
        "{text:?}"
    );
}

/// `calc_set` with `io: {inputs, outputs}`: the inputs picked and renamed
/// for the set (read as `in`), and only the outputs go into the stream,
/// under their stream names. `record:` and an inline `formula:` list merge
/// their record; a named formula step stays beside the stream.
#[test]
fn a_calculation_unit_hands_back_only_its_outputs() {
    let library = "library: c
processor_resources:
  - label: score
    version: 1
    steps:
      - calc_set: {set: unit, io: {inputs: {amount: AMOUNT}, outputs: {total: SCORE}}}
      - formula: {name: limit, formula: \"50\"}
      - formula: [{high: stream.SCORE > limit}]
      - record: RECORD(\"seen\", TRUE)
formula_sets:
  unit:
    set: {half: in.amount / 2, total: half * 4}
";
    let stream = "input: {http: POST /s}\npipeline:\n  steps:\n    - calc: score\n";
    let s = Solution::new(&[("library/c.yaml", library), ("streams/s.yaml", stream)]);
    let steps = s.steps("s");
    let kinds: Vec<(&str, &str)> = (steps.iter())
        .map(|st| {
            let (kind, body) = st.as_object().unwrap().iter().next().unwrap();
            (kind.as_str(), body["name"].as_str().unwrap())
        })
        .collect();
    // The unit's inputs, its set, its outputs renamed and merged; `limit`
    // beside the stream; the set and the record merged; the two ends.
    let want = [
        ("map", "stream__1"),
        ("map", "score__1"),
        ("formula", "score__2"),
        ("map", "score__3"),
        ("map", "score__4"),
        ("formula", "limit"),
        ("formula", "score__5"),
        ("map", "score__6"),
        ("formula", "score__7"),
        ("map", "score"),
        ("map", "stream"),
    ];
    assert_eq!(kinds, want);
    assert_eq!(steps[1]["map"]["rename"]["AMOUNT"], "amount");
    assert_eq!(steps[3]["map"]["keep"], serde_json::json!(["total"]));
    assert_eq!(steps[3]["map"]["rename"]["total"], "SCORE");
    assert_eq!(steps[4]["map"]["from"], "stream__1");
}

/// `into:` on a block step: the step keeps its name (or gets one), then a
/// map merges its record (`into: stream`) or sets a field; the map runs
/// under the branch's condition, not the step's own `if`.
#[test]
fn into_lowers_to_the_step_and_a_map_after_it() {
    let stream = "input: {http: POST /s}
pipeline:
  steps:
    - http_call: {name: account, datasourceRef: api, method: GET, path: \"/a/${stream.id}\", if: \"stream.id != ()\", into: stream}
    - http_call: {datasourceRef: api, method: GET, path: /r, into: answer}
";
    let s = Solution::new(&[("streams/s.yaml", stream)]);
    let steps = s.steps("s");
    assert_eq!(steps[0]["http_call"]["name"], "account");
    assert_eq!(steps[0]["http_call"]["path"], "/a/${event.id}");
    assert!(steps[0]["http_call"].get("into").is_none());
    assert_eq!(steps[1]["map"]["merge"], serde_json::json!(["account"]));
    assert!(steps[1]["map"].get("if").is_none());
    assert_eq!(steps[2]["http_call"]["name"], "stream__2");
    assert_eq!(steps[3]["map"]["set"]["answer"], "${stream__2}");
    assert_eq!(steps[3]["map"]["from"], steps[1]["map"]["name"]);
}

/// `resource: {use, as}`: a `steps:` resource a second time in one stream;
/// the second use's steps carry the prefix `<as>_`, its result is the
/// stream version `<as>_<label>` (twice without `as`: `resource_twice.rs`).
#[test]
fn a_resource_used_twice_needs_as_for_the_second_use() {
    let twice = "input: {http: POST /s}
pipeline:
  steps:
    - resource: clean-up
    - set: {round: \"2\"}
    - resource: {use: clean-up, as: second}
";
    let s = Solution::new(&[("library/l.yaml", LIBRARY), ("streams/s.yaml", twice)]);
    let steps = s.steps("s");
    let names: Vec<&str> = (steps.iter())
        .map(|st| st["map"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "stream__1",
            "clean_up__1",
            "clean_up",
            "stream__2",
            "second_clean_up__1",
            "second_clean_up",
            "stream"
        ]
    );
    assert_eq!(steps[4]["map"]["from"], "stream__2");
    assert_eq!(steps[6]["map"]["from"], "second_clean_up");
}

/// A failed release never fails the run; a failed lease does, unless
/// `onLeaseError: skip` (then the steps run without the lock).
#[test]
fn a_lock_skips_a_failed_release_and_may_skip_a_failed_lease() {
    let stream = "input: {http: POST /s}
pipeline:
  steps:
    - lock: {datasourceRef: state, key: k, ttlSeconds: 5, steps: [set: {a: \"1\"}]}
    - lock: {datasourceRef: state, key: k, ttlSeconds: 5, onLeaseError: skip, steps: [set: {b: \"1\"}]}
";
    let server = "server: a\nstores:\n  state: {type: memory}\n";
    let s = Solution::new(&[("server.yaml", server), ("streams/s.yaml", stream)]);
    let steps = s.steps("s");
    let of = |kind: &str| -> Vec<&serde_json::Value> {
        steps.iter().filter_map(|st| st.get(kind)).collect()
    };
    let (leases, releases) = (of("lease"), of("release"));
    assert_eq!(releases.len(), 2);
    assert!(
        releases.iter().all(|r| r["onError"] == "skip"),
        "{releases:?}"
    );
    assert_eq!(leases[0].get("onError"), None);
    assert_eq!(leases[1]["onError"], "skip");
    let wrong = "input: {http: POST /s}\npipeline:\n  steps:\n    - lock: {datasourceRef: state, key: k, onLeaseError: retry, steps: []}\n";
    let s = Solution::new(&[("server.yaml", server), ("streams/s.yaml", wrong)]);
    let problems = decyra_authoring::compile(s.path(), None).unwrap_err();
    assert!(
        problems
            .iter()
            .any(|p| p.message.contains("onLeaseError 'retry'")),
        "{problems:?}"
    );
}

/// `into: stream` with `blank: skip`: a blank field of the step's value
/// leaves the stream's field (`nullSkips` on the merge).
#[test]
fn blank_skip_beside_into_stream_skips_blank_fields() {
    let stream = "input: {http: POST /s}
pipeline:
  steps:
    - sql: {connection: db, query: SELECT 1, result: first, into: stream}
      blank: skip
";
    let s = Solution::new(&[("streams/s.yaml", stream)]);
    let steps = s.steps("s");
    let merge = (steps.iter())
        .filter_map(|st| st.get("map"))
        .find(|m| m.get("merge").is_some())
        .unwrap();
    assert_eq!(merge["nullSkips"], true, "{merge}");
    let wrong = "input: {http: POST /s}\npipeline:\n  steps:\n    - sql: {connection: db, query: SELECT 1}\n      blank: skip\n";
    let s = Solution::new(&[("streams/s.yaml", wrong)]);
    let problems = decyra_authoring::compile(s.path(), None).unwrap_err();
    assert!(
        problems
            .iter()
            .any(|p| p.message.contains("`blank` belongs")),
        "{problems:?}"
    );
}
