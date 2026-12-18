//! Test files, rule sets and profile schemas split with `include`: a
//! suite under `tests/` and a resource's `tests:` file are expanded (one
//! case per line), and every case keeps where it is written; a rule set,
//! its lists and a profile schema ship as the value of the unsplit file.
//! The parts are neither copied nor warned about.

use decyra_authoring::Compiled;
use serde_json::{Value, json};

use crate::support::Solution;

const STREAM: &str = "input: {http: POST /s}
pipeline:
  processors:
    - data: {name: base, file: base.json}
    - rules: {name: r, rules: rules/decide.yaml, lists: rules/lists.yaml, inputs: {amount: \"${event.amount}\"}}
    - profile_read: {name: p, datasourceRef: p, schemaRef: library/profiles/p.yaml, keys: [{profile: card, entity: x}]}
    - resource: res
";

const SUITE: &str = "apiVersion: decyra.io/v1alpha1
kind: TestSuite
metadata: {name: s}
spec:
  pipeline: s
  cases: {include: [cases/rec-0.yaml, cases/rec-1.yaml]}
";

const REC_0: &str = "- name: rec-0
  request: {payload: {amount: 1}}
  given: {include: given/rec-0-stream.yaml}
  expect: {values: {base: {a: 1}}}
";

const REC_1: &str = "- name: rec-1
  request: {payload: {amount: 2}}
  expect: {values: {base: {a: 2}}}
";

const WHOLE: &str = "apiVersion: decyra.io/v1alpha1
kind: TestSuite
metadata: {name: s}
spec:
  pipeline: s
  cases:
    - name: rec-0
      request: {payload: {amount: 1}}
      given: {base: {a: 1}}
      expect: {values: {base: {a: 1}}}
    - name: rec-1
      request: {payload: {amount: 2}}
      expect: {values: {base: {a: 2}}}
";

const RULES: &str = "schema_version: 1
score_bounds: {}
rules:
  - include: decide/large.yaml
  - {include: decide/default.yaml}
";

const LARGE: &str = "- {name: large, number: 1, active: true, conditions: [], actions: [{variable: D, value: review}], scores: []}\n";
const DEFAULT: &str = "- {name: default, number: 9, active: true, conditions: [], actions: [{variable: D, value: approve}], scores: []}\n";

const SCHEMA: &str = "card:
  description: a card
  fields: {include: [card/counts.yaml, card/seen.yaml]}
";

const LIBRARY: &str = "library: r
processor_resources:
  - label: res
    version: 1
    processors:
      - data: {name: rbase, file: base.json}
    tests: library/res-tests.yaml
";

fn files() -> Vec<(&'static str, &'static str)> {
    vec![
        ("base.json", "{\"a\": 0}"),
        ("streams/s.yaml", STREAM),
        ("tests/s.yaml", SUITE),
        ("tests/cases/rec-0.yaml", REC_0),
        ("tests/cases/rec-1.yaml", REC_1),
        ("tests/cases/given/rec-0-stream.yaml", "base: {a: 1}\n"),
        ("rules/decide.yaml", RULES),
        ("rules/decide/large.yaml", LARGE),
        ("rules/decide/default.yaml", DEFAULT),
        ("rules/lists.yaml", "{include: [lists/a.yaml]}\n"),
        ("rules/lists/a.yaml", "[]\n"),
        ("library/profiles/p.yaml", SCHEMA),
        (
            "library/profiles/card/counts.yaml",
            "events: {type: counter}\n",
        ),
        ("library/profiles/card/seen.yaml", "first: {type: min}\n"),
        ("library/r.yaml", LIBRARY),
        (
            "library/res-tests.yaml",
            "cases: {include: cases/res.yaml}\n",
        ),
        ("library/cases/res.yaml", REC_1),
    ]
}

fn compiled(solution: &Solution) -> Compiled {
    decyra_authoring::compile(solution.path(), None).unwrap_or_else(|p| panic!("{p:?}"))
}

fn yaml(text: &str) -> Value {
    serde_saphyr::from_str(text).unwrap()
}

/// `file:line` where case `case` of `suite` is written, with the
/// `include` it came from.
fn place(compiled: &Compiled, suite: &str, case: &str) -> (String, usize, Option<String>) {
    let src = compiled.lines.case(suite, case).unwrap();
    let (file, line, _, from) = src.shown();
    (file.to_owned(), line, from.map(str::to_owned))
}

#[test]
fn split_files_ship_as_the_unsplit_values() {
    let solution = Solution::new(&files());
    let out = compiled(&solution);
    assert_eq!(yaml(&out.files["tests/s.yaml"]), yaml(WHOLE));
    let rules = format!("schema_version: 1\nscore_bounds: {{}}\nrules:\n  {LARGE}  {DEFAULT}");
    assert_eq!(yaml(&out.files["rules/decide.yaml"]), yaml(&rules));
    assert_eq!(yaml(&out.files["rules/lists.yaml"]), json!([]));
    let schema = json!({"card": {"description": "a card",
        "fields": {"events": {"type": "counter"}, "first": {"type": "min"}}}});
    assert_eq!(yaml(&out.files["library/profiles/p.yaml"]), schema);
    let resource = &out.files["decyra-compiled/resources/resource-res-1.yaml"];
    let suite = resource.split("---").last().unwrap();
    let cases = &yaml(suite)["spec"]["cases"];
    assert_eq!(cases, &json!([yaml(WHOLE)["spec"]["cases"][1]]));
    // The parts ship inside their files only, and nothing warns.
    let parts = ["tests/", "rules/", "library/profiles/", "library/cases/"];
    let shipped: Vec<&String> = (out.copies.iter())
        .filter(|f| parts.iter().any(|p| f.starts_with(p)))
        .collect();
    assert!(shipped.is_empty(), "{shipped:?}");
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
}

#[test]
fn every_case_keeps_where_it_is_written() {
    let solution = Solution::new(&files());
    let out = compiled(&solution);
    let from = Some("tests/s.yaml:6".to_owned());
    assert_eq!(
        place(&out, "s", "rec-1"),
        ("tests/cases/rec-1.yaml".to_owned(), 1, from)
    );
    let from = Some("library/res-tests.yaml:1".to_owned());
    assert_eq!(
        place(&out, "resource-res-1", "rec-1"),
        ("library/cases/res.yaml".to_owned(), 1, from)
    );
    // An unsplit suite is copied as written; its cases are placed too.
    solution.write("tests/s.yaml", WHOLE);
    let out = compiled(&solution);
    assert!(!out.files.contains_key("tests/s.yaml"));
    assert!(out.copies.contains(&"tests/s.yaml".to_owned()));
    assert_eq!(
        place(&out, "s", "rec-1"),
        ("tests/s.yaml".to_owned(), 11, None)
    );
}

#[test]
fn a_problem_in_a_part_points_at_it() {
    let solution = Solution::new(&files());
    solution.write("tests/cases/rec-1.yaml", "- {include: missing.yaml}\n");
    solution.write("rules/decide/default.yaml", "- {include: ../decide.yaml}\n");
    solution.write("library/profiles/card/seen.yaml", "events: {type: min}\n");
    let problems = solution.problems();
    let want = [
        "tests/cases/rec-1.yaml:1 missing-file include 'missing.yaml'",
        "rules/decide/default.yaml:1 authoring include cycle",
        "library/profiles/card/seen.yaml:1 duplicate key 'events' is also written at library/profiles/card/counts.yaml:1",
    ];
    for want in want {
        assert!(
            problems.iter().any(|p| p.starts_with(want)),
            "{want}: {problems:?}"
        );
    }
}

#[test]
fn a_test_file_with_include_holds_one_document() {
    let two = format!("{SUITE}---\n{WHOLE}");
    let solution = Solution::new(&files());
    solution.write("tests/s.yaml", &two);
    let problems = solution.problems();
    assert_eq!(
        problems,
        ["tests/s.yaml:1 authoring a test file with `include` holds one document (no `---`)"]
    );
}

#[test]
fn the_overview_reads_a_split_schema_as_the_unsplit_one() {
    let solution = Solution::new(&files());
    let split = decyra_authoring::overview(solution.path()).unwrap();
    let whole =
        "card:\n  description: a card\n  fields: {events: {type: counter}, first: {type: min}}\n";
    solution.write("library/profiles/p.yaml", whole);
    let unsplit = decyra_authoring::overview(solution.path()).unwrap();
    assert_eq!(split["profileTypes"], unsplit["profileTypes"]);
    assert_eq!(split["profileTypes"][0]["description"], json!("a card"));
}

#[test]
fn a_schema_at_the_solution_root_includes_its_parts() {
    let mut files = files();
    files.push(("profiles.yaml", "include: [profiles/card.yaml]\n"));
    files.push((
        "profiles/card.yaml",
        "card: {description: a card, fields: {events: {type: counter}}}\n",
    ));
    files.push((
        "streams/t.yaml",
        "input: {http: POST /t}\npipeline:\n  processors:\n    - profile_read: {name: p, datasourceRef: p, schemaRef: profiles.yaml, keys: [{profile: card, entity: x}]}\n",
    ));
    let solution = Solution::new(&files);
    let out = compiled(&solution);
    assert_eq!(
        yaml(&out.files["profiles.yaml"]),
        json!({"card": {"description": "a card", "fields": {"events": {"type": "counter"}}}})
    );
}
