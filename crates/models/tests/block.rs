use std::sync::Arc;

use decyra_models::block::Block;

use serde_json::{Map, Value, json};

fn documents_text(path: &str) -> Result<String, String> {
    Err(format!("missing file '{path}'"))
}
fn documents(path: &str) -> Result<Value, String> {
    match path {
        "library/regions.json" => Ok(json!({"classifiers": [{"name": "risk", "field": "COUNTRY",
            "categories": ["low", "high"], "entries": [{"values": ["CH"], "to": "low"}], "default": "high"}]})),
        "decyra-compiled/type-catalogs/counts.json" => {
            Ok(json!({"n": {"type": "int", "min": 0, "max": 2}}))
        }
        other => Err(format!("no document '{other}'")),
    }
}

fn block(kind: &str, settings: &Value) -> Result<Block, String> {
    let settings: &Map<String, Value> = settings.as_object().unwrap();
    Block::new(kind, settings, &documents)
}

use decyra_calc::native::Project as Blocks;
fn blocks() -> Blocks {
    let fuzzy = json!({
        "inputs": [{"name": "x", "range": [0.0, 10.0], "terms": [
            {"name": "lo", "shoulderLeft": [0.0, 10.0]}, {"name": "hi", "shoulderRight": [0.0, 10.0]}]}],
        "outputs": [{"name": "y", "range": [0.0, 10.0], "resolution": 11, "defuzzify": "max", "terms": [
            {"name": "lo", "triangle": [0.0, 0.0, 10.0]}, {"name": "hi", "triangle": [0.0, 10.0, 10.0]}]}],
        "ruleBases": [{"name": "main", "rules": ["IF x IS hi THEN y IS hi"]}]
    });
    let filter = json!({"types": {"use": "counts"},
        "filters": [{"where": "kind = \"food\"", "outputs": {"n": "COUNT()"}}]});
    let regions = json!({"from": "${input}", "model": "library/regions.json#"});
    let all = [
        ("regions", block("classify", &regions)),
        (
            "history",
            block(
                "matrix_filter",
                &json!({"rows": "${input.H}", "model": filter}),
            ),
        ),
        (
            "amount",
            block("fuzzy", &json!({"from": "${input}", "model": fuzzy})),
        ),
    ];

    {
        let mut project = Blocks::default();
        for (name, b) in all {
            let model = b.unwrap();
            project
                .register(name, model.ports(), Arc::new(move |v| model.evaluate(v)))
                .unwrap();
        }
        project
    }
}

#[test]
fn native_calls_resolve_named_models() {
    let step = json!({"set": [
        {"COUNTRY": "event.COUNTRY"},
        {"block": "regions"},
        {"H": "event.H"},
        {"block": "history"},
        {"y": "GET(BLOCK(\"amount\", RECORD(\"x\", event.x)), \"y\")"}
    ], "outputs": ["risk", "n", "y"]});
    let event = json!({"COUNTRY": "CH", "x": 5.0,
        "H": [{"kind": "food"}, {"kind": "food"}, {"kind": "fuel"}, {"kind": "food"}]});

    let value = blocks()
        .compile(&step, &documents_text)
        .unwrap()
        .run(&event, &Map::new(), 0)
        .unwrap();
    // The count is clamped by the catalogue and typed int (a number, 2.0).
    assert_eq!(value, json!({"risk": "low", "n": 2.0, "y": 5.0}));
}

#[test]
fn what_needs_the_processor_is_refused() {
    let both = json!({"from": "${input}", "model": {}, "variants": ["a", "b"]});
    let variants = block("classify", &both).err();
    assert_eq!(
        variants.as_deref(),
        Some("classify: variants need the processor")
    );
    let from = block("classify", &json!({"from": "${stream.x}", "model": {}}));
    let from = from.err().unwrap();
    assert!(from.contains("`from` is `${input}`"), "{from}");
    let kind = block("sql", &json!({})).err().unwrap();
    assert!(
        kind.contains("only classify, matrix_filter and fuzzy"),
        "{kind}"
    );

    let unknown = blocks().compile(&json!({"set":[{"block":"nope"}]}), &documents_text);
    let unknown = unknown.err().unwrap();
    assert!(
        unknown.contains("block 'nope': there is no such block"),
        "{unknown}"
    );
}
