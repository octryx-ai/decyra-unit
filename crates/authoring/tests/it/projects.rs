//! A project of several servers: stores shared through a library of a
//! shared folder, and the overview of all servers at once.

use serde_json::{Value, json};

use crate::shared::project;

const STORES: &str = "library: common
stores:
  state: {type: memory}
";

#[test]
fn a_server_takes_a_shared_store_by_name() {
    let project = project();
    project.write("common/library/stores.yaml", STORES);
    project.write(
        "servers/a/server.yaml",
        "server: a\nshared: [../../common]\nstores: {state: state, own: {type: memory}}\n",
    );
    let server = project.path().join("servers/a");
    let compiled = decyra_authoring::compile(&server, None).unwrap_or_else(|p| panic!("{p:?}"));
    let stores = &compiled.files["decyra-compiled/server.yaml"];
    assert!(
        stores.contains("metadata: {name: \"state\"}\nspec: {\"type\":\"memory\"}"),
        "{stores}"
    );
    assert!(stores.contains("metadata: {name: \"own\"}"), "{stores}");
    let overview = decyra_authoring::overview(&server).unwrap();
    assert_eq!(
        overview["stores"][0]["source"]["file"],
        "../../common/library/stores.yaml"
    );

    project.write(
        "servers/a/server.yaml",
        "server: a\nshared: [../../common]\nstores: {state: other}\n",
    );
    let problems = decyra_authoring::compile(&server, None).unwrap_err();
    assert!(
        problems.iter().any(|d| d
            .message
            .contains("names the shared store 'other', which no library declares")),
        "{problems:?}"
    );
}

/// Two servers sharing `common/`: `a` writes the profile, `b` reads it.
fn two_servers() -> crate::support::Solution {
    let project = project();
    project.write("common/library/stores.yaml", STORES);
    project.write(
        "common/p.json",
        r#"{"card": {"description": "one per card", "key": "card id",
                    "fields": {"n": {"type": "counter", "rs": "Card_N"}}}}"#,
    );
    let read = "{profile_read: {name: r, datasourceRef: state, schemaRef: p.json}}";
    let write = "{profile_update: {name: w, datasourceRef: state, schemaRef: p.json}}";
    project.write(
        "servers/a/server.yaml",
        "server: a\ntask: Schreibt Profile.\nlimits: {budget_ms: 80}\nshared: [../../common]\nstores: {state: state}\nroles: {api: [s]}\n",
    );
    project.write(
        "servers/a/streams/w.yaml",
        &format!("input: {{run: true}}\npipeline: {{processors: [{write}]}}\n"),
    );
    project.write(
        "servers/b/server.yaml",
        "server: b\nshared: [../../common]\nstores: {state: state}\n",
    );
    project.write(
        "servers/b/streams/r.yaml",
        &format!(
            "channel: Bewertung\ninput: {{http: POST /r, budget_ms: 40}}\npipeline: {{processors: [{read}, {{resource: pair}}]}}\n"
        ),
    );
    project.write("project.yaml", "project: demo\n");
    std::fs::remove_file(project.path().join("server.yaml")).unwrap();
    project
}

#[test]
fn a_project_folder_gives_the_overview_of_all_its_servers() {
    let project = two_servers();
    let overview = decyra_authoring::overview(project.path()).unwrap();
    assert_eq!(overview["project"], json!({"project": "demo"}));
    let servers: Vec<&str> = (overview["servers"].as_array().unwrap().iter())
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(servers, ["a", "b"]);
    assert_eq!(overview["servers"][0]["path"], "servers/a");
    assert_eq!(
        overview["servers"][0]["roles"],
        json!([{"name": "api", "streams": ["s"]}])
    );
    let profiles = &overview["profiles"][0];
    assert_eq!(
        (&profiles["writerServers"], &profiles["readerServers"]),
        (&json!(["a"]), &json!(["b"])),
        "{overview:#}"
    );
    assert_eq!(profiles["readers"], json!([{"server": "b", "stream": "r"}]));
    // Neither step names a type: both are unresolved, with their server.
    assert_eq!(
        profiles["unresolved"],
        json!([{"server": "a", "stream": "w", "step": "w", "mode": "update"},
               {"server": "b", "stream": "r", "step": "r", "mode": "read"}])
    );
    assert_eq!(
        overview["profileTypes"],
        json!([{"schema": "p.json", "store": "state", "type": "card",
                "writers": [], "readers": [], "candidates": [], "description": "one per card", "key": "card id",
                "fields": [{"name": "n", "type": "counter", "sourceNote": "Card_N"}]}])
    );
    let shared = overview["shared"].as_array().unwrap();
    let pair = (shared.iter())
        .find(|s| s["name"] == "pair@1")
        .expect("the shared resource");
    assert_eq!(pair["folder"], "common");
    assert_eq!(pair["servers"], json!(["a", "b"]), "{overview:#}");
    let state = (shared.iter())
        .find(|s| s["kind"] == "store")
        .expect("the shared store");
    assert_eq!(state["servers"], json!(["a", "b"]), "{overview:#}");
}

