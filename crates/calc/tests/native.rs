//! The same cases run with the native engine alone and against the compatibility engine.
use decyra_calc::native::{Limits, Program};
use serde_json::{Map, Value, json};

fn check(step: &Value, event: &Value, expected: &Value) {
    let nodes = Map::from_iter([("prior".into(), json!({"rate":3}))]);
    let program = Program::compile(step).unwrap();
    let actual = program.run(event, &nodes, 123).unwrap();
    assert_eq!(&actual, expected, "{step}");
}

#[test]
fn scoped_types_and_early_exit() {
    let step = json!({"set":[
        {"x":"100"},
        {"scope":{"name":"part","types":{"int":["x"]},"set":[
            {"x":"event.n"},{"result":"x+1"},{"exitIf":"event.skip"},{"result":"result+5"}
        ]}},
        {"if":"result > 5","then":[{"label":"\"high\""}],"else":[{"label":"\"low\""}]},
        {"stopIf":"event.skip"},{"last":"TRUE"}
    ]});
    check(
        &step,
        &json!({"n":2.9,"skip":true}),
        &json!({"x":100,"result":3.0,"label":"low"}),
    );
    check(
        &step,
        &json!({"n":2.9,"skip":false}),
        &json!({"x":100,"result":8.0,"label":"high","last":true}),
    );
}

#[test]
fn catalog_bindings_and_dependencies() {
    let step = json!({"bind":{"source":"prior"},"availableTypes":{"int":["count","unused"]},
        "set":{"answer":"count * source.rate","count":"event.n","time":"NOW()","other":"nodes.source.rate"},
        "local":["count"]});
    check(
        &step,
        &json!({"n":2.7}),
        &json!({"answer":6.0,"time":123,"other":3}),
    );
}

#[test]
fn short_circuit_and_blank() {
    let step = json!({"keepBlank":true,"set":[
        {"a":"IF(AND(FALSE,1/0=2),3,4)"},{"b":"OR(TRUE,1/0=2)"},
        {"c":"if not isblank(event.x) then event.x else blank()"},
        {"d":"\"v\" & TRUE & 2"},{"e":"-2 ^ 2 + 3 * 4"}
    ]});
    check(
        &step,
        &json!({}),
        &json!({"a":4,"b":true,"c":null,"d":"vTRUE2","e":16}),
    );
}

#[test]
fn repeated_writes_and_defaults() {
    let step = json!({"types":{"counts":{"type":"int","names":["x","y"],"default":2,"round":"halfEven","max":5}},
        "set":[{"x":"x + 0.5"},{"x":"x + 1.5"},{"y":"x*2"},{"blank":"BLANK()"}]});
    check(&step, &json!({}), &json!({"x":4.0,"y":5.0}));
}

#[test]
fn arithmetic_modes() {
    check(
        &json!({"formula":"event.n / 0","divideByZero":"zero"}),
        &json!({"n":1}),
        &json!(0.0),
    );
    check(
        &json!({"formula":"event.n + 1","numbers":"nan"}),
        &json!({}),
        &Value::Null,
    );
    check(
        &json!({"formula":"IF(event.flag, event.n * 2, 0)","compare":"loose"}),
        &json!({"flag":"yes","n":"3"}),
        &json!(6.0),
    );
    check(
        &json!("9223372036854775807 + 1"),
        &json!({}),
        &json!(9_223_372_036_854_775_808.0),
    );
}

#[test]
fn errors_have_locations_and_do_not_leak_state() {
    let p = Program::compile(&json!({"set":[{"a":"event.x"},{"b":"10/a"}]})).unwrap();
    let run = |x| p.run(&json!({"x":x}), &Map::new(), 0);
    assert!(run(0).unwrap_err().contains("entry 2, column 3"));
    assert_eq!(run(2).unwrap(), json!({"a":2,"b":5.0}));
    assert!(p.run(&json!({}), &Map::new(), 0).is_err());
}

