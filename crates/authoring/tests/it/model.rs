//! The stream model: nodes with level, reads and writes, resources with
//! their children, lanes and conditions; the overview with "used by".

use serde_json::json;

use crate::support::Solution;

const LIBRARY: &str = "library: demo
processor_resources:
  - label: pair
    version: 1
    title: Two values
    processors:
      - {data: {name: p, file: t.json}}
      - script: s/q.rhai
";

const STREAM: &str = "title: Demo
input: {http: POST /s, budget_ms: 90, fallback: {body: {ok: false}}}
pipeline:
  processors:
    - resource: pair
    - branch:
        - {rules: {name: policy, rules: r.json, inputs: {v: \"${p.x}\"}}}
        - {list_match: {name: hits, source: lists, checks: {}}}
    - if: \"q > 1\"
      then: [{data: {name: z, file: t.json}}]
output:
  sync_response: {body: q}
";

fn solution() -> Solution {
    let files = [
        ("t.json", "{}"),
        ("r.json", "{}"),
        ("s/q.rhai", "nodes.p.x + 1"),
        ("library/demo.yaml", LIBRARY),
        ("streams/s.yaml", STREAM),
    ];
    let solution = Solution::new(&files);
    solution.write(
        "streams/t.yaml",
        "input: {http: POST /t}\npipeline: {processors: [{resource: pair}]}\n",
    );
    solution
}

#[test]
fn a_stream_is_a_tree() {
    let solution = solution();
    let model = decyra_authoring::stream_model(solution.path(), "s")
        .unwrap()
        .unwrap();
    assert_eq!(model["input"]["summary"], "POST /s");
    assert_eq!(model["input"]["budgetMs"], 90);
    assert_eq!(model["input"]["fallback"], true);
    let pair = &model["processors"][0];
    assert_eq!(
        (pair["kind"].as_str(), pair["steps"].as_u64()),
        (Some("resource"), Some(2))
    );
    assert_eq!(pair["writes"], json!(["p", "q"]));
    assert_eq!(
        pair["children"][1],
        json!({"kind": "step", "name": "q", "block": "rhai", "level": "script", "file": "s/q.rhai",
        "reads": ["p"], "writes": ["q"], "profiles": [], "source": {"file": "library/demo.yaml", "line": 8, "column": 9}, "section": null})
    );
    let lanes = &model["processors"][1]["lanes"];
    assert_eq!(
        (lanes[0][0]["level"].as_str(), lanes[1][0]["level"].as_str()),
        (Some("rule"), Some("io"))
    );
    assert_eq!(lanes[0][0]["reads"], json!(["p"]));
    let condition = &model["processors"][2];
    assert_eq!(
        (condition["kind"].as_str(), condition["if"].as_str()),
        (Some("condition"), Some("q > 1"))
    );
    assert_eq!(model["output"]["syncResponse"]["body"], "q");
    assert_eq!(model["steps"], 6);
    assert_eq!(model["problems"], json!([]));
    assert!(
        decyra_authoring::stream_model(solution.path(), "none")
            .unwrap()
            .is_none()
    );
}

#[test]
fn the_overview_says_who_uses_what() {
    let solution = solution();
    let overview = decyra_authoring::overview(solution.path()).unwrap();
    let streams: Vec<&str> = (overview["streams"].as_array().unwrap().iter())
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(streams, ["s", "t"]);
    let used: Vec<&str> = (overview["library"][0]["usedBy"].as_array().unwrap().iter())
        .map(|u| u["stream"].as_str().unwrap())
        .collect();
    assert_eq!(used, ["s", "t"]);
    assert_eq!(overview["library"][0]["key"], "pair@1");
}

const ENTRYPOINTS: &str = "streams:
  a:
    channel: Authentifizierung
    input: {http: POST /a, budget_ms: 50}
    pipeline: {processors: [{data: {name: x, file: t.json}}]}
  b:
    input: {http: POST /b, runs: a}
  c:
    input: {via: a}
    pipeline: {processors: [{data: {name: y, file: t.json}}]}
  d:
    input: {run: true}
    pipeline: {processors: [{data: {name: z, file: t.json}}]}
  j:
    input: {cron: {schedule: \"0 * * * *\", tenants: {source: tenants}}}
    pipeline: {processors: [{data: {name: w, file: t.json}}]}
";

/// A server with a budget, and a stream of each kind of input; with
/// `told`, the server's task and the first stream's channel. Without, a
/// comment stands in their lines: the places of the steps stay the same.
fn entrypoints(told: bool) -> Solution {
    let (task, streams) = if told {
        ("task: Bewertet Anmeldungen.\n", ENTRYPOINTS.to_owned())
    } else {
        let streams = ENTRYPOINTS.replace("channel: Authentifizierung", "# -");
        ("# -\n", streams)
    };
    let solution = Solution::new(&[("t.json", "{}"), ("streams/all.yaml", &streams)]);
    solution.write(
        "server.yaml",
        &format!("server: demo\n{task}limits: {{budget_ms: 120}}\n"),
    );
    solution
}

#[test]
fn the_overview_lists_servers_and_entrypoints() {
    let solution = entrypoints(true);
    let overview = decyra_authoring::overview(solution.path()).unwrap();
    assert_eq!(overview["server"]["task"], "Bewertet Anmeldungen.");
    assert_eq!(overview["server"]["budgetMs"], 120);
    let fields = |s: &serde_json::Value| {
        json!([
            s["name"],
            s["channel"],
            s["budgetMs"],
            s["runs"],
            s["entrypoint"],
            s["tenants"]
        ])
    };
    let streams: Vec<_> = (overview["streams"].as_array().unwrap().iter())
        .map(fields)
        .collect();
    assert_eq!(
        streams,
        [
            json!(["a", "Authentifizierung", 50, null, true, false]),
            json!(["b", null, null, "a", true, false]),
            json!(["c", null, null, null, false, false]),
            json!(["d", null, null, null, false, false]),
            json!(["j", null, null, null, true, true]),
        ],
        "{overview:#}"
    );
    assert_eq!(
        overview["streams"][4]["summary"], "cron 0 * * * *",
        "a cron map says its schedule"
    );
    let bare = Solution::new(&[]);
    let overview = decyra_authoring::overview(bare.path()).unwrap();
    assert_eq!(
        (&overview["server"]["task"], &overview["server"]["budgetMs"]),
        (&json!(null), &json!(null))
    );
}

#[test]
fn task_and_channel_leave_the_bundle_as_it_is() {
    let digest = |told: bool| {
        let solution = entrypoints(told);
        let compiled =
            decyra_authoring::compile(solution.path(), None).unwrap_or_else(|p| panic!("{p:?}"));
        let out = solution.path().join("out");
        decyra_authoring::write(solution.path(), &compiled, &out).unwrap();
        decyra_model::digest_dir(&out).unwrap()
    };
    assert_eq!(digest(true), digest(false));
}

/// A fallback script shows in the model as `script <file>`; with a body
/// too, or without its file, the solution does not compile.
#[test]
fn a_fallback_script_is_named_and_checked() {
    let stream = "input: {http: POST /f, fallback: {script: answer/f.rhai, on_invalid_input: true}}
pipeline: {processors: []}
";
    let solution = Solution::new(&[
        ("answer/f.rhai", "#{ok: false}"),
        ("streams/f.yaml", stream),
    ]);
    let model = decyra_authoring::stream_model(solution.path(), "f")
        .unwrap()
        .unwrap();
    assert_eq!(model["input"]["fallback"], "script answer/f.rhai");
    assert_eq!(solution.problems(), Vec::<String>::new());
    let both = stream.replace("{script:", "{body: {ok: 1}, script:");
    solution.write("streams/f.yaml", &both);
    let missing = stream.replace("answer/f.rhai", "answer/g.rhai");
    solution.write("streams/g.yaml", &missing.replace("/f,", "/g,"));
    let problems = solution.problems();
    assert!(
        problems.contains(
            &"streams/f.yaml:1 authoring fallback: give `body` or `script`, not both".to_owned()
        ),
        "{problems:?}"
    );
    assert!(
        problems.iter().any(|p| p.starts_with("streams/g.yaml:1 missing-file fallback script 'answer/g.rhai'")),
        "{problems:?}"
    );
}
