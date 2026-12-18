//! `ListUse`: at most one per bundle, each list once from a datasource of
//! lists; with one, a step may check only an assigned list.

use decyra_model::{Code, Diagnostic, load_dir_partly};

use crate::support::dir_with;

const SOURCES: &str = "\
apiVersion: decyra.io/v1alpha1
kind: Datasource
metadata: {name: authoring}
spec: {type: appcenter}
---
apiVersion: decyra.io/v1alpha1
kind: Datasource
metadata: {name: files}
spec: {type: lists, dir: lists}
---
apiVersion: decyra.io/v1alpha1
kind: Datasource
metadata: {name: store}
spec: {type: memory}
";

const PIPELINE: &str = "\
apiVersion: decyra.io/v1alpha1
kind: Pipeline
metadata: {name: check}
spec:
  steps:
    - list_match:
        name: lists
        source: files
        checks:
          card: {list: blocked_cards, value: \"${event.card}\"}
          shop: {list: allowed_merchants, value: \"${event.shop}\"}
";

fn problems(files: &[(&str, &str)]) -> Vec<Diagnostic> {
    let dir = dir_with(files);
    let (_, diagnostics) = load_dir_partly(&dir).expect("readable");
    std::fs::remove_dir_all(&dir).ok();
    diagnostics
}

fn list_use(lists: &str) -> String {
    format!(
        "apiVersion: decyra.io/v1alpha1\nkind: ListUse\nmetadata: {{name: lists}}\nspec:\n  lists:\n{lists}"
    )
}

#[test]
fn a_list_use_assigns_lists_by_source() {
    let uses = list_use(
        "    - {name: blocked_cards, source: authoring}\n    - {name: allowed_merchants, source: files}\n",
    );
    let dir = dir_with(&[
        ("sources.yaml", SOURCES),
        ("lists.yaml", &uses),
        ("check.yaml", PIPELINE),
    ]);
    let bundle = decyra_model::load_dir(&dir).expect("valid");
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(
        bundle.assigned_lists("files"),
        Some(vec!["allowed_merchants".to_owned()])
    );
    assert_eq!(bundle.assigned_lists("store"), None);
}

#[test]
fn a_list_use_is_checked_strictly() {
    let uses = list_use(
        "    - {name: blocked_cards, source: authoring}\n    - {name: blocked_cards, source: files}\n    - {name: \"a,b\", source: store}\n    - {name: other, source: nowhere}\n",
    );
    let second =
        list_use("    - {name: x, source: files}\n").replace("name: lists}", "name: more}");
    let found = problems(&[
        ("sources.yaml", SOURCES),
        ("lists.yaml", &uses),
        ("more.yaml", &second),
    ]);
    let codes: Vec<(Code, &str)> = found.iter().map(|d| (d.code, d.message.as_str())).collect();
    let has = |code: Code, text: &str| codes.iter().any(|(c, m)| *c == code && m.contains(text));
    assert!(
        has(Code::Duplicate, "only one ListUse per bundle"),
        "{found:?}"
    );
    assert!(
        has(Code::Duplicate, "list 'blocked_cards' is assigned twice"),
        "{found:?}"
    );
    assert!(has(Code::Name, "found 'a,b'"), "{found:?}");
    assert!(
        has(Code::MissingRef, "'store' has type 'memory'"),
        "{found:?}"
    );
    assert!(
        has(Code::MissingRef, "Datasource 'nowhere' does not exist"),
        "{found:?}"
    );
}

#[test]
fn a_step_checking_an_unassigned_list_is_an_error() {
    let uses = list_use("    - {name: blocked_cards, source: files}\n");
    let found = problems(&[
        ("sources.yaml", SOURCES),
        ("lists.yaml", &uses),
        ("check.yaml", PIPELINE),
    ]);
    assert_eq!(found.len(), 1, "{found:?}");
    let problem = &found[0];
    assert_eq!(problem.code.as_str(), "list-not-assigned");
    assert_eq!(problem.params["step"], "lists");
    assert_eq!(problem.params["list"], "allowed_merchants");
    assert_eq!(problem.file.as_deref(), Some("check.yaml"));
    assert_eq!(problem.position.map(|p| p.line), Some(11));
}

#[test]
fn without_a_list_use_every_list_may_be_checked() {
    let found = problems(&[("sources.yaml", SOURCES), ("check.yaml", PIPELINE)]);
    assert!(found.is_empty(), "{found:?}");
}
