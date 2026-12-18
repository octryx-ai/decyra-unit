//! `defaults.byFunction` of a matrix filter: how a result of a function is
//! stored when its output says nothing; the output's own settings win,
//! `defaults.output` comes after; an int bounded sum takes its bounds.

use decyra_models::matrix_filter::resolve;
use serde_json::{Value, json};

fn outputs(model: &Value) -> Vec<Value> {
    let resolved = resolve(model).unwrap();
    resolved["filters"][0]["outputs"]
        .as_array()
        .unwrap()
        .clone()
}

#[test]
fn a_result_is_stored_as_its_function_says() {
    let model = json!({
        "defaults": {
            "output": {"default": 0},
            "byFunction": {
                "COUNT": {"type": "int", "clamp": [0, 255]},
                "MIN": {"type": "int", "clamp": [0, 4_294_967_295_u64]},
                "BOUNDED_SUM": {"type": "int"}
            }
        },
        "lists": [{"name": "H", "columns": ["ts", "amount"]}],
        "H": [{"outputs": {
            "n": "COUNT()",
            "wide": {"is": "COUNT()", "clamp": [0, 65535]},
            "first": "MIN(ts)",
            "spent": "BOUNDED_SUM(amount, 0, 1000)",
            "avg": "MEAN(amount)",
            "ratio": {"is": "COUNT()", "type": "float"}
        }}]
    });
    let by_name = |name: &str| {
        outputs(&model)
            .into_iter()
            .find(|o| o["name"] == name)
            .unwrap()
    };
    assert_eq!(
        (&by_name("n")["type"], &by_name("n")["clamp"]),
        (&json!("int"), &json!([0, 255]))
    );
    // An output that says how it is stored keeps its own way, nothing of its function's.
    assert_eq!(by_name("wide")["clamp"], json!([0, 65535]));
    assert_eq!(by_name("wide").get("type"), None);
    let ratio = by_name("ratio");
    assert_eq!(
        (&ratio["type"], ratio.get("clamp")),
        (&json!("float"), None)
    );
    assert_eq!(by_name("first")["clamp"], json!([0, 4_294_967_295_u64]));
    // An int bounded sum without clamp: its own bounds.
    assert_eq!(by_name("spent")["clamp"], json!([0.0, 1000.0]));
    // A function without an entry: only `defaults.output`.
    let avg = by_name("avg");
    assert_eq!((avg.get("type"), &avg["default"]), (None, &json!(0)));
}

#[test]
fn an_unknown_function_is_refused() {
    let wrong = json!({"defaults": {"byFunction": {"AVERAGE": {"type": "float"}}}, "filters": []});
    assert!(
        resolve(&wrong)
            .unwrap_err()
            .contains("no output function AVERAGE")
    );
}