#[test]
fn the_project_overview_lists_servers_and_entrypoints() {
    let project = two_servers();
    let overview = decyra_authoring::overview(project.path()).unwrap();
    let (a, b) = (&overview["servers"][0], &overview["servers"][1]);
    assert_eq!(
        (&a["task"], &a["budgetMs"]),
        (&json!("Schreibt Profile."), &json!(80))
    );
    assert_eq!((&b["task"], &b["budgetMs"]), (&json!(null), &json!(null)));
    assert_eq!(
        b["streams"],
        json!([{"name": "r", "title": null, "trigger": "http", "summary": "POST /r", "roles": [],
                "channel": "Bewertung", "budgetMs": 40, "runs": null, "entrypoint": true,
                "tenants": false, "source": {"file": "servers/b/streams/r.yaml", "line": 1}}])
    );
    let entries: Vec<Value> = (a["streams"].as_array().unwrap().iter())
        .map(|s| json!([s["name"], s["runs"], s["entrypoint"], s["channel"]]))
        .collect();
    assert_eq!(
        entries,
        [
            json!(["r", "s", true, null]),
            json!(["s", null, true, null]),
            json!(["v", null, false, null]),
            json!(["w", null, false, null]),
        ]
    );
}

#[test]
fn a_shared_data_file_is_unreferenced_only_when_no_server_names_it() {
    let project = two_servers();
    project.write("common/library/m/used.yaml", "a: 1\n");
    project.write("common/library/m/unused.yaml", "a: 2\n");
    let data = "{data: {name: d, file: library/m/used.yaml}}";
    project.write(
        "servers/a/streams/w.yaml",
        &format!("input: {{run: true}}\npipeline: {{processors: [{data}]}}\n"),
    );
    // Server b names neither file: each server leaves the shared ones to the project.
    let server = project.path().join("servers/b");
    let compiled = decyra_authoring::compile(&server, None).unwrap_or_else(|p| panic!("{p:?}"));
    let codes: Vec<&str> = compiled.warnings.iter().map(|w| w.code.as_str()).collect();
    assert!(!codes.contains(&"unreferenced-library-file"), "{codes:?}");
    let overview = decyra_authoring::overview(project.path()).unwrap();
    let warned: Vec<&Value> = (overview["warnings"].as_array().unwrap().iter())
        .filter(|w| w["code"] == "unreferenced-library-file")
        .map(|w| &w["file"])
        .collect();
    assert_eq!(warned, [&json!("common/library/m/unused.yaml")]);
}

#[test]
fn a_shared_schema_with_includes_is_expanded() {
    let project = two_servers();
    project.write(
        "common/p.yaml",
        "# the profile types\ninclude:\n  - p/card.yaml\n",
    );
    project.write(
        "common/p/card.yaml",
        "card: {description: one per card, key: card id, fields: {n: {type: counter, rs: Card_N}}}\n",
    );
    let read = "{profile_read: {name: r, datasourceRef: state, schemaRef: p.yaml}}";
    project.write(
        "servers/b/streams/r.yaml",
        &format!("input: {{http: POST /r}}\npipeline: {{processors: [{read}]}}\n"),
    );
    let server = project.path().join("servers/b");
    let compiled = decyra_authoring::compile(&server, None).unwrap_or_else(|p| panic!("{p:?}"));
    let schema = &compiled.files["p.yaml"];
    assert!(schema.contains("\"card\""), "{schema}");
}
