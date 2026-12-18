//! Problems of a solution, all at once, at the place they are written.

use crate::support::Solution;

const DATA: (&str, &str) = ("t.json", "{}");

const LIBRARY: &str = "library: demo
processor_resources:
  - label: needs
    version: 1
    reads: [missing]
    writes: [made, never]
    processors:
      - {data: {name: made, file: t.json}}
  - label: loop
    version: 1
    processors:
      - resource: loop
";

#[test]
fn resources_report_reads_writes_and_cycles() {
    let stream = "input: {http: POST /s}\npipeline:\n  processors:\n    - resource: needs\n    - resource: loop\n    - resource: none@3\n";
    let solution = Solution::new(&[
        DATA,
        ("library/demo.yaml", LIBRARY),
        ("streams/s.yaml", stream),
    ]);
    assert_eq!(
        solution.problems(),
        [
            "streams/s.yaml:4 unmet-read resource 'needs@1' reads 'missing', which no earlier processor writes",
            "library/demo.yaml:3 authoring resource 'needs@1' declares that it writes 'never', but none of its processors does",
            "library/demo.yaml:12 authoring resource 'loop@1' calls itself (through loop@1)",
            "streams/s.yaml:6 unknown-resource no resource 'none@3' in the library",
        ]
    );
}

#[test]
fn a_lane_may_not_read_a_parallel_lane() {
    let stream = "input: {http: POST /s}\npipeline:\n  processors:\n    - branch:\n        - {data: {name: a, file: t.json}}\n        - script: r.rhai\n";
    let solution = Solution::new(&[DATA, ("r.rhai", "nodes.a.x"), ("streams/s.yaml", stream)]);
    assert_eq!(
        solution.problems(),
        ["streams/s.yaml:6 lane-read 'r' reads 'a', which a parallel lane of the branch writes"]
    );
}

#[test]
fn shapes_names_and_files_are_checked() {
    let stream = "input: {http: POST /s, colour: red}\npipeline:\n  processors:\n    - script: missing.rhai\n    - {data: {name: a, file: t.json}, if: \"x\"}\n    - formula: nothing\n    - data: nothing\n";
    let feed = "input: {feed: {http: POST /f, by: kind, else: s}}\npipeline: {processors: [{data: {name: b, file: t.json}}]}\n";
    let solution = Solution::new(&[
        DATA,
        ("streams/s.yaml", stream),
        ("streams/f.yaml", feed),
        ("streams/z.yaml", "stream: s\ninput: {cron: '* * * * *'}\n"),
    ]);
    assert_eq!(
        solution.problems(),
        [
            "streams/s.yaml:1 authoring unknown key 'colour'; expected one of [http, queue, cron, feed, via, run, contract, schema, tenant_field, budget_ms, fallback, status, empty_body, server_timing, route, tenant_streams, runs, background, names, set]",
            "streams/s.yaml:5 authoring `if` beside a block goes into its settings: `- <block>: {if: …}`",
            "streams/z.yaml:1 duplicate stream 's' is already defined in streams/s.yaml",
            "streams/f.yaml:1 authoring stream 'f': a feed or an input with `runs` has no processors",
            "streams/s.yaml:4 missing-file script 'missing.rhai' is not in the solution",
            "streams/s.yaml:6 unknown-resource no formula set 'nothing' in the library (formula_sets:)",
            "streams/s.yaml:7 missing-ref data 'nothing' is not declared in server.yaml (data:)",
        ]
    );
}
