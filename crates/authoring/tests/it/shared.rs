//! Several servers of one project: shared folders (`shared:`), inputs that
//! run another stream (`runs:`), streams reached only through a route
//! (`via:`) and the profiles in the overview.

use serde_json::json;

use crate::support::Solution;

const LIBRARY: &str = "library: common
processor_resources:
  - label: pair
    version: 1
    processors:
      - {data: {name: p, file: t.json}}
      - script: s/q.rhai
";

/// A project: `common/` shared, the server `servers/a` with its own `t.json`.
pub(crate) fn project() -> Solution {
    Solution::new(&[
        ("common/library/common.yaml", LIBRARY),
        ("common/s/q.rhai", "nodes.p.x + 1"),
        ("common/t.json", "{\"from\": \"common\"}"),
        ("common/u.json", "{}"),
        (
            "servers/a/server.yaml",
            "server: a\nshared: [../../common]\n",
        ),
        ("servers/a/t.json", "{\"from\": \"a\"}"),
        (
            "servers/a/streams/s.yaml",
            "input: {http: POST /s}\npipeline: {processors: [{resource: pair}]}\n",
        ),
        (
            "servers/a/streams/r.yaml",
            "input: {http: POST /r, runs: s}\n",
        ),
        (
            "servers/a/streams/v.yaml",
            "input: {via: r}\npipeline: {processors: [{data: {name: z, file: u.json}}]}\n",
        ),
    ])
}

#[test]
fn a_shared_folder_joins_the_solution_and_its_own_files_win() {
    let project = project();
    let server = project.path().join("servers/a");
    let compiled = decyra_authoring::compile(&server, None).unwrap_or_else(|p| panic!("{p:?}"));
    assert_eq!(compiled.copies, ["t.json", "s/q.rhai", "u.json"]);
    let origins: Vec<&String> = compiled.origins.keys().collect();
    assert_eq!(origins, ["s/q.rhai", "u.json"]);
    let out = project.path().join("out");
    decyra_authoring::write(&server, &compiled, &out).unwrap();
    let own = std::fs::read_to_string(out.join("t.json")).unwrap();
    assert_eq!(own, "{\"from\": \"a\"}");
    assert!(out.join("s/q.rhai").is_file());
    let stream = &compiled.files["decyra-compiled/streams/s.yaml"];
    assert!(stream.contains("\"scriptRef\":\"s-q\""), "{stream}");
    assert!(stream.contains("../../common/library/common.yaml:7:9 s/pair@1"));
}

#[test]
fn an_input_runs_another_stream_and_a_stream_is_reached_via_one() {
    let project = project();
    let server = project.path().join("servers/a");
    let compiled = decyra_authoring::compile(&server, None).unwrap_or_else(|p| panic!("{p:?}"));
    let replay = &compiled.files["decyra-compiled/streams/r.yaml"];
    assert!(replay.contains("\"pipelineRef\":\"s\""), "{replay}");
    assert!(!replay.contains("kind: Pipeline"));
    let model = decyra_authoring::stream_model(&server, "r")
        .unwrap()
        .unwrap();
    assert_eq!(model["input"]["runs"], "s");
    let routed = &compiled.files["decyra-compiled/streams/v.yaml"];
    assert!(!routed.contains("kind: Entrypoint") && routed.contains("kind: Pipeline"));
    let model = decyra_authoring::stream_model(&server, "v")
        .unwrap()
        .unwrap();
    assert_eq!(model["input"]["summary"], "via r");
    project.write(
        "servers/a/streams/h.yaml",
        "input: {run: true}\npipeline: {processors: [{data: {name: y, file: u.json}}]}\n",
    );
    let compiled = decyra_authoring::compile(&server, None).unwrap_or_else(|p| panic!("{p:?}"));
    let by_hand = &compiled.files["decyra-compiled/streams/h.yaml"];
    assert!(!by_hand.contains("kind: Entrypoint") && by_hand.contains("kind: Pipeline"));
    project.write(
        "servers/a/streams/r.yaml",
        "input: {http: POST /r, runs: s}\npipeline: {processors: [{data: {name: z, file: t.json}}]}\n",
    );
    let problems = decyra_authoring::compile(&server, None).unwrap_err();
    assert!(
        problems[0].message.contains("has no processors"),
        "{problems:?}"
    );
}

