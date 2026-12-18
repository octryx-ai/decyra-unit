//! What a stream compiles to: steps in order, branch lanes, conditions,
//! inlined resources, the response and the documents of `server.yaml`.

use serde_json::json;

use crate::support::{Solution, shape};

const DATA: (&str, &str) = ("t.json", "{\"x\": 1}");

fn data(name: &str) -> String {
    format!("{{data: {{name: {name}, file: t.json}}}}")
}

#[test]
fn order_is_execution_and_lanes_start_together() {
    let stream = format!(
        "input: {{http: POST /s}}\npipeline:\n  processors:\n    - {}\n    - branch:\n        - [{}, {}]\n        - {}\n    - {}\n",
        data("a"),
        data("b"),
        data("c"),
        data("d"),
        data("e")
    );
    let solution = Solution::new(&[DATA, ("streams/s.yaml", &stream)]);
    let after: Vec<(String, serde_json::Value)> = solution
        .steps("s")
        .iter()
        .map(shape)
        .map(|(_, name, after, _)| (name, after))
        .collect();
    assert_eq!(
        after,
        [
            ("a".into(), json!(null)),
            ("b".into(), json!(["a"])),
            ("c".into(), json!(["b"])),
            ("d".into(), json!(["a"])),
            ("e".into(), json!(["c", "d"])),
        ]
    );
}

#[test]
fn conditions_cover_every_step_they_hold() {
    let stream = format!(
        "input: {{http: POST /s}}\npipeline:\n  processors:\n    - {}\n    - if: \"a.x > 0\"\n      then: [{}]\n      else: [{}]\n    - switch:\n        - {{check: \"a.x == 1\", processors: [{}]}}\n        - {{processors: [{}]}}\n",
        data("a"),
        data("b"),
        data("c"),
        data("d"),
        data("e")
    );
    let solution = Solution::new(&[DATA, ("streams/s.yaml", &stream)]);
    let when: Vec<serde_json::Value> = solution.steps("s").iter().map(shape).map(|s| s.3).collect();
    assert_eq!(
        when,
        [
            json!(null),
            json!("(a.x > 0)"),
            json!("!(a.x > 0)"),
            json!("(a.x == 1)"),
            json!("!(a.x == 1)")
        ]
    );
}

