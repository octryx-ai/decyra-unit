//! `resource: {use, prefix, bind}`: one library resource used twice in a
//! stream, its steps renamed by the prefix and its reads bound; formula
//! texts stay, their steps' `bind` takes the new names; problems for binds
//! nothing reads, names that clash and scripts that name renamed steps.

use serde_json::json;

use crate::support::Solution;

const LIBRARY: &str = "library: r
processor_resources:
  - label: pad
    version: 1
    reads: [entity_in]
    processors:
      - formula: {name: codes, formula: \"entity_in.code & nodes.entity_in.code\"}
      - formula: total
      - map: {name: padded, from: entity_in, set: {CODE: \"${codes}\"}, drop: [codes]}
      - if: \"padded.CODE != ()\"
        then:
          - map: {name: done, from: padded, merge: [total]}
formula_sets:
  total: {set: {t: \"codes & entity_in.x\"}}
";

fn stream(uses: &str) -> String {
    format!(
        "input: {{http: POST /s}}
pipeline:
  processors:
    - formula: {{name: card_in, formula: \"event.card\"}}
    - formula: {{name: wire_in, formula: \"event.wire\"}}
{uses}"
    )
}

fn solution(uses: &str) -> Solution {
    Solution::new(&[
        ("library/r.yaml", LIBRARY),
        ("streams/s.yaml", &stream(uses)),
    ])
}

const TWICE: &str = "    - resource: {use: pad@1, bind: {entity_in: card_in}}
    - resource: {use: pad, prefix: wire_, bind: {entity_in: wire_in}}
";

#[test]
fn a_prefixed_use_renames_its_steps_and_binds_its_reads() {
    let solution = solution(TWICE);
    assert_eq!(solution.problems(), Vec::<String>::new());
    let steps = solution.steps("s");
    let names: Vec<&str> = (steps.iter())
        .map(|s| {
            s.as_object().unwrap().values().next().unwrap()["name"]
                .as_str()
                .unwrap()
        })
        .collect();
    let want = ["card_in", "wire_in", "codes", "total", "padded", "done"];
    let prefixed = ["wire_codes", "wire_total", "wire_padded", "wire_done"];
    assert_eq!(names, [&want[..], &prefixed[..]].concat());
    // The formula texts stay; `bind` takes the new names.
    let codes = &steps[6]["formula"];
    assert_eq!(
        codes["formula"],
        json!("entity_in.code & nodes.entity_in.code")
    );
    assert_eq!(codes["bind"], json!({"entity_in": "wire_in"}));
    let total = &steps[7]["formula"];
    assert_eq!(
        total["bind"],
        json!({"codes": "wire_codes", "entity_in": "wire_in"})
    );
    assert_eq!(steps[3]["formula"]["bind"], json!({"entity_in": "card_in"}));
}

#[test]
fn references_in_settings_templates_and_conditions_take_the_new_names() {
    let solution = solution(TWICE);
    let steps = solution.steps("s");
    let padded = &steps[8]["map"];
    assert_eq!(
        (
            &padded["from"],
            &padded["set"],
            &padded["drop"],
            &padded["after"]
        ),
        (
            &json!("wire_in"),
            &json!({"CODE": "${wire_codes}"}),
            &json!(["codes"]),
            &json!(["wire_total"])
        )
    );
    let done = &steps[9]["map"];
    assert_eq!(
        (&done["from"], &done["merge"]),
        (&json!("wire_padded"), &json!(["wire_total"]))
    );
    assert!(
        done["if"].as_str().unwrap().contains("wire_padded"),
        "{done}"
    );
    let model = decyra_authoring::stream_model(solution.path(), "s")
        .unwrap()
        .unwrap();
    let node = &model["processors"][3];
    assert_eq!(
        (&node["prefix"], &node["bind"]),
        (&json!("wire_"), &json!({"entity_in": "wire_in"}))
    );
}

#[test]
fn wrong_uses_are_problems_at_the_call() {
    for (uses, want) in [
        (
            "    - resource: {use: pad, prefix: x_, bind: {entity_in: card_in, other: wire_in}}\n",
            "streams/s.yaml:6 authoring bind 'other': resource 'pad@1' reads no step 'other'",
        ),
        (
            "    - resource: {use: pad, prefix: x_, bind: {entity_in: card_in, codes: wire_in}}\n",
            "streams/s.yaml:6 authoring bind 'codes': resource 'pad@1' writes 'codes' itself",
        ),
        (
            "    - formula: {name: wire_codes, formula: \"1\"}\n    - resource: {use: pad, prefix: wire_, bind: {entity_in: card_in}}\n",
            "streams/s.yaml:7 authoring prefix: step 'wire_codes' exists already",
        ),
        (
            "    - resource: {use: pad, prefix: Wire}\n",
            "streams/s.yaml:6 authoring prefix: expected the start of a step name (a-z, then a-z, 0-9, _)",
        ),
        (
            "    - resource: {use: pad, prefix: x_, bind: {entity_in: 7}}\n",
            "streams/s.yaml:6 authoring bind: expected step names, `{read: instead}`",
        ),
        (
            "    - resource: {prefix: x_}\n",
            "streams/s.yaml:6 authoring resource: expected `use: label` beside `prefix` and `bind`",
        ),
    ] {
        let found = solution(uses).problems();
        assert!(found.iter().any(|p| p == want), "{uses}: {found:?}");
    }
}

#[test]
fn a_script_that_names_a_renamed_step_is_a_problem() {
    let library = "library: q
processor_resources:
  - label: scripted
    version: 1
    processors:
      - script: {file: read.rhai, name: reader}
";
    let uses = "    - resource: {use: scripted, prefix: x_, bind: {entity_in: card_in}}\n";
    let solution = Solution::new(&[
        ("library/q.yaml", library),
        ("read.rhai", "nodes.entity_in"),
        ("streams/s.yaml", &stream(uses)),
    ]);
    let want = "authoring resource 'scripted@1' with prefix or bind: script step 'reader' reads 'entity_in' in its code, which the use renames";
    let found = solution.problems();
    assert!(found.iter().any(|p| p.ends_with(want)), "{found:?}");
}
