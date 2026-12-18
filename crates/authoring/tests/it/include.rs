//! `{include: <file>}` in library and stream documents: a value replaced
//! by a file, list items spliced, a mapping joined, nested includes, and
//! problems at their place in the included file.

use serde_json::json;

use crate::support::Solution;

const RESOURCE: &str = "library: cuc
processor_resources:
  - label: u20
    version: 1
    processors:
      - {include: units/01-prepare.yaml}
      - formula: {name: middle, formula: \"2\"}
      - {include: units/02-score.yaml}
";

const PREPARE: &str = "- formula: {name: first, formula: \"1\"}
";

const SCORE: &str = "- fuzzy:
    name: risk
    from: event
    model: {include: ../models/u20.fuzzy.yaml}
- formula: {name: last, formula: \"3\"}
";

const MODEL: &str = "inputs:
  amount: {range: [0, 100], terms: {low: [0, 0, 50], high: [50, 100, 100]}}
";

const STREAM: &str = "input: {http: POST /s}
pipeline:
  processors:
    - resource: u20
";

fn cuc(files: &[(&str, &str)]) -> Solution {
    let mut all = vec![
        ("library/cuc/u20/resource.yaml", RESOURCE),
        ("library/cuc/u20/units/01-prepare.yaml", PREPARE),
        ("library/cuc/u20/units/02-score.yaml", SCORE),
        ("library/cuc/u20/models/u20.fuzzy.yaml", MODEL),
        ("streams/s.yaml", STREAM),
    ];
    all.extend_from_slice(files);
    Solution::new(&all)
}

#[test]
fn units_are_spliced_and_a_model_is_included_in_its_step() {
    let solution = cuc(&[]);
    let steps = solution.steps("s");
    let names: Vec<&str> = (steps.iter())
        .map(|s| {
            s.as_object().unwrap().values().next().unwrap()["name"]
                .as_str()
                .unwrap()
        })
        .collect();
    assert_eq!(names, ["first", "middle", "risk", "last"]);
    let model: serde_json::Value = serde_saphyr::from_str(MODEL).unwrap();
    assert_eq!(steps[2]["fuzzy"]["model"], model);
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    assert!(compiled.copies.iter().all(|f| !f.starts_with("library/")));
    // The model shows a spliced step where the include is written.
    let model = decyra_authoring::stream_model(solution.path(), "s")
        .unwrap()
        .unwrap();
    let risk = &model["processors"][0]["children"][2];
    assert_eq!(
        risk["source"],
        json!({"file": "library/cuc/u20/resource.yaml", "line": 8, "column": 10})
    );
}

#[test]
fn a_formula_set_takes_its_entries_from_several_files() {
    let library = "library: f
formula_sets:
  price:
    set:
      - {include: sets/a.yaml}
      - {net: \"event.amount\"}
      - {include: sets/b.yaml}
";
    let stream = "input: {http: POST /s}
pipeline:
  processors:
    - formula: price
";
    let solution = Solution::new(&[
        ("library/f.yaml", library),
        ("library/sets/a.yaml", "- {base: \"1\"}\n- {fee: \"2\"}\n"),
        ("library/sets/b.yaml", "- {gross: \"net + fee\"}\n"),
        ("streams/s.yaml", stream),
    ]);
    let steps = solution.steps("s");
    assert_eq!(
        steps[0]["formula"]["set"],
        json!([{"base": "1"}, {"fee": "2"}, {"net": "event.amount"}, {"gross": "net + fee"}])
    );
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    let message = "formula set, 'gross' (entry 4): boom";
    let (number, src) = compiled.lines.formula_entry("s", "price", message).unwrap();
    assert_eq!(number, 4);
    assert_eq!(
        src.shown(),
        ("library/sets/b.yaml", 1, 3, Some("library/f.yaml:7"))
    );
    let (number, src) = compiled
        .lines
        .formula_entry("s", "price", "formula set, (entry 3): x")
        .unwrap();
    assert_eq!((number, src.shown()), (3, ("library/f.yaml", 6, 9, None)));
}

#[test]
fn an_include_next_to_keys_joins_them_and_a_key_in_both_is_a_problem() {
    let stream = "input: {http: POST /s}
pipeline:
  processors:
    - respond:
        body: {include: body.yaml, status: ok}
";
    let solution = Solution::new(&[
        ("streams/s.yaml", stream),
        ("streams/body.yaml", "kind: \"${event.kind}\"\n"),
    ]);
    let steps = solution.steps("s");
    assert_eq!(
        steps[0]["respond"]["body"],
        json!({"status": "ok", "kind": "${event.kind}"})
    );
    solution.write("streams/body.yaml", "kind: x\nstatus: no\n");
    assert_eq!(
        solution.problems(),
        [
            "streams/body.yaml:2 duplicate key 'status' is also written at streams/s.yaml:5 (included from streams/s.yaml:5)"
        ]
    );
}

#[test]
fn a_cycle_an_escape_and_a_map_as_list_item_are_problems() {
    let solution = cuc(&[
        (
            "library/cuc/u20/units/01-prepare.yaml",
            "- {include: 03-loop.yaml}\n- {include: ../../../../../etc/x.yaml}\n- {include: ../models/u20.fuzzy.yaml}\n",
        ),
        (
            "library/cuc/u20/units/03-loop.yaml",
            "- {include: 01-prepare.yaml}\n",
        ),
    ]);
    assert_eq!(
        solution.problems(),
        [
            "library/cuc/u20/units/03-loop.yaml:1 authoring include cycle: library/cuc/u20/resource.yaml -> library/cuc/u20/units/01-prepare.yaml -> library/cuc/u20/units/03-loop.yaml -> library/cuc/u20/units/01-prepare.yaml (included from library/cuc/u20/units/01-prepare.yaml:1)",
            "library/cuc/u20/units/01-prepare.yaml:2 authoring include '../../../../../etc/x.yaml': outside the solution and its shared folders (included from library/cuc/u20/resource.yaml:6)",
            "library/cuc/u20/models/u20.fuzzy.yaml:1 authoring include '../models/u20.fuzzy.yaml': expected a list in the file (included from library/cuc/u20/units/01-prepare.yaml:3)",
        ]
    );
}

#[test]
fn a_problem_in_an_included_file_points_there() {
    let solution = cuc(&[(
        "library/cuc/u20/units/01-prepare.yaml",
        "- formula: {name: first, formula: \"1\"}\n- branch: 5\n",
    )]);
    assert_eq!(
        solution.problems(),
        [
            "library/cuc/u20/units/01-prepare.yaml:2 authoring branch: expected a list of lanes (included from library/cuc/u20/resource.yaml:6)"
        ]
    );
}

#[test]
fn a_stream_includes_its_processors() {
    let stream = "input: {http: POST /s}
pipeline:
  processors: {include: parts/steps.yaml}
";
    let solution = Solution::new(&[
        ("streams/s.yaml", stream),
        (
            "streams/parts/steps.yaml",
            "- formula: {name: one, formula: \"1\"}\n",
        ),
    ]);
    assert_eq!(solution.steps("s")[0]["formula"]["name"], json!("one"));
}

const PARTS: &str = "input: {http: POST /s}
pipeline:
  processors:
    - include: [parts/a.yaml, parts/b.yaml]
    - respond:
        body: {include: [body/one.yaml, body/two.yaml]}
";

#[test]
fn include_takes_a_list_of_files_for_a_mapping_and_for_a_list() {
    let solution = Solution::new(&[
        ("streams/s.yaml", PARTS),
        (
            "streams/parts/a.yaml",
            "- formula: {name: one, formula: \"1\"}\n",
        ),
        (
            "streams/parts/b.yaml",
            "- formula: {name: two, formula: \"2\"}\n",
        ),
        ("streams/body/one.yaml", "a: \"${one}\"\n"),
        ("streams/body/two.yaml", "b: \"${two}\"\n"),
    ]);
    let steps = solution.steps("s");
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[1]["formula"]["name"], json!("two"));
    assert_eq!(
        steps[2]["respond"]["body"],
        json!({"a": "${one}", "b": "${two}"})
    );
    solution.write("streams/body/two.yaml", "x: 1\na: 2\n");
    assert_eq!(
        solution.problems(),
        [
            "streams/body/two.yaml:2 duplicate key 'a' is also written at streams/body/one.yaml:1 (included from streams/s.yaml:6)"
        ]
    );
    solution.write("streams/body/two.yaml", "- 1\n");
    assert_eq!(
        solution.problems(),
        [
            "streams/body/two.yaml:1 authoring include 'body/two.yaml': expected a mapping in the file (included from streams/s.yaml:6)"
        ]
    );
}

#[test]
fn a_model_under_library_is_data_and_an_unnamed_one_a_warning() {
    let score =
        "- fuzzy: {name: risk, from: event, model: \"library/cuc/u20/models/u20.fuzzy.yaml#\"}\n";
    let solution = cuc(&[
        ("library/cuc/u20/units/02-score.yaml", score),
        ("library/cuc/u20/models/u21.fuzzy.yaml", MODEL),
        ("library/cuc/u20/models/{v}.yaml", MODEL),
    ]);
    let compiled =
        decyra_authoring::compile(solution.path(), None).unwrap_or_else(|p| panic!("{p:?}"));
    assert!(
        (compiled.copies.iter()).any(|f| f == "library/cuc/u20/models/u20.fuzzy.yaml"),
        "{:?}",
        compiled.copies
    );
    let warnings: Vec<(String, String)> = (compiled.warnings.iter())
        .map(|w| (w.code.to_string(), w.file.clone().unwrap_or_default()))
        .collect();
    let code = "unreferenced-library-file".to_owned();
    assert_eq!(
        warnings,
        [
            (
                code.clone(),
                "library/cuc/u20/models/u21.fuzzy.yaml".to_owned()
            ),
            (code, "library/cuc/u20/models/{v}.yaml".to_owned()),
        ]
    );
    let variants = "- fuzzy: {name: risk, from: event, variants: [u20, u21], variant: event.v, model: \"library/cuc/u20/models/{variant}.fuzzy.yaml#\"}\n";
    solution.write("library/cuc/u20/units/02-score.yaml", variants);
    solution.write(
        "library/cuc/u20/models/{v}.yaml",
        "{include: u20.fuzzy.yaml}\n",
    );
    // Both variants are named; a data file's own `include` is not expanded
    // (it ships as written), so the model it names stays data.
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    let warned: Vec<_> = compiled.warnings.iter().map(|w| w.file.clone()).collect();
    assert_eq!(warned, [Some("library/cuc/u20/models/{v}.yaml".to_owned())]);
    assert!((compiled.copies.iter()).any(|f| f == "library/cuc/u20/models/u20.fuzzy.yaml"));
}