#[test]
fn a_missing_shared_folder_is_a_problem() {
    let project = project();
    project.write("servers/a/server.yaml", "server: a\nshared: [../../none]\n");
    let server = project.path().join("servers/a");
    let problems = decyra_authoring::compile(&server, None).unwrap_err();
    let found: Vec<String> = problems.iter().map(|d| d.message.clone()).collect();
    assert!(
        found.contains(&"shared: '../../none' is not a folder".to_owned()),
        "{found:?}"
    );
}

const BLOCK: &str = "apiVersion: decyra.io/v1alpha1
kind: Block
metadata: {name: hubs}
spec:
  implementation:
    composite:
      nodes:
        - {id: w, type: profile_update, datasourceRef: profiles, schemaRef: p.json}
";

#[test]
fn the_overview_names_who_writes_and_who_reads_profiles() {
    let read = "{profile_read: {name: r, datasourceRef: profiles, schemaRef: p.json}}";
    let write = "{profile_update: {name: w, datasourceRef: profiles, schemaRef: p.json}}";
    let solution = Solution::new(&[
        ("p.json", "{\"card\": {}, \"device\": {}}"),
        ("blocks.yaml", BLOCK),
        (
            "streams/score.yaml",
            &format!("input: {{http: POST /s}}\npipeline: {{processors: [{read}]}}\n"),
        ),
        (
            "streams/hold.yaml",
            &format!("input: {{queue: {{}}}}\npipeline: {{processors: [{write}]}}\n"),
        ),
        (
            "streams/hubs.yaml",
            "input: {cron: '* * * * *'}\npipeline: {processors: [{block: {block: hubs@1.0.0}}]}\n",
        ),
    ]);
    let overview = decyra_authoring::overview(solution.path()).unwrap();
    assert_eq!(
        overview["profiles"],
        json!([{"schema": "p.json", "store": "profiles", "types": ["card", "device"],
                "writers": ["hold", "hubs"], "readers": ["score"],
                "unresolved": [{"stream": "hold", "step": "w", "mode": "update"},
                               {"stream": "hubs", "step": "block", "mode": "update", "reason": "through block hubs"},
                               {"stream": "score", "step": "r", "mode": "read"}]}])
    );
}

#[test]
fn the_response_keeps_its_name() {
    let stream = "input: {http: POST /s}\npipeline: {processors: [{data: {name: a, file: t.json}}]}\noutput:\n  sync_response: {name: answer, body: a}\n  after_response: [{data: {name: z, file: t.json}}]\n";
    let solution = Solution::new(&[("t.json", "{}"), ("streams/s.yaml", stream)]);
    let steps = solution.steps("s");
    assert_eq!(steps[1]["respond"]["name"], "answer");
    assert_eq!(steps[2]["data"]["after"], json!(["answer"]));
}

#[test]
fn listed_settings_are_the_whole_inventory() {
    let server = "server: demo\nsettings: {queue-url: \"the queue\"}\nsecrets: {}\nscaling: {min: 2}\nstores:\n  events: {type: sqs, queueUrl: \"${setting:queue-url}\"}\n";
    let stream = "input: {http: POST /s}\npipeline: {processors: [{data: {name: a, file: t.json, if: \"'${setting:other}' == ''\"}}]}\n";
    let solution = Solution::new(&[("t.json", "{}"), ("streams/s.yaml", stream)]);
    solution.write("server.yaml", server);
    let problems = solution.problems();
    assert_eq!(
        problems,
        [
            "server.yaml:1 missing-ref setting 'other' (used in streams/s.yaml) is not listed in server.yaml"
        ]
    );
    let overview = decyra_authoring::overview(solution.path()).unwrap();
    assert_eq!(overview["settings"][0]["name"], "queue-url");
    assert_eq!(overview["scaling"], json!({"min": 2}));
}

/// A shared folder inside the solution (`shared: [parity]`): its streams
/// join the solution; its files are not copied a second time as data.
#[test]
fn a_shared_folder_inside_the_solution_is_not_copied_too() {
    let stream =
        "input: {http: POST /r}\npipeline:\n  processors:\n    - respond: {body: {ok: true}}\n";
    let solution = Solution::new(&[
        ("server.yaml", "server: demo\nshared: [parity]\n"),
        ("parity/streams/replay.yaml", stream),
        ("data/x.json", "{}"),
    ]);
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    assert!(
        compiled.files.keys().any(|f| f.contains("replay")),
        "{:?}",
        compiled.files.keys()
    );
    assert!(
        compiled.copies.contains(&"data/x.json".to_owned()),
        "{:?}",
        compiled.copies
    );
    assert!(
        !compiled.copies.iter().any(|c| c.starts_with("parity/")),
        "{:?}",
        compiled.copies
    );
}