#[test]
fn compilation_rejects_invalid_or_unimplemented_programs() {
    for step in [
        json!("IF(TRUE,1,NOT_IMPLEMENTED(2))"),
        json!("IF(1,2)"),
        json!("IF(TRUE, 1, FALSE + 1)"),
        json!({"types":{"text":["x"]},"set":[{"stopIf":"x"}]}),
        json!({"set":{"x":"y","y":"x"}}),
        json!({"set":[{"event":"1"}]}),
        json!({"types":{"x":{"type":"unknown"}},"set":[]}),
        json!({"set":[],"outputs":["missing"]}),
        json!("nodes"),
        json!({"set":[],"formula":"3"}),
        json!({"formula":"1","maxExprDepth":1}),
    ] {
        assert!(Program::compile(&step).is_err(), "{step}");
    }
}

#[test]
fn budgets_are_per_run() {
    let p = Program::compile(&json!("\"ab\" & \"cd\"")).unwrap();
    let run = |limits| p.run_with(&Value::Null, &Map::new(), 0, limits);
    let limits = Limits {
        instructions: p.instruction_count(),
        stack: 2,
        text_bytes: 4,
    };
    assert!(run(Limits { stack: 1, ..limits }).is_err());
    assert!(
        run(Limits {
            instructions: 2,
            ..limits
        })
        .is_err()
    );
    assert!(
        run(Limits {
            text_bytes: 3,
            ..limits
        })
        .is_err()
    );
    assert_eq!(run(limits).unwrap(), json!("abcd"));
}

#[test]
fn matrix_writes_use_the_declared_schema() {
    let step = json!({
        "types":{"rows":{"type":"matrix","spec":{"maxRows":2,"round":"halfEven","columns":[
            {"name":"n","type":"int","min":0,"max":10},
            {"name":"label","type":"text","default":"empty"}
        ]}}},
        "set":[{"rows":"event.rows"}]
    });
    let input = json!({"rows":[[2.5,"A"],{"n":12},[3,"B"]]});
    check(&step, &input, &json!({"rows":[[2,"A"],[10,"empty"]]}));
}

#[test]
fn one_program_can_run_concurrently() {
    let program =
        Program::compile(&json!({"types":{"int":["x"]},"set":[{"x":"x + event.amount"}]})).unwrap();
    std::thread::scope(|scope| {
        for amount in 1..=8 {
            let program = &program;
            scope.spawn(move || {
                let actual = program
                    .run(&json!({"amount":amount}), &Map::new(), 0)
                    .unwrap();
                assert_eq!(actual, json!({"x":f64::from(amount)}));
            });
        }
    });
}

#[test]
fn repeated_inputs_are_local_to_the_run_and_keep_their_source() {
    let step = json!(
        "LIST(event.a, nodes.prior.a, event.a, event.b, event.c, event.d, event.e, event.f, event.g, event.h, event.i, event.a, nodes.prior.a)"
    );
    let program = Program::compile(&step).unwrap();
    let nodes = Map::from_iter([("prior".into(), json!({"a":[42]}))]);
    let mut event = json!({"b":[], "c":{}, "d":[], "e":{}, "f":[], "g":{}, "h":[], "i":{}});
    for a in [json!({"id":1}), json!([2]), Value::Null] {
        event["a"] = a.clone();
        assert_eq!(
            program.run(&event, &nodes, 0).unwrap(),
            json!([a, [42], a, [], {}, [], {}, [], {}, [], {}, a, [42]])
        );
    }
}

#[test]
fn prepared_values_match_json_and_observe_deadlines() {
    use decyra_values::{DecyraValue as V, native::Record};
    let step = json!("LIST(event.amount, nodes.prior.id, nodes.prior.missing, NOW())");
    let program = Program::compile(&step).unwrap();
    assert!(program.reads_event());
    assert!(!Program::compile(&json!("1+1")).unwrap().reads_event());
    let event = json!({"amount": 4.5});
    let prior = json!({"id":42});
    let mut inputs = Record::default();
    inputs.set("prior", V::from(&prior));
    let nodes = Map::from_iter([("prior".into(), prior)]);
    let run = |deadline| {
        program.run_values(
            &V::from(&event),
            &inputs,
            V::from(&json!({"now": 123})),
            Limits::default(),
            deadline,
        )
    };
    assert_eq!(run(None), program.run(&event, &nodes, 123));
    assert!(run(None).is_ok());
    assert!(
        run(Some(std::time::Instant::now()))
            .unwrap_err()
            .contains("deadline")
    );
}
