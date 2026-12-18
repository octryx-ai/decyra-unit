use decyra_calc::native::{Limits, Project};
use serde_json::{Map, Value, json};
use std::sync::Arc;

fn library() -> Value {
    json!({"library":"shop","version":"1","functions":[
    {"name":"FACTOR","description":"Factor","examples":[{"formula":"FACTOR()","result":2}],"formula":"2"},
    {"name":"PRICE","params":[{"name":"x"},{"name":"extra","optional":true}],
    "description":"Price","examples":[{"formula":"PRICE(3)","result":6}],
    "set":[{"x":"x * FACTOR()"},{"total":"x + IF(ISBLANK(extra),0,extra)"}],"outputs":["total"]},
    {"name":"PAIR","params":[{"name":"x"}],"description":"Pair",
    "examples":[{"formula":"PAIR(2)","result":{"gross":5,"net":4}}],
    "set":[{"gross":"PRICE(x,1)"},{"net":"PRICE(x)"}],"outputs":["gross","net"]}
    ]})
}
fn run(p: &Project, step: &Value) -> Result<Value, String> {
    p.compile(step, &|_| Err("no files".into()))?
        .run(&Value::Null, &Map::new(), 0)
}

#[test]
fn nested_sets_and_scopes() {
    let mut p = Project::default();
    p.add_library(&library()).unwrap();
    p.add_library(&json!({"unit":"local","functions":[{"name":"FACTOR","formula":"3"}]}))
        .unwrap();
    for (unit, n) in [("local", 6), ("elsewhere", 4)] {
        let step = json!({"unit":unit,"formula":"PAIR(2)"});
        assert_eq!(run(&p, &step).unwrap(), json!({"gross":n+1,"net":n}));
    }
    assert!(run(&p, &json!("PRICE()")).is_err());
    assert!(run(&p, &json!("FACTOR(1)")).is_err());
}

#[test]
fn script_rejection_is_atomic_and_cycles_fail() {
    let mut p = Project::default();
    let bad =
        json!({"functions":[{"name":"FIRST_FN","formula":"1"},{"name":"UNPORTED","rhai":"42"}]});
    assert!(p.add_library(&bad).unwrap_err().contains("UNPORTED"));
    assert!(run(&p, &json!("FIRST_FN()")).is_err());
    p.add_library(&json!({"functions":[{"name":"CYCLE","formula":"CYCLE()"}]}))
        .unwrap();
    assert!(
        run(&p, &json!("CYCLE()"))
            .unwrap_err()
            .contains("recursive")
    );
}

#[test]
fn named_parameters_reach_blocks_and_budgets_are_shared() {
    let mut p = Project::default();
    p.register("echo", None, Arc::new(|v| Ok(v.clone())))
        .unwrap();
    p.add_library(
        &json!({"functions":[{"name":"WRAP","params":[{"name":"key"}],"block":"echo"},
{"name":"PLUS","params":[{"name":"x"}],"formula":"x+1"}]}),
    )
    .unwrap();
    assert_eq!(run(&p, &json!("WRAP(PLUS(1))")).unwrap(), json!({"key":2}));
    let step = p
        .compile(&json!("IFERROR(PLUS(1),0)"), &|_| Err("no files".into()))
        .unwrap();
    let limits = Limits {
        instructions: 5,
        ..Limits::default()
    };
    assert!(
        step.run_with(&Value::Null, &Map::new(), 0, limits)
            .unwrap_err()
            .contains("instruction limit")
    );
}

#[test]
fn wide_model_input_uses_bounded_stack() {
    let fields = (0..500)
        .rev()
        .map(|i| format!(r#""key{i}",{i}"#))
        .collect::<Vec<_>>()
        .join(",");
    let formula = format!("RECORD({fields})");
    let step = Project::default()
        .compile(&json!(formula), &|_| Err("no files".into()))
        .unwrap();
    let value = step
        .run_with(
            &Value::Null,
            &Map::new(),
            0,
            Limits {
                stack: 2,
                ..Limits::default()
            },
        )
        .unwrap();
    assert_eq!(value.as_object().unwrap().len(), 500);
    assert_eq!(value["key485"], 485);
}

#[test]
fn caller_mode_and_failure_boundaries() {
    let mut p = Project::default();
    p.add_library(&json!({"functions":[
        {"name":"RATIO","params":[{"name":"x"}],"callerMode":true,"formula":"1/x"},
        {"name":"STRICT_RATIO","params":[{"name":"x"}],"formula":"1/x"}
    ]}))
    .unwrap();
    let step = json!({"divideByZero":"zero","formula":"LIST(RATIO(0),IFERROR(STRICT_RATIO(0),7))"});
    assert_eq!(run(&p, &step).unwrap(), json!([0.0, 7]));
    assert!(run(&p, &json!("RATIO(0)")).is_err());
}

#[test]
fn cached_functions_still_respect_call_depth() {
    let mut p = Project::default();
    let defs: Vec<_> = (0..21)
        .map(|i| {
            let body = if i == 0 {
                "1".to_owned()
            } else {
                format!("DEP{}()", i - 1)
            };
            json!({"name":format!("DEP{i}"),"formula":body})
        })
        .collect();
    p.add_library(&json!({"functions":defs})).unwrap();
    let calls = (0..21)
        .map(|i| format!("DEP{i}()"))
        .collect::<Vec<_>>()
        .join(",");
    let step = json!(format!("IFERROR(LIST({calls}),1)"));
    assert!(run(&p, &step).unwrap_err().contains("library depth"));
}
