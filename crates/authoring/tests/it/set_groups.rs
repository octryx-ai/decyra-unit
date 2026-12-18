//! `if` groups and scopes of a library formula set: an error at entry N of
//! the expanded set points at the line that wrote it.

use crate::support::Solution;

#[test]
fn an_entry_inside_a_group_or_scope_is_found_by_its_number() {
    let library = "library: f
formula_sets:
  units:
    set:
      - {a: \"1\"}
      - if: a = 1
        then:
          - {b: \"2\"}
        else:
          - {c: \"3\"}
      - scope:
          name: u1
          local: [n]
          set:
            - {exitIf: \"a = 2\"}
            - {n: \"4\"}
";
    let stream = "input: {http: POST /s}\npipeline:\n  processors:\n    - formula: units\n";
    let solution = Solution::new(&[("library/f.yaml", library), ("streams/s.yaml", stream)]);
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    let at = |n: usize| {
        let message = format!("formula set, (entry {n}): x");
        let (number, src) = compiled
            .lines
            .formula_entry("s", "units", &message)
            .unwrap();
        (number, src.shown().1)
    };
    // a, if, else, b, c, alive, exitIf, n
    assert_eq!(at(1), (1, 5));
    assert_eq!(at(2), (2, 6));
    assert_eq!(at(4), (4, 8));
    assert_eq!(at(5), (5, 10));
    assert_eq!(at(7), (7, 15));
    assert_eq!(at(8), (8, 16));
}

/// `elif` cases written as `condition: [entries]` (also in flow form): an
/// error at entry N points at its line; the cases' conditions come right
/// after `if`, before `else` and the branches.
#[test]
fn an_entry_of_an_elif_case_is_found_by_its_number() {
    let library = r#"library: f
formula_sets:
  units:
    set:
      - if: mode = "A"
        then: [ind: '"A"', live: "0"]
        elif:
          - mode = "D": [ind: '"D"']
          - mode = "S":
              - ind: '"S"'
              - live: "1"
        else: [ind: '""']
"#;
    let stream = "input: {http: POST /s}\npipeline:\n  processors:\n    - formula: units\n";
    let solution = Solution::new(&[("library/f.yaml", library), ("streams/s.yaml", stream)]);
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    let at = |n: usize| {
        let message = format!("formula set, (entry {n}): x");
        let (number, src) = compiled
            .lines
            .formula_entry("s", "units", &message)
            .unwrap();
        (number, src.shown().1)
    };
    // if, elif 1, elif 2, else, then: ind live, case 1: ind, case 2: ind live, else: ind
    assert_eq!(at(1).1, 5);
    assert_eq!(at(2).1, 8);
    assert_eq!(at(3).1, 9);
    assert_eq!(at(4).1, 12);
    assert_eq!(at(5).1, 6);
    assert_eq!(at(7).1, 8);
    assert_eq!(at(8).1, 10);
    assert_eq!(at(9).1, 11);
    assert_eq!(at(10).1, 12);
}

/// A `block` entry is one written entry, whatever it expands into: an
/// error at an entry after it still points at its own line.
#[test]
fn an_entry_after_a_block_entry_is_found_by_its_number() {
    let library = "library: f
formula_sets:
  units:
    set:
      - {a: \"1\"}
      - block: groups
        with: {code: a}
      - {b: \"2\"}
blocks:
  groups: {classify: {from: '${input}', model: {classifiers: []}}}
";
    let stream = "input: {http: POST /s}\npipeline:\n  processors:\n    - formula: units\n";
    let solution = Solution::new(&[("library/f.yaml", library), ("streams/s.yaml", stream)]);
    let compiled = decyra_authoring::compile(solution.path(), None).unwrap();
    let line = |n: usize| {
        let message = format!("formula set, (entry {n}): x");
        compiled
            .lines
            .formula_entry("s", "units", &message)
            .unwrap()
            .1
            .shown()
            .1
    };
    assert_eq!((line(1), line(2), line(3)), (5, 6, 8));
}
