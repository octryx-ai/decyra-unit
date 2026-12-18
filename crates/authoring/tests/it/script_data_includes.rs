//! The `data:` lists of script blocks — in a `kind: Script` of today's
//! form (paths from the bundle root) and in a script block of the library
//! — read files that split themselves with `include`, also field tables
//! (`schema: true`) whose parts are lists: the bundle ships the joined
//! value, and neither the files nor their parts count as unreferenced.

use serde_json::{Value, json};

use crate::support::Solution;

const SCRIPT: &str = "apiVersion: decyra.io/v1alpha1
kind: Script
metadata: {name: blocks}
spec:
  file: scripts/none.rhai
  blocks:
    unit:
      rhai:
        scriptRef: blocks
        data:
          - {name: v5, file: library/cuc/x/runtime/v5.yaml, schema: true}
          - {name: v10, file: library/cuc/x/runtime/v10.yaml}
";

const LIBRARY: &str = "library: cuc
blocks:
  own:
    rhai:
      file: ./runtime/own.rhai
      data: [{name: v6, file: ./runtime/v6.yaml, schema: true}]
";

const FIELDS: &str = "fields: {include: [v5/fields-1.yaml, v5/fields-2.yaml]}\n";

fn solution() -> Solution {
    Solution::new(&[
        ("scripts.yaml", SCRIPT),
        ("scripts/none.rhai", "()\n"),
        ("library/cuc/x/blocks.yaml", LIBRARY),
        ("library/cuc/x/runtime/own.rhai", "nodes.v6\n"),
        ("library/cuc/x/runtime/v5.yaml", FIELDS),
        ("library/cuc/x/runtime/v6.yaml", FIELDS),
        (
            "library/cuc/x/runtime/v5/fields-1.yaml",
            "- {name: A, type: number}\n",
        ),
        (
            "library/cuc/x/runtime/v5/fields-2.yaml",
            "- {name: B, type: integer, default: 7}\n",
        ),
        (
            "library/cuc/x/runtime/v10.yaml",
            "{include: v10/limits.yaml}\n",
        ),
        (
            "library/cuc/x/runtime/v10/limits.yaml",
            "limits: {max: 5}\n",
        ),
        (
            "streams/s.yaml",
            "input: {http: POST /s}\npipeline:\n  processors:\n    - block: own\n",
        ),
    ])
}

#[test]
fn script_block_data_files_ship_with_their_includes_expanded() {
    let solution = solution();
    let compiled =
        decyra_authoring::compile(solution.path(), None).unwrap_or_else(|p| panic!("{p:?}"));
    let fields = json!({"fields": [
        {"name": "A", "type": "number"},
        {"name": "B", "type": "integer", "default": 7}
    ]});
    for file in [
        "library/cuc/x/runtime/v5.yaml",
        "library/cuc/x/runtime/v6.yaml",
    ] {
        let value: Value = serde_json::from_str(&compiled.files[file]).unwrap();
        assert_eq!(value, fields, "{file}");
    }
    let v10: Value =
        serde_json::from_str(&compiled.files["library/cuc/x/runtime/v10.yaml"]).unwrap();
    assert_eq!(v10, json!({"limits": {"max": 5}}));
    let warned: Vec<String> = (compiled.warnings.iter())
        .map(|d| format!("{} {}", d.code, d.message))
        .collect();
    assert!(warned.is_empty(), "{warned:?}");
}

/// A generated `kind: Script` larger than the YAML parser's default budget
/// (250,000 nodes) is read whole: its `data:` files are found as well.
#[test]
fn a_large_kind_script_still_names_its_data_files() {
    let solution = solution();
    let filler = vec!["0"; 260_000].join(",");
    let large = format!("{SCRIPT}        settings: {{filler: [{filler}]}}\n");
    solution.write("scripts.yaml", &large);
    let compiled =
        decyra_authoring::compile(solution.path(), None).unwrap_or_else(|p| panic!("{p:?}"));
    let v5: Value = serde_json::from_str(&compiled.files["library/cuc/x/runtime/v5.yaml"]).unwrap();
    assert_eq!(v5["fields"][1]["name"], json!("B"));
    assert!(compiled.warnings.is_empty(), "{:?}", compiled.warnings);
}
