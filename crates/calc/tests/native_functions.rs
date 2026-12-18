use decyra_calc::native::{Blocks, Limits, Program};
use decyra_values::DecyraValue as V;
use serde_json::{Map, Value, json};
use std::sync::Arc;

fn run(formula: &str) -> Result<Value, String> {
    Program::compile(&json!(formula))?.run(&json!({}), &Map::new(), 0)
}

#[test]
fn block_calls_require_a_registered_literal_name() {
    let mut blocks = Blocks::new();
    blocks.insert("echo".into(), Arc::new(|value: &V| Ok(value.clone())));
    let compile = |s: &str| {
        Program::compile_with_blocks(&json!(s), &|_| Err("unexpected file".into()), &blocks)
    };
    let program = compile(r#"BLOCK("echo", 42)"#).unwrap();
    drop(blocks);
    assert_eq!(
        program.run(&Value::Null, &Map::new(), 0).unwrap(),
        json!(42)
    );
    assert!(Program::compile(&json!(r#"BLOCK("echo", 42)"#)).is_err());
}

#[test]
fn lexical_shadowing_and_nested_lambdas() {
    let expr = "LET(x, 4, x, x + 1, LIST(MAP(LIST(1,2),LAMBDA(y,MAP(LIST(3,4),LAMBDA(x,x+y)))),x))";
    assert_eq!(run(expr).unwrap(), json!([[[4, 5], [5, 6]], 5]));
    assert_eq!(
        run("SCAN(0,SEQUENCE(8),LAMBDA(a,x,a+x),LAMBDA(a,a>=6))").unwrap(),
        json!([1, 3, 6])
    );
    assert_eq!(run("REDUCE(7,BLANK(),LAMBDA(a,x,a+x))").unwrap(), json!(7));
}

#[test]
fn errors_unwind_scopes_but_cannot_hide_limits() {
    assert_eq!(
        run("1+IFERROR(LET(x,5,MAP(LIST(2,0),LAMBDA(y,x/y))),8)").unwrap(),
        json!(9)
    );
    assert_eq!(
        run(r#"IFERROR(ERROR("text limit exceeded"),5)"#).unwrap(),
        json!(5)
    );
    assert_eq!(
        run("IFERROR(SWITCH(9,4,1),IFS(TRUE,3,1/0))").unwrap(),
        json!(3)
    );
    assert!(run("IFERROR(SEQUENCE(1000001),0)").is_err());
    let p = Program::compile(&json!("IFERROR(REDUCE(0,SEQUENCE(100),LAMBDA(a,x,a+x)),0)")).unwrap();
    let limits = Limits {
        instructions: 20,
        ..Limits::default()
    };
    assert!(
        p.run_with(&Value::Null, &Map::new(), 0, limits)
            .unwrap_err()
            .contains("instruction limit")
    );
}

#[test]
fn matrix_order_defaults_and_updates() {
    let step = json!({"types":{"m":{"type":"matrix","spec":{"insert":"ascending","ties":"newLast","maxRows":3,
        "columns":[{"name":"k","type":"int","default":7},{"name":"v","type":"text"}]}}},
        "set":[{"m":"event.rows"},{"m":"INSERT_RECORD(m,\"k\",LIST(2,\"new\"))"},
        {"v":"VALUE(m,\"k\",0)"},{"names":"COLUMN_VALUES(m,\"v\")"}],"local":["m"]});
    let p = Program::compile(&step).unwrap();
    assert_eq!(
        p.run(&json!({"rows":[[1,"a"],[2,"old"],[3,"b"]]}), &Map::new(), 0)
            .unwrap(),
        json!({"v":7.0,"names":["a","old","new"]})
    );
}

#[test]
fn unicode_rounding_and_time() {
    assert_eq!(
        run(r#"SUBSTITUTE(TRIM("  a b c "), " ", "")"#).unwrap(),
        json!("abc")
    );
    assert_eq!(run(r#"POSITION("ä🙂b","b")"#).unwrap(), json!(3));
    assert_eq!(
        run("LIST(ROUND(2.675,2),ROUND_EVEN(2.5),MOD(-5,3))").unwrap(),
        json!([2.68, 2.0, 1])
    );
    assert_eq!(
        run(r#"PARSE_DATE("1970-01-01T02:00:00+02:00","iso")"#).unwrap(),
        json!(0)
    );
}

#[test]
fn json_keys_follow_computed_and_explicit_order() {
    let formula = r#"LET(r, RECORD("b", 1, "a", 2), LIST(TO_JSON(r), TO_JSON(r,LIST("b","a"))))"#;
    assert_eq!(
        run(formula).unwrap(),
        json!([r#"{"a":2,"b":1}"#, r#"{"b":1,"a":2}"#])
    );
}

#[test]
fn loops_preserve_typed_writes_before_the_next_pass() {
    let step = json!({"types":{"score":{"type":"int","default":2,"max":6}},
        "set":[{"loop":{"times":"5","index":"i","set":[
            {"score":"score + 1.8"},{"stop":"i == 3"}
        ]}}],"outputs":["score"]});
    let native = Program::compile(&step)
        .unwrap()
        .run(&json!({}), &Map::new(), 0)
        .unwrap();
    assert_eq!(native, json!({"score":5.0}));
}
