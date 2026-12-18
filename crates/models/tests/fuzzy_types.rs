use std::sync::Arc;

use decyra_models::block::Block;

use serde_json::{Map, Value, json};

fn model() -> Value {
    json!({
        "inputs": [{"name": "country", "categories": ["CH", "DE", "FR"], "terms": [{"name": "abroad", "not": "CH"}]}],
        "outputs": [
            {"name": "level", "defuzzify": "degrees", "terms": ["low", "high"], "scale": 1000.0,
             "rounding": "halfEven", "type": "int", "clamp": [0.0, 800.0]},
            {"name": "hits", "defuzzify": "list", "type": "float", "data": {
                "columns": [{"name": "kind", "type": "category", "categories": ["inc", "ex"]}, "label"],
                "rows": {"r1": {"kind": "inc", "label": "Rule 1"}, "r2": {"kind": "ex", "label": "Rule 2"}}}}
        ],
        "ruleBases": [{"name": "main", "rules": [
            "IF country IS abroad THEN level IS high",
            "IF country IS CH THEN level IS low",
            "IF country IS DE THEN hits IS r1"
        ]}]
    })
}

fn blocks() -> Blocks {
    blocks_of(&model())
}

fn blocks_of(model: &Value) -> Blocks {
    let settings = json!({"from": "${input}", "model": model});
    let settings: &Map<String, Value> = settings.as_object().unwrap();
    let block = Block::new("fuzzy", settings, &|p: &str| {
        Err(format!("no document '{p}'"))
    })
    .unwrap();

    {
        let mut project = Blocks::default();
        project
            .register("rules", block.ports(), Arc::new(move |v| block.evaluate(v)))
            .unwrap();
        project
    }
}

fn run(step: &Value, country: &str) -> Value {
    run_with(blocks(), step, country)
}

use decyra_calc::native::Project as Blocks;

fn run_with(blocks: Blocks, step: &Value, country: &str) -> Value {
    let program = blocks.compile(step, &|p| Err(p.to_owned())).unwrap();
    drop(blocks);
    program
        .run(&json!({"country":country}), &Map::new(), 0)
        .unwrap()
}
fn step(types: &Value) -> Value {
    let rows = json!({"listed": {"of": "hits", "columns": ["term", {"value": "degree"}, "data.kind", "data.label"]}});
    json!({"types": types, "set": [
        {"country": "event.country"},
        {"block": "rules", "spread": ["level"], "row": {"levels": "level"}, "rows": rows}
    ], "outputs": ["level_low", "level_high", "levels", "listed"]})
}

#[test]
fn shapes_take_the_model_types() {
    // DE: `abroad` (not CH, a category term) fires `high`, clamped to 800 and stored
    // as int; `r1` is listed with its typed data. The row table is whole numbers.
    let value = run(&step(&json!({})), "DE");
    assert_eq!(
        value,
        json!({"level_high": 800.0, "level_low": 0.0, "levels": [[0, 800]], "listed": [["r1", 1.0, "inc", "Rule 1"]]})
    );
    let ch = run(&step(&json!({})), "CH");
    assert_eq!(ch["level_low"], json!(800.0));
    assert_eq!(ch["listed"], json!([]));
}

#[test]
fn without_a_type_nothing_changes_and_a_declaration_wins() {
    // No `type`/`clamp` in the model: the shapes stay untyped, as before.
    let mut plain = model();
    for o in plain["outputs"].as_array_mut().unwrap() {
        o.as_object_mut()
            .unwrap()
            .retain(|k, _| k != "type" && k != "clamp");
    }
    let value = run_with(blocks_of(&plain), &step(&json!({})), "DE");
    assert_eq!(value["levels"], json!([[0.0, 1000.0]]));
    // The set's own declaration wins over the model's type.
    let columns = json!([{"name": "low", "type": "float"}, {"name": "high", "type": "float"}]);
    let own = json!({"levels": {"type": "matrix", "spec": {"columns": columns}}});
    assert_eq!(run(&step(&own), "DE")["levels"], json!([[0.0, 800.0]]));
}

#[test]
fn a_declaration_of_only_the_matrix_behaviour_takes_the_columns() {
    let behaviour =
        json!({"listed": {"type": "matrix", "spec": {"insert": "ascending", "clamp": false}}});
    let value = run(&step(&behaviour), "DE");
    assert_eq!(value["listed"], json!([["r1", 1.0, "inc", "Rule 1"]]));
}
