//! Data files split with `include`, resolved when a reference names them:
//! a model behind `file#`, a file a `data` step reads, a formula library
//! (`formulas/*.yaml`, `functions:` in a library file). The bundle ships
//! the value of the unsplit file.

use serde_json::{Value, json};

use crate::support::Solution;

const SPLIT: &str = "inputs: {include: m/inputs.yaml}
outputs:
  - include: m/outputs.yaml
ruleBases: {include: [m/rules-1.yaml, m/rules-2.yaml]}
";

const WHOLE: &str = "inputs: [{name: amount, range: [0, 100]}]
outputs: [{name: alert, scale: 100}]
ruleBases:
  - {name: b1, rules: [\"IF amount IS low THEN alert IS low\"]}
  - {name: b2, rules: [\"IF amount IS high THEN alert IS high\"]}
";

const LIBRARY: &str = "library: x
blocks:
  risk: {fuzzy: {model: \"./models/m.yaml#\"}}
";

const STREAM: &str = "input: {http: POST /s}
pipeline:
  processors:
    - block: risk
      from: event
    - data: {name: io, file: data/io.yaml}
";

const FILES: [(&str, &str); 10] = [
    ("library/x.yaml", LIBRARY),
    ("library/models/m.yaml", SPLIT),
    (
        "library/models/m/inputs.yaml",
        "- {name: amount, range: [0, 100]}\n",
    ),
    (
        "library/models/m/outputs.yaml",
        "- {name: alert, scale: 100}\n",
    ),
    (
        "library/models/m/rules-1.yaml",
        "- {name: b1, rules: [\"IF amount IS low THEN alert IS low\"]}\n",
    ),
    (
        "library/models/m/rules-2.yaml",
        "- {name: b2, rules: [\"IF amount IS high THEN alert IS high\"]}\n",
    ),
    (
        "data/io.yaml",
        "{include: [io/inputs.yaml, io/outputs.yaml]}\n",
    ),
    ("data/io/inputs.yaml", "inputs: {a: 1}\n"),
    ("data/io/outputs.yaml", "outputs: {b: 2}\n"),
    ("streams/s.yaml", STREAM),
];

#[test]
fn a_split_model_ships_as_the_unsplit_value() {
    let solution = Solution::new(&FILES);
    let compiled =
        decyra_authoring::compile(solution.path(), None).unwrap_or_else(|p| panic!("{p:?}"));
    let model: Value = serde_json::from_str(&compiled.files["library/models/m.yaml"]).unwrap();
    let whole: Value = serde_saphyr::from_str(WHOLE).unwrap();
    assert_eq!(model, whole);
    let io: Value = serde_json::from_str(&compiled.files["data/io.yaml"]).unwrap();
    assert_eq!(io, json!({"inputs": {"a": 1}, "outputs": {"b": 2}}));
    // The parts ship inside their file only.
    let shipped: Vec<&String> = compiled.copies.iter().collect();
    assert!(
        shipped
            .iter()
            .all(|f| !f.contains("models/") && !f.starts_with("data/io")),
        "{shipped:?}"
    );
    assert!(compiled.warnings.is_empty(), "{:?}", compiled.warnings);
}

#[test]
fn a_problem_in_a_split_model_points_at_the_part() {
    let solution = Solution::new(&[
        ("library/x.yaml", LIBRARY),
        (
            "library/models/m.yaml",
            "inputs: {include: m/missing.yaml}\nrules: {include: m/a.yaml}\n",
        ),
        ("library/models/m/a.yaml", "x: {include: ../m.yaml}\n"),
    ]);
    let problems = solution.problems();
    assert!(
        problems.iter().any(|p| p.starts_with("library/models/m.yaml:1 missing-file include 'm/missing.yaml'")),
        "{problems:?}"
    );
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("library/models/m/a.yaml:1 authoring include cycle")),
        "{problems:?}"
    );
}

const MATHS: &str = "library: maths
version: 1.2.0
functions:
  - include: fns/net.yaml
";

const NET: &str = "- name: NET
  params: [{name: x, type: number}]
  returns: number
  description: half
  examples: [{formula: \"NET(4)\", result: 2}]
  formula: \"x / 2\"
";

#[test]
fn functions_in_a_library_file_compile_to_a_formula_library() {
    let solution = Solution::new(&[
        ("library/maths.yaml", MATHS),
        ("library/fns/net.yaml", NET),
        (
            "formulas/more.yaml",
            "library: more\nversion: 1.0.0\nfunctions: {include: more/list.yaml}\n",
        ),
        (
            "formulas/more/list.yaml",
            "- {name: ONE, description: one, examples: [], formula: \"1\"}\n",
        ),
    ]);
    let compiled =
        decyra_authoring::compile(solution.path(), None).unwrap_or_else(|p| panic!("{p:?}"));
    let file = &compiled.files["decyra-compiled/formulas/library/maths.json"];
    let file: Value = serde_json::from_str(file).unwrap();
    let named = (
        &file["library"],
        &file["version"],
        &file["functions"][0]["name"],
    );
    assert_eq!(named, (&json!("maths"), &json!("1.2.0"), &json!("NET")));
    let more: Value = serde_json::from_str(&compiled.files["formulas/more.yaml"]).unwrap();
    assert_eq!(more["functions"][0]["name"], json!("ONE"));
    assert!(
        !compiled.copies.iter().any(|f| f.starts_with("formulas/")),
        "{:?}",
        compiled.copies
    );
}