const LIBRARY: &str = "library: demo
processor_resources:
  - label: pair
    version: 1
    title: Two values
    writes: [p, q]
    processors:
      - {data: {name: p, file: t.json}}
      - {data: {name: q, file: t.json, if: \"p.x > 0\"}}
  - label: pair
    version: 2
    processors:
      - {data: {name: p2, file: t.json}}
";

#[test]
fn resources_are_inlined_with_part_condition_and_source() {
    let stream = "input: {http: POST /s}\npipeline:\n  processors:\n    - {resource: pair@1, if: \"event.on\"}\n";
    let solution = Solution::new(&[
        DATA,
        ("library/demo.yaml", LIBRARY),
        ("streams/s.yaml", stream),
    ]);
    let steps = solution.steps("s");
    let shapes: Vec<_> = steps.iter().map(shape).collect();
    assert_eq!(shapes[0].3, json!("(event.on)"));
    assert_eq!(shapes[1].3, json!("(event.on) && (p.x > 0)"));
    assert_eq!(steps[1]["data"]["part"], "pair");
    assert_eq!(
        steps[1]["data"]["authoredAt"],
        "library/demo.yaml:9:9 s/pair@1"
    );
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    let pipeline = &compiled.files["decyra-compiled/streams/s.yaml"];
    assert!(
        pipeline.contains(r#"parts: [{"name":"pair","purpose":"Two values"}]"#),
        "{pipeline}"
    );
    let src = compiled.lines.step("s", "q").unwrap();
    assert_eq!((src.file.as_str(), src.line), ("library/demo.yaml", 9));
}

#[test]
fn the_response_and_what_follows_it() {
    let stream = format!(
        "input: {{http: POST /s, budget_ms: 250}}\npipeline:\n  processors: [{}]\noutput:\n  sync_response: {{body: a}}\n  after_response: [{}]\n  after_response_ms: 900\n",
        data("a"),
        data("z")
    );
    let solution = Solution::new(&[DATA, ("streams/s.yaml", &stream)]);
    let steps = solution.steps("s");
    assert_eq!(steps[1]["respond"]["body"], "${a}");
    assert_eq!(steps[1]["respond"]["after"], json!(["a"]));
    assert_eq!(steps[2]["data"]["after"], json!(["respond"]));
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    let text = &compiled.files["decyra-compiled/streams/s.yaml"];
    assert!(
        text.contains("timeoutMs: 250\n  backgroundTimeoutMs: 900"),
        "{text}"
    );
}

#[test]
fn the_same_solution_compiles_to_the_same_bytes() {
    let stream = format!(
        "input: {{http: POST /s}}\npipeline:\n  processors: [{}, {{resource: pair@2}}]\n",
        data("a")
    );
    let solution = Solution::new(&[
        DATA,
        ("library/demo.yaml", LIBRARY),
        ("streams/s.yaml", &stream),
    ]);
    let first = decyra_authoring::compile(solution.path(), None).unwrap();
    let second = decyra_authoring::compile(solution.path(), None).unwrap();
    assert_eq!(first.files, second.files);
    assert_eq!(first.copies, ["t.json"]);
}

const SERVER: &str = "server: demo
roles: {front: [a], back: [b]}
stores: {profiles: {type: memory}}
lists: [{name: blocked, source: profiles}]
data: {table: t.json}
tenants: {field: tenant}
limits: {budget_ms: 120, step_ms: 40}
";

#[test]
fn server_yaml_and_several_streams_in_one_file() {
    let streams = "streams:\n  a:\n    input: {http: POST /a}\n    pipeline: {processors: [{data: table}]}\n  b:\n    input: {queue: {type: sqs, queueRef: q}}\n";
    let solution = Solution::new(&[DATA, ("streams/all.yaml", streams)]);
    solution.write("server.yaml", SERVER);
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    let server = &compiled.files["decyra-compiled/server.yaml"];
    assert!(
        server.contains(
            "kind: Datasource\nmetadata: {name: \"profiles\"}\nspec: {\"type\":\"memory\"}"
        ),
        "{server}"
    );
    assert!(
        server.contains(r#"spec: {"lists":[{"name":"blocked","source":"profiles"}]}"#),
        "{server}"
    );
    let a = &compiled.files["decyra-compiled/streams/a.yaml"];
    assert!(
        a.contains(r#""tenantField":"tenant""#)
            && a.contains("timeoutMs: 120")
            && a.contains(r#"defaults: {"timeoutMs":40}"#),
        "{a}"
    );
    assert!(
        a.contains(r#"{"data":{"name":"table","file":"t.json""#),
        "{a}"
    );
    let b = &compiled.files["decyra-compiled/streams/b.yaml"];
    assert!(
        b.contains(r#"spec: {"type":"sqs","queueRef":"q","pipelineRef":"b"}"#),
        "{b}"
    );
    let front = decyra_authoring::compile(solution.path(), Some("front")).unwrap();
    assert!(front.files.contains_key("decyra-compiled/streams/a.yaml"));
    assert!(!front.files.contains_key("decyra-compiled/streams/b.yaml"));
}

#[test]
fn a_formula_set_and_a_script() {
    let library = "library: demo\nformula_sets:\n  price: {set: {net: \"event.amount * 2\"}, outputs: [net]}\n";
    let stream = "input: {http: POST /s}\npipeline:\n  processors:\n    - formula: price\n    - script: calc/total.rhai\n";
    let solution = Solution::new(&[
        ("library/f.yaml", library),
        ("calc/total.rhai", "nodes.price.net"),
        ("streams/s.yaml", stream),
    ]);
    let steps = solution.steps("s");
    assert_eq!(
        steps[0]["formula"]["set"],
        json!({"net": "event.amount * 2"})
    );
    assert_eq!(steps[0]["formula"]["name"], "price");
    assert_eq!(steps[1]["rhai"]["scriptRef"], "calc-total");
    assert_eq!(steps[1]["rhai"]["name"], "total");
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    let scripts = &compiled.files["decyra-compiled/scripts.yaml"];
    assert!(
        scripts.contains("metadata: {name: \"calc-total\"}\nspec: {\"file\":\"calc/total.rhai\"}"),
        "{scripts}"
    );
}

#[test]
fn the_http_block_becomes_the_listener_and_shows_in_the_overview() {
    let http = "server: demo\nhttp:\n  tls: {cert: \"${setting:tls-cert}\", key: \"${secret:tls-key}\", \
                client_ca: \"${setting:client-ca}\", client_auth: optional}\n  \
                keep_alive: {enabled: true, idle_s: 30}\n  http2: false\n";
    let solution = Solution::new(&[]);
    solution.write("server.yaml", http);
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    let server = &compiled.files["decyra-compiled/server.yaml"];
    let spec = r#"spec: {"tls":{"cert":"${setting:tls-cert}","key":"${secret:tls-key}","clientCa":"${setting:client-ca}","clientAuth":"optional"},"keepAlive":{"enabled":true,"idleSeconds":30},"http2":false}"#;
    assert!(
        server.contains("kind: Listener\nmetadata: {name: \"demo\"}\n") && server.contains(spec),
        "{server}"
    );
    let overview = decyra_authoring::overview(solution.path()).unwrap();
    assert_eq!(overview["server"]["http"]["keep_alive"]["idle_s"], 30);

    solution.write(
        "server.yaml",
        "server: demo\nhttp: {tls: {cert: x, ca: y}, h3: true}\n",
    );
    assert_eq!(
        solution.problems(),
        [
            "server.yaml:2 authoring unknown key 'h3'; expected one of [tls, keep_alive, http2, max_parallel, port, admin_port]",
            "server.yaml:2 authoring unknown key 'ca'; expected one of [cert, key, client_ca, client_auth]",
        ]
    );
}
