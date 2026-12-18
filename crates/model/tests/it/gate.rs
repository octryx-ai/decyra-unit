//! The strict YAML gate, positions in diagnostics, and the identity that
//! does not change with formatting.

use decyra_model::{Code, Position, load_dir, load_dir_partly};

use crate::support::dir_with;

const HEAD: &str = "apiVersion: decyra.io/v1alpha1\nkind: Script\nmetadata: {name: s}\n";

fn refused(yaml: &str) -> (Code, Option<Position>) {
    let dir = dir_with(&[("bundle.yaml", yaml), ("s.rhai", "1")]);
    let (_, diagnostics) = load_dir_partly(&dir).unwrap();
    let first = diagnostics.first().expect("a problem");
    (first.code, first.position)
}

#[test]
fn anchors_aliases_tags_merge_keys_and_directives_are_refused() {
    let cases = [
        (
            format!("{HEAD}spec: &s {{file: s.rhai}}\n"),
            Code::YamlAnchor,
        ),
        (
            format!("{HEAD}spec: {{file: !!str s.rhai}}\n"),
            Code::YamlTag,
        ),
        (
            format!("{HEAD}x: &a 1\nspec: {{file: *a}}\n"),
            Code::YamlAnchor,
        ),
        (
            format!("{HEAD}spec:\n  <<: {{file: s.rhai}}\n"),
            Code::YamlMergeKey,
        ),
        (
            format!("%YAML 1.2\n---\n{HEAD}spec: {{file: s.rhai}}\n"),
            Code::YamlDirective,
        ),
        (
            format!("{HEAD}spec: {{file: s.rhai}}\nspec: {{file: s.rhai}}\n"),
            Code::YamlDuplicateKey,
        ),
        (format!("{HEAD}spec: {{? [a]: 1}}\n"), Code::YamlKey),
    ];
    for (yaml, code) in cases {
        assert_eq!(refused(&yaml).0, code, "{yaml}");
    }
}

#[test]
fn an_alias_alone_is_refused() {
    // The anchor is refused first; an alias without one is a YAML error.
    let yaml = format!("{HEAD}spec: {{file: *a}}\n");
    let (code, _) = refused(&yaml);
    assert!(matches!(code, Code::YamlAlias | Code::Yaml), "{code}");
}

#[test]
fn a_duplicate_key_is_found_where_it_repeats() {
    let yaml = format!("{HEAD}spec:\n  file: s.rhai\n  file: t.rhai\n");
    assert_eq!(
        refused(&yaml),
        (
            Code::YamlDuplicateKey,
            Some(Position { line: 6, column: 3 })
        )
    );
}

#[test]
fn nesting_beyond_the_limit_is_refused() {
    let deep = format!("{HEAD}spec: {}{}\n", "[".repeat(70), "]".repeat(70));
    assert_eq!(refused(&deep).0, Code::YamlLimit);
}

#[test]
fn several_documents_per_file_stay_allowed() {
    let two = format!(
        "{HEAD}spec: {{file: s.rhai}}\n---\n{}",
        HEAD.replace("name: s", "name: t") + "spec: {file: s.rhai}\n"
    );
    let dir = dir_with(&[("bundle.yaml", &two), ("s.rhai", "1")]);
    assert_eq!(load_dir(&dir).unwrap().scripts.len(), 2);
}

#[test]
fn a_spec_error_points_at_its_field() {
    let yaml = format!("{HEAD}spec:\n  file: s.rhai\n  colour: red\n");
    let dir = dir_with(&[("bundle.yaml", &yaml), ("s.rhai", "1")]);
    let (_, diagnostics) = load_dir_partly(&dir).unwrap();
    let found = &diagnostics[0];
    assert_eq!(found.code, Code::Spec);
    assert_eq!(found.position, Some(Position { line: 6, column: 3 }));
    assert!(
        found.to_string().starts_with("bundle.yaml:6:3: [spec]"),
        "{found}"
    );
}

#[test]
fn identity_ignores_formatting_but_not_meaning() {
    let block = "apiVersion: decyra.io/v1alpha1\nkind: Script\nmetadata:\n  name: s\nspec:\n  file: s.rhai\n";
    let flow = "# the same, written differently\n{kind: Script, apiVersion: \"decyra.io/v1alpha1\", spec: {file: 's.rhai'}, metadata: {name: s}}\n";
    let changed = block.replace("name: s", "name: t");
    let load = |yaml: &str| load_dir(&dir_with(&[("a.yaml", yaml), ("s.rhai", "1")])).unwrap();
    let (a, b, c) = (load(block), load(flow), load(&changed));
    assert_eq!(a.identity, b.identity);
    assert_ne!(a.digest, b.digest);
    assert_ne!(a.identity, c.identity);
    // Moving a document to another file keeps the identity.
    let moved = load_dir(&dir_with(&[("other/b.yaml", block), ("s.rhai", "1")])).unwrap();
    assert_eq!(a.identity, moved.identity);
}
