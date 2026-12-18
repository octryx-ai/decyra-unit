//! The short forms of classifier rows: `entries` as a map, `lookup` maps
//! (as a table key and as an entries item), a table that is only a map,
//! numbers as texts; categories of a name classifier reading a table are
//! its default first, then its classes. Both forms answer the same.

use decyra_models::block::Block;

use serde_json::{Map, Value, json};

fn long() -> Value {
    json!({
        "classifiers": [
            {"name": "risk", "field": "level", "default": "unknown", "entries": [
                {"to": "lowRisk", "values": ["L"]}, {"to": "highRisk", "values": ["H", "X"]},
                {"to": "empty", "values": []}]},
            {"name": "asn", "field": "asn", "numericRanges": true, "default": "other", "entries": [
                {"to": "unknown", "values": ["0"]}, {"to": "generic", "values": ["3303", "6730"]}]},
            {"name": "country", "field": "code", "default": "none", "entries": [
                {"to": "Afghanistan", "values": ["4"]}, {"to": "AlandIslands", "values": ["248"]},
                {"to": "Switzerland", "values": ["756"]}]}
        ]
    })
}

fn short() -> Value {
    json!({
        "tables": {
            "countries": {"lookup": {"4": "Afghanistan", "248": "AlandIslands"}},
            "levels": {"lowRisk": "L", "highRisk": ["H", "X"], "empty": []}
        },
        "classifiers": [
            {"name": "risk", "field": "level", "default": "unknown", "table": "levels"},
            {"name": "asn", "field": "asn", "numericRanges": true, "default": "other",
             "entries": {"unknown": 0, "generic": [3303, 6730]}},
            {"name": "country", "field": "code", "default": "none",
             "entries": [{"lookup": {"4": "Afghanistan", "248": "AlandIslands"}}, {"to": "Switzerland", "values": ["756"]}]}
        ]
    })
}

fn block(model: &Value) -> Block {
    let settings = json!({"from": "${input}", "model": model});
    let settings: &Map<String, Value> = settings.as_object().unwrap();
    Block::new("classify", settings, &|p: &str| {
        Err(format!("no document '{p}'"))
    })
    .unwrap()
}

fn call(b: &Block, input: &Value) -> Value {
    {
        b.evaluate(&decyra_values::DecyraValue::from(input))
            .unwrap()
            .to_json()
    }
}

#[test]
fn both_forms_answer_the_same() {
    let (long, short) = (block(&long()), block(&short()));
    for level in ["L", "H", "X", "", "Q"] {
        for (asn, code) in [("0", "4"), ("3303", "248"), ("6730", "756"), ("1", "999")] {
            let input = json!({"level": level, "asn": asn, "code": code});
            assert_eq!(call(&long, &input), call(&short, &input), "{input}");
        }
    }
    assert_eq!(
        call(&short, &json!({"level": "H", "asn": "3303", "code": "248"})),
        json!({"risk": "highRisk", "asn": "generic", "country": "AlandIslands"})
    );
}

#[test]
fn a_name_classifier_reading_a_table_derives_its_categories() {
    let ports = block(&short()).ports().unwrap();
    assert_eq!(
        ports.types["risk"]["categories"],
        json!(["unknown", "lowRisk", "highRisk", "empty"])
    );
    let mut written = short();
    written["classifiers"][0]["categories"] = json!(["highRisk", "lowRisk", "empty", "unknown"]);
    assert_eq!(
        block(&written).ports().unwrap().types["risk"]["categories"][0],
        json!("highRisk")
    );
}
