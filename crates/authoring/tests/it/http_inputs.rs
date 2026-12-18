//! HTTP inputs: several routes per input, an own background pool, the
//! listener cap, and when a stream answers (`answersAt`).

use serde_json::json;

use crate::support::Solution;

const LIST: &str = "input: {http: [POST /a, GET /a, POST /b], background: {workers: 4, queue: 500}}
output:
  sync_response: {body: {ok: true}}
  after_response: [{data: {name: d, file: t.json}}]
";

#[test]
fn a_route_list_becomes_one_entrypoint_per_route_sharing_one_pool() {
    let solution = Solution::new(&[("t.json", "{}"), ("streams/advice.yaml", LIST)]);
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    let file = &compiled.files["decyra-compiled/streams/advice.yaml"];
    let specs: Vec<(String, serde_json::Value)> = (file.split("---\n"))
        .filter(|doc| doc.contains("kind: Entrypoint"))
        .map(|doc| {
            let name = doc.split("metadata: {name: \"").nth(1).unwrap();
            let name = name.split('"').next().unwrap().to_owned();
            let spec = doc.split("spec: ").nth(1).unwrap().lines().next().unwrap();
            (name, serde_json::from_str(spec).unwrap())
        })
        .collect();
    let routes: Vec<(&str, &str, &str)> = (specs.iter())
        .map(|(name, s)| {
            (
                name.as_str(),
                s["method"].as_str().unwrap(),
                s["path"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        routes,
        [
            ("advice", "POST", "/a"),
            ("advice-2", "GET", "/a"),
            ("advice-3", "POST", "/b")
        ]
    );
    assert_eq!(
        specs[0].1["background"],
        json!({"workers": 4, "queue": 500})
    );
    for (_, spec) in &specs[1..] {
        assert_eq!(spec["backgroundRef"], "advice");
        assert_eq!(spec["pipelineRef"], "advice");
        assert!(spec.get("background").is_none());
    }
}

#[test]
fn the_overview_and_the_stream_model_show_routes_and_when_a_stream_answers() {
    let solution = Solution::new(&[
        ("t.json", "{}"),
        ("streams/advice.yaml", LIST),
        (
            "streams/score.yaml",
            "input: {http: POST /score}\noutput: {sync_response: {body: {ok: true}}}\n",
        ),
        (
            "streams/replay.yaml",
            "input: {http: POST /replay, runs: advice}\n",
        ),
    ]);
    let overview = decyra_authoring::overview(solution.path()).unwrap();
    let stream = |name: &str| {
        let streams = overview["streams"].as_array().unwrap();
        streams.iter().find(|s| s["name"] == name).unwrap().clone()
    };
    assert_eq!(
        stream("advice")["routes"],
        json!(["POST /a", "GET /a", "POST /b"])
    );
    assert_eq!(stream("advice")["summary"], "POST /a, GET /a, POST /b");
    assert_eq!(stream("advice")["answersAt"], "once");
    assert_eq!(stream("score")["answersAt"], "end");
    assert_eq!(stream("score")["routes"], json!(["POST /score"]));
    assert_eq!(
        stream("replay")["answersAt"],
        "once",
        "it runs a stream with an after part"
    );
    let model = decyra_authoring::stream_model(solution.path(), "advice")
        .unwrap()
        .unwrap();
    assert_eq!(model["input"]["answersAt"], "once");
    assert_eq!(model["input"]["routes"][1], "GET /a");
    assert_eq!(
        model["input"]["background"],
        json!({"workers": 4, "queue": 500})
    );
}

#[test]
fn background_only_on_http_inputs_and_each_route_once() {
    let solution = Solution::new(&[(
        "streams/nightly.yaml",
        "input: {cron: \"0 0 * * * *\", background: {workers: 1, wait: 2}}\n",
    )]);
    assert_eq!(
        solution.problems(),
        [
            "streams/nightly.yaml:1 authoring background: only on an `http` or `feed` input",
            "streams/nightly.yaml:1 authoring unknown key 'wait'; expected one of [workers, queue]",
        ]
    );
    let solution = Solution::new(&[("streams/twice.yaml", "input: {http: [POST /a, POST /a]}\n")]);
    assert_eq!(
        solution.problems(),
        ["streams/twice.yaml:1 authoring http: 'POST /a' listed twice"]
    );
}

#[test]
fn max_parallel_becomes_the_listeners_cap() {
    let solution = Solution::new(&[]);
    solution.write("server.yaml", "server: demo\nhttp: {max_parallel: 200}\n");
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    let server = &compiled.files["decyra-compiled/server.yaml"];
    assert!(server.contains(r#"spec: {"maxParallel":200}"#), "{server}");
}
