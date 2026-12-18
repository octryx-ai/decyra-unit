//! Data files in YAML: kept as written like a JSON file, read to the same
//! value as their JSON twin, refused with file, line and column.

use decyra_model::data_file::{is_yaml, parse};
use decyra_model::{Code, Position, digest_dir, load_dir, load_dir_partly};
use serde_json::json;

use crate::support::dir_with;

const SCRIPT: &str =
    "apiVersion: decyra.io/v1alpha1\nkind: Script\nmetadata: {name: s}\nspec: {file: s.rhai}\n";

const YAML: &str = "# limits per country\nmax: 1000\nratio: 0.5\ncountry: NO\nopen: no\nflag: true\nnone: null\nbands: [{low: 1, high: 2.5}, {low: 3}]\n";

const JSON: &str = r#"{"max": 1000, "ratio": 0.5, "country": "NO", "open": "no", "flag": true, "none": null, "bands": [{"low": 1, "high": 2.5}, {"low": 3}]}"#;

#[test]
fn a_yaml_data_file_reads_like_its_json_twin() {
    assert!(is_yaml("p.yaml") && is_yaml("data/p.YML") && !is_yaml("p.json"));
    let yaml = parse("limits.yaml", YAML).unwrap();
    assert_eq!(yaml, parse("limits.json", JSON).unwrap());
    assert_eq!(yaml["open"], json!("no"), "YAML 1.2: `no` stays text");
    assert_eq!(yaml["max"], json!(1000), "an integer stays an integer");
}

#[test]
fn a_yaml_data_file_is_kept_as_written() {
    let files = [
        ("bundle.yaml", SCRIPT),
        ("s.rhai", "1"),
        ("limits.yaml", YAML),
        ("list.yml", "- a\n- b\n"),
    ];
    let dir = dir_with(&files);
    let bundle = load_dir(&dir).expect("data files are no resources");
    assert_eq!(bundle.file("limits.yaml"), Some(YAML));
    assert_eq!(bundle.file("list.yml"), Some("- a\n- b\n"));
    assert_eq!(bundle.scripts.len(), 1);
    assert_eq!(bundle.digest, digest_dir(&dir).unwrap());
}

#[test]
fn an_invalid_yaml_data_file_names_file_line_and_column() {
    let broken = "max: 1000\nmax: 2000\n";
    let dir = dir_with(&[("bundle.yaml", SCRIPT), ("s.rhai", "1"), ("p.yaml", broken)]);
    let (_, diagnostics) = load_dir_partly(&dir).unwrap();
    let problem = diagnostics.first().expect("a problem");
    assert_eq!(problem.code, Code::YamlDuplicateKey);
    assert_eq!(problem.file.as_deref(), Some("p.yaml"));
    assert_eq!(problem.position, Some(Position { line: 2, column: 1 }));

    let error = parse("p.yaml", broken).unwrap_err();
    assert!(error.contains("line 2 column 1"), "{error}");
    let error = parse("p.yaml", "a: [1, 2\nb: 3\n").unwrap_err();
    assert!(error.contains("line"), "{error}");
}

/// A resource without `apiVersion` is still a resource, not data.
#[test]
fn a_resource_without_api_version_stays_a_problem() {
    let missing = "kind: Script\nmetadata: {name: s}\nspec: {file: s.rhai}\n";
    let dir = dir_with(&[("bundle.yaml", missing), ("s.rhai", "1")]);
    let (bundle, diagnostics) = load_dir_partly(&dir).unwrap();
    let problem = diagnostics.first().expect("a problem");
    assert_eq!(problem.code, Code::Yaml);
    assert!(problem.message.contains("apiVersion"), "{problem}");
    assert_eq!(bundle.file("bundle.yaml"), None);
}
