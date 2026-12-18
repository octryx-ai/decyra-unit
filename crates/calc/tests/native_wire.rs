use decyra_calc::native::{Limits, Program, Project};
use serde_json::{Map, Value, json};
use std::time::Instant;

#[test]
fn invalid_programs_fail_before_execution() {
    let source = Program::compile(&json!("IF(TRUE, 1, 2)")).unwrap();
    let mut image: Value = serde_json::from_str(&source.encode().unwrap()).unwrap();
    let project = Project::default();
    for action in [json!({"Jump":0}), json!({"Store":42}), json!("Unknown")] {
        image["code"][0][2] = action;
        assert!(project.decode(&image.to_string()).is_err());
    }
    image["version"] = json!(1);
    image["code"] = json!([]);
    assert!(project.decode(&image.to_string()).is_err());
}

#[test]
fn an_expired_deadline_aborts_a_loaded_program() {
    let source = Program::compile(&json!("1 + 2")).unwrap();
    let program = Project::default()
        .decode(&source.encode().unwrap())
        .unwrap();
    let error = program
        .run_context(
            &json!({}),
            &Map::new(),
            &json!({}),
            Limits::default(),
            Some(Instant::now()),
        )
        .unwrap_err();
    assert!(error.contains("deadline"));
    assert_eq!(program.run(&json!({}), &Map::new(), 0).unwrap(), json!(3));
}
