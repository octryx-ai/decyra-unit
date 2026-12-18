//! An input's `names` and `set`: carried to the entrypoint, only on http,
//! queue and feed inputs. What they may hold is checked when the bundle
//! loads (`decyra-processor`, `input_names`).

use serde_json::json;

use crate::support::Solution;

const STREAM: &str = "input:
  http: POST /in
  names: {prefix: IDVAR_, case: upper, keep_json: [lang], drop: [url], flatten: true, drop_null: true}
  set: {IDVAR_SERVICEID: \"21\"}
output: {sync_response: {body: {ok: true}}}
";

#[test]
fn names_and_set_go_to_the_entrypoint() {
    let solution = Solution::new(&[("streams/in.yaml", STREAM)]);
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    let file = &compiled.files["decyra-compiled/streams/in.yaml"];
    let entrypoint = (file.split("---\n"))
        .find(|doc| doc.contains("kind: Entrypoint"))
        .unwrap();
    let spec = entrypoint.split("spec: ").nth(1).unwrap().lines().next();
    let spec: serde_json::Value = serde_json::from_str(spec.unwrap()).unwrap();
    let names = json!({"prefix": "IDVAR_", "case": "upper", "keepJson": ["lang"], "drop": ["url"], "flatten": true, "dropNull": true});
    assert_eq!(spec["names"], names);
    assert_eq!(spec["set"], json!({"IDVAR_SERVICEID": "21"}));
}

#[test]
fn names_only_where_an_event_arrives() {
    let solution = Solution::new(&[(
        "streams/nightly.yaml",
        "input: {cron: \"0 0 * * * *\", names: {case: upper, keep: [a]}}\n",
    )]);
    assert_eq!(
        solution.problems(),
        [
            "streams/nightly.yaml:1 authoring names: only on an `http`, `queue` or `feed` input",
            "streams/nightly.yaml:1 authoring unknown key 'keep'; expected one of [prefix, case, keep_json, drop, flatten, separator, drop_null]",
        ]
    );
}
