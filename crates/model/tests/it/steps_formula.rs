//! A `formula` step names earlier steps in its formula (`source_event.t * 1000`,
//! no `${…}`); each is a dependency of the step, or the engine refuses the
//! step for reading a node that need not have run.

use decyra_model::load_dir;

use crate::support::dir_with;

const PIPELINE: &str = r#"apiVersion: decyra.io/v1alpha1
kind: Pipeline
metadata: {name: assess}
spec:
  steps:
    - data: {name: source_event, file: event.json}
    - data: {name: limits, file: event.json}
    - data: {name: quoted, file: event.json}
    - data: {name: round, file: event.json}
    - data: {name: unused, file: event.json}
    - formula: {name: millis, formula: 'source_event.t * 1000 + ROUND(nodes.limits.max, 0) + LEN("quoted ""round"" x") + round(1.5e3)'}
    - formula: {name: total, formula: "millis+1"}
"#;

#[test]
fn formula_steps_depend_on_the_steps_they_name() {
    let dir = dir_with(&[("pipeline.yaml", PIPELINE), ("event.json", r#"{"t": 1}"#)]);
    let bundle = load_dir(&dir).expect("bundle loads");
    let nodes = &bundle.pipelines["assess"].spec.nodes;
    // Paths and `nodes.<name>` count; text in quotes and function names do not.
    assert_eq!(nodes[5].depends_on, ["source_event", "limits"]);
    assert_eq!(nodes[6].depends_on, ["millis"]);
    // The formula is left as written.
    assert!(
        nodes[5].config["formula"]
            .as_str()
            .unwrap()
            .starts_with("source_event.t * 1000")
    );
}

/// With `bind`, a name the formulas read is the step it is bound to: that
/// step is the dependency, not the step of the written name.
#[test]
fn a_bound_name_depends_on_the_step_it_is_bound_to() {
    let pipeline = r#"apiVersion: decyra.io/v1alpha1
kind: Pipeline
metadata: {name: assess}
spec:
  steps:
    - data: {name: request_in, file: event.json}
    - data: {name: card_in, file: event.json}
    - formula: {name: card_update, bind: {request_in: card_in}, set: {a: "request_in.t", b: "request_in.t * 2"}}
"#;
    let dir = dir_with(&[("pipeline.yaml", pipeline), ("event.json", r#"{"t": 1}"#)]);
    let bundle = load_dir(&dir).expect("bundle loads");
    let nodes = &bundle.pipelines["assess"].spec.nodes;
    assert_eq!(nodes[2].depends_on, ["card_in"]);
}
