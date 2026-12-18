//! Script blocks and script modules of the library: `blocks: {<name>:
//! {rhai: {file, maxExprDepth, data}}}` and `modules: {<name>: <file>}`,
//! paths relative to the library file; no `kind: Script` document needed.

use serde_json::json;

use crate::support::Solution;

const LIBRARY: &str = "library: cuc
blocks:
  x_native:
    rhai:
      file: ./runtime/native.rhai
      maxExprDepth: 200
      data:
        - {name: model, file: ./runtime/model.yaml}
        - {name: v2, file: ./runtime/v2.yaml, schema: true}
modules:
  rs: ./scripts/rs.rhai
";

const STREAM: &str = "input: {http: POST /s}
pipeline:
  processors:
    - block: x_native
      if: event.amount > 0
";

fn solution(stream: &str, more: &[(&str, &str)]) -> Solution {
    let mut files = vec![
        ("library/cuc/x/deep/blocks.yaml", LIBRARY),
        (
            "library/cuc/x/deep/runtime/native.rhai",
            "import \"rs\" as rs;\nrs::f(nodes.model)\n",
        ),
        ("library/cuc/x/deep/runtime/model.yaml", "factor: 3\n"),
        (
            "library/cuc/x/deep/runtime/v2.yaml",
            "fields: [{name: A, type: number}]\n",
        ),
        ("library/cuc/x/deep/scripts/rs.rhai", "fn f(m) { m }\n"),
        ("streams/s.yaml", stream),
    ];
    files.extend_from_slice(more);
    Solution::new(&files)
}

#[test]
fn a_script_block_of_the_library_compiles_to_the_kind_script_pair() {
    let solution = solution(STREAM, &[]);
    let steps = solution.steps("s");
    assert_eq!(
        steps[0],
        json!({"rhai": {"name": "x_native", "scriptRef": "decyra-run-x_native", "if": "(event.amount > 0)", "authoredAt": "streams/s.yaml:4:7 s"}})
    );
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    assert_eq!(
        compiled.files["decyra-compiled/library-blocks/x_native.rhai"],
        "run_block(\"x_native\", event)\n"
    );
    let blocks = &compiled.files["decyra-compiled/library-blocks.yaml"];
    let deep = "library/cuc/x/deep/runtime";
    assert!(
        blocks.contains(&format!(
            "    x_native: {{\"rhai\":{{\"data\":[{{\"name\":\"model\",\"file\":\"{deep}/model.yaml\"}},{{\"name\":\"v2\",\"file\":\"{deep}/v2.yaml\",\"schema\":true}}],\"scriptRef\":\"decyra-unit-x_native\"}}}}"
        )),
        "{blocks}"
    );
    assert!(
        blocks.contains(&format!(
            "metadata: {{name: \"decyra-unit-x_native\"}}\nspec: {{\"file\":\"{deep}/native.rhai\",\"maxExprDepth\":200}}"
        )),
        "{blocks}"
    );
    let scripts = &compiled.files["decyra-compiled/scripts.yaml"];
    assert!(
        scripts.contains(
            "metadata: {name: \"rs\"}\nspec: {\"file\":\"library/cuc/x/deep/scripts/rs.rhai\"}"
        ),
        "{scripts}"
    );
    assert!(compiled.warnings.is_empty(), "{:?}", compiled.warnings);
}

#[test]
fn a_call_may_not_set_what_the_library_fixes() {
    let stream = "input: {http: POST /s}
pipeline:
  processors:
    - block: x_native
      data: []
";
    assert_eq!(
        solution(stream, &[]).problems(),
        [
            "streams/s.yaml:4 authoring block 'x_native': `data` of a script block is set in the library, not in the call"
        ]
    );
}

#[test]
fn a_module_name_taken_elsewhere_is_a_problem_at_both_places() {
    let script = "apiVersion: decyra.io/v1alpha1
kind: Script
metadata:
  name: rs
spec: {file: scripts/rs.rhai}
";
    let other = "library: more\nmodules:\n  rs: ./rs.rhai\n";
    let solution = solution(
        STREAM,
        &[
            ("scripts.yaml", script),
            ("scripts/rs.rhai", "()\n"),
            ("library/more.yaml", other),
            ("library/rs.rhai", "()\n"),
        ],
    );
    let problems = solution.problems();
    assert_eq!(
        problems,
        [
            "library/more.yaml:3 duplicate script module 'rs' is also defined in library/cuc/x/deep/blocks.yaml:11",
            "library/cuc/x/deep/blocks.yaml:11 duplicate script module 'rs' is also defined in library/more.yaml:3",
            "library/cuc/x/deep/blocks.yaml:11 duplicate script module 'rs' is also defined in scripts.yaml:4",
            "scripts.yaml:4 duplicate script module 'rs' is also defined in library/cuc/x/deep/blocks.yaml:11",
        ]
    );
}

#[test]
fn a_script_block_needs_its_file() {
    let library = "library: x\nblocks:\n  gone: {rhai: {file: ./nope.rhai, maxExprDepth: 999}}\n";
    let solution = Solution::new(&[("library/x.yaml", library)]);
    assert_eq!(
        solution.problems(),
        [
            "library/x.yaml:3 authoring block 'gone': script 'library/nope.rhai' is not in the solution"
        ]
    );
}
