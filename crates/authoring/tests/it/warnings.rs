//! Warnings, which never stop a compile: library entries no stream uses
//! (`unused-library-entry`, also per role and across a project's shared
//! folders) and contribution times visibly not in their profile type's
//! `timeUnit` (`profile-time-unit`).

use serde_json::json;

use crate::support::Solution;

const LIBRARY: &str = "library: lib
processor_resources:
  - label: outer
    version: 1
    processors:
      - resource: inner
  - label: inner
    version: 1
    processors:
      - formula: deep
  - label: lonely
    version: 1
    processors:
      - formula: {name: x, formula: \"1\"}
formula_sets:
  price: {set: {net: \"event.amount * 2\"}}
  deep: {set: {d: \"1\"}}
  bound: {set: {b: \"entity_in.amount\"}}
  stale: {set: {s: \"1\"}}
";

const STREAMS: &str = "input: {http: POST /s}
pipeline:
  processors:
    - formula: {name: entity_in, formula: \"event\"}
    - resource: outer
    - formula: price
    - formula: {set: bound, name: b1, bind: {entity_in: entity_in}}
";

/// `file:line code message` of each warning of a compile.
fn warnings(solution: &Solution, role: Option<&str>) -> Vec<String> {
    let compiled =
        decyra_authoring::compile(solution.path(), role).unwrap_or_else(|p| panic!("{p:?}"));
    (compiled.warnings.iter())
        .map(|d| {
            let line = d.position.map_or(0, |p| p.line);
            let file = d.file.clone().unwrap_or_default();
            format!("{file}:{line} {} {}", d.code, d.message)
        })
        .collect()
}

#[test]
fn an_entry_no_stream_uses_is_a_warning_with_its_place() {
    let solution = Solution::new(&[("library/lib.yaml", LIBRARY), ("streams/s.yaml", STREAMS)]);
    assert_eq!(
        warnings(&solution, None),
        [
            "library/lib.yaml:11 unused-library-entry resource 'lonely@1' is not used by any stream (directly, through another resource or a block of the library); call it or remove it",
            "library/lib.yaml:19 unused-library-entry formula set 'stale' is not used by any stream (directly, through another resource or a block of the library); call it or remove it",
        ]
    );
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    assert_eq!(
        compiled.warnings[0].params,
        *json!({"kind": "resource", "name": "lonely@1"})
            .as_object()
            .unwrap()
    );
}

#[test]
fn the_overview_marks_unused_entries_and_lists_the_warnings() {
    let solution = Solution::new(&[("library/lib.yaml", LIBRARY), ("streams/s.yaml", STREAMS)]);
    let overview = decyra_authoring::overview(solution.path()).unwrap();
    let unused = |key: &str, name: &str| {
        let list = overview[key].as_array().unwrap();
        let field = if key == "library" { "key" } else { "name" };
        list.iter().find(|e| e[field] == name).unwrap()["unused"].clone()
    };
    assert_eq!(
        [
            unused("library", "inner@1"),
            unused("library", "lonely@1"),
            unused("formulaSets", "deep"),
            unused("formulaSets", "bound"),
            unused("formulaSets", "stale"),
        ],
        [
            json!(false),
            json!(true),
            json!(false),
            json!(false),
            json!(true)
        ]
    );
    assert_eq!(overview["warnings"].as_array().unwrap().len(), 2);
    assert_eq!(
        overview["warnings"][1]["code"],
        json!("unused-library-entry")
    );
}

#[test]
fn a_role_check_names_what_only_other_roles_use() {
    let solution = Solution::new(&[
        ("library/lib.yaml", LIBRARY),
        ("streams/s.yaml", STREAMS),
        (
            "streams/t.yaml",
            "input: {http: POST /t}\npipeline: {processors: [{resource: lonely}]}\n",
        ),
    ]);
    solution.write(
        "server.yaml",
        "server: demo\nroles: {api: [s], side: [t]}\n",
    );
    assert_eq!(warnings(&solution, None).len(), 1, "only 'stale'");
    let side = warnings(&solution, Some("side"));
    assert!(
        side.contains(&"library/lib.yaml:3 unused-library-entry resource 'outer@1' is not used by role 'side' (only by other roles)".to_owned()),
        "{side:#?}"
    );
    assert!(
        side.iter()
            .any(|w| w.contains("formula set 'price' is not used by role 'side'"))
    );
    assert!(
        side.iter()
            .any(|w| w.contains("'stale' is not used by any stream"))
    );
    assert!(!side.iter().any(|w| w.contains("lonely")), "{side:#?}");
}

#[test]
fn a_shared_entry_is_judged_by_the_whole_project() {
    let project = crate::shared::project();
    project.write(
        "common/library/more.yaml",
        "library: more\nformula_sets:\n  for_b: {set: {x: \"1\"}}\n  nobody: {set: {y: \"1\"}}\n",
    );
    project.write(
        "servers/b/server.yaml",
        "server: b\nshared: [../../common]\n",
    );
    project.write(
        "servers/b/streams/w.yaml",
        "input: {http: POST /w}\npipeline: {processors: [{formula: for_b}]}\n",
    );
    project.write("project.yaml", "project: demo\n");
    std::fs::remove_file(project.path().join("server.yaml")).unwrap();
    let a = project.path().join("servers/a");
    let compiled = decyra_authoring::compile(&a, None).unwrap_or_else(|p| panic!("{p:?}"));
    assert!(compiled.warnings.is_empty(), "{:?}", compiled.warnings);

    let overview = decyra_authoring::overview(project.path()).unwrap();
    let shared = overview["shared"].as_array().unwrap();
    let unused = |name: &str| shared.iter().find(|e| e["name"] == name).unwrap()["unused"].clone();
    assert_eq!(
        [unused("pair@1"), unused("for_b"), unused("nobody")],
        [json!(false), json!(false), json!(true)]
    );
    assert_eq!(
        overview["warnings"],
        json!([{"code": "unused-library-entry", "file": "common/library/more.yaml", "line": 4,
                "column": null, "params": {"kind": "formulaSet", "name": "nobody"},
                "message": "formula set 'nobody' of shared folder 'common' is not used by any server of the project"}])
    );
}

const SCHEMA: &str = r#"{
  "card": {"timeUnit": {"perSecond": 100000}, "fields": {"n": {"type": "counter"}}},
  "milli": {"time_unit": {"per_second": 1000}, "fields": {"n": {"type": "counter"}}},
  "plain": {"n": {"type": "counter"}}
}"#;

/// A `profile_update` with `changes` as written.
fn update(name: &str, changes: &str) -> String {
    format!(
        "    - profile_update: {{name: {name}, datasourceRef: p, schemaRef: p.json, changes: {changes}}}\n"
    )
}

/// Steps writing `card`, `milli` and `plain` with times as written, and a
/// step whose `changes` come from `s/contrib.rhai`.
fn timed() -> Solution {
    let mut stream = "input: {http: POST /s}\npipeline:\n  processors:\n".to_owned();
    for (name, profile, time) in [
        ("zero", "card", "0"),
        ("constant", "card", "\"1700000000\""),
        ("clock", "card", "\"${meta.now}\""),
        ("event", "card", "\"${event.t}\""),
        ("milli", "milli", "\"${meta.now}\""),
        ("plain", "plain", "0"),
    ] {
        let changes =
            format!("[{{profile: {profile}, entity: x, time: {time}, fields: {{n: 1}}}}]");
        stream.push_str(&update(name, &changes));
    }
    stream.push_str("    - script: s/contrib.rhai\n");
    stream.push_str(&update("scripted", "\"${contrib}\""));
    let script = "let out = [#{profile: \"card\", entity: event.card, time: meta.now, fields: #{n: 1}}];\nout.push(#{profile: \"milli\", time: now_ms(), entity: 1});\nout.push(#{time: 0, profile: \"plain\"});\nout";
    Solution::new(&[
        ("p.json", SCHEMA),
        ("s/contrib.rhai", script),
        ("streams/s.yaml", &stream),
    ])
}

#[test]
fn a_time_visibly_in_another_unit_is_a_warning() {
    let solution = timed();
    let card = "profile type 'card' counts contribution times in epoch seconds × 100000 (timeUnit perSecond: 100000), but";
    assert_eq!(
        warnings(&solution, None),
        [
            format!(
                "streams/s.yaml:4 profile-time-unit step 'zero': {card} the contribution time is 0: expire and age limits compare with 0 and misfire"
            ),
            format!(
                "streams/s.yaml:5 profile-time-unit step 'constant': {card} the contribution time is the constant 1700000000, not the time of the event"
            ),
            format!(
                "streams/s.yaml:6 profile-time-unit step 'clock': {card} the contribution time is meta.now, in epoch milliseconds; convert it to the type's unit"
            ),
            format!(
                "streams/s.yaml:11 profile-time-unit step 'scripted': {card} the contribution time is meta.now, in epoch milliseconds; convert it to the type's unit (script s/contrib.rhai)"
            ),
        ]
    );
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    assert_eq!(
        compiled.warnings[2].params,
        *json!({"step": "clock", "profile": "card", "perSecond": 100_000, "time": "meta.now"})
            .as_object()
            .unwrap()
    );
}

#[test]
fn a_script_time_without_its_type_in_the_map_counts_only_for_the_one_type() {
    let schema =
        r#"{"card": {"timeUnit": {"perSecond": 100000}, "fields": {"n": {"type": "counter"}}}}"#;
    let stream = format!(
        "input: {{http: POST /s}}\npipeline:\n  processors:\n    - script: s/c.rhai\n{}",
        update("w", "\"${c}\"")
    );
    let one = "let p = \"card\";\nlet c = #{profile: \"card\", entity: 1};\nc.time = 0;\n[#{entity: 1, time: 0}]";
    let solution = Solution::new(&[
        ("p.json", schema),
        ("s/c.rhai", one),
        ("streams/s.yaml", &stream),
    ]);
    let found = warnings(&solution, None);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].contains("the contribution time is 0"),
        "{found:#?}"
    );

    let two = "[#{profile: \"card\", entity: 1, time: event.t}, #{profile: \"other\", time: 0}, #{entity: 2, time: 0}]";
    solution.write("s/c.rhai", two);
    assert_eq!(warnings(&solution, None), Vec::<String>::new());
}

/// A library function without `returns`, `blank` or a parameter's `type`
/// is a warning at its place: the catalog and the glossary show them.
#[test]
fn an_incomplete_library_function_is_a_warning() {
    let functions = "library: fns
functions:
  - {name: FULL, params: [{name: x, type: number}], returns: number, blank: Blank is 0.,
     description: full, examples: [{formula: FULL(1), result: 1}], formula: x}
  - {name: BARE, params: [{name: x}], description: bare, examples: [{formula: BARE(1), result: 1}], formula: x}
";
    let streams = "input: {http: POST /s}\npipeline:\n  processors:\n    - formula: {name: a, formula: \"FULL(BARE(1))\"}\n";
    let solution = Solution::new(&[("library/fns.yaml", functions), ("streams/s.yaml", streams)]);
    assert_eq!(
        warnings(&solution, None),
        [
            "library/fns.yaml:5 incomplete-library-function library function BARE has no returns, blank, the type of parameter 'x': the formula catalog and the glossary show it"
        ]
    );
}
