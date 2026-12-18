//! `{include: table.csv}`: a spreadsheet table as a list of records, one per
//! row, cells as text; a malformed table is a problem at the include.

use serde_json::json;

use crate::support::Solution;

const RESOURCE: &str = "library: lookups
processor_resources:
  - label: mcc
    version: 1
    processors:
      - classify:
          name: groups
          from: event
          model:
            classifiers:
              - {name: group, field: mcc, numericRanges: true, entries: {include: tables/mcc.csv}}
";

const STREAM: &str = "input: {http: POST /s}\npipeline:\n  processors:\n    - resource: mcc\n";

fn solution(table: &str) -> Solution {
    Solution::new(&[
        ("library/lookups/resource.yaml", RESOURCE),
        ("library/lookups/tables/mcc.csv", table),
        ("streams/s.yaml", STREAM),
    ])
}

#[test]
fn a_csv_table_is_a_list_of_records() {
    let table = "values,to\n0742,veterinary\n3000-3299,\"airlines, all\"\n\"\",unknown\n";
    let steps = solution(table).steps("s");
    assert_eq!(
        steps[0]["classify"]["model"]["classifiers"][0]["entries"],
        json!([
            {"values": "0742", "to": "veterinary"},
            {"values": "3000-3299", "to": "airlines, all"},
            {"values": "", "to": "unknown"}
        ])
    );
}

#[test]
fn a_row_with_other_cells_than_the_header_is_a_problem() {
    let s = solution("values,to\n0742\n");
    let problems = decyra_authoring::compile(s.path(), None).unwrap_err();
    let text: Vec<String> = problems.iter().map(|p| p.message.clone()).collect();
    assert!(
        text.iter()
            .any(|m| m.contains("include 'tables/mcc.csv': row 2: 1 cells, the header has 2")),
        "{text:?}"
    );
}
