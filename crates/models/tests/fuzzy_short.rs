//! The short form of a fuzzy model: `inputs`, `outputs` and `terms` as
//! maps, a term as `x > n`, `not t`, a list of names or `{x: degree}`
//! points. Written both ways, a model gives the same values.

use decyra_models::block::Block;

use serde_json::{Map, Value, json};

fn long() -> Value {
    json!({
        "inputs": [
            {"name": "amount", "range": [0.0, 2000.0], "terms": [
                {"name": "above100", "points": [[85.0, 0.0], [95.0, 1.0]]},
                {"name": "gt_250", "gt": 250.0},
                {"name": "ge_100", "ge": 100.0},
                {"name": "le_50", "le": 50.0},
                {"name": "not_gt_250", "not": "gt_250"}]},
            {"name": "mcc", "categories": ["low", "high", "veryHigh"], "terms": [
                {"name": "highAll", "oneOf": ["high", "veryHigh"]},
                {"name": "notLow", "not": "low"}]}
        ],
        "outputs": [{"name": "r", "defuzzify": "degrees", "terms": ["a", "b", "c", "d"], "scale": 1000.0, "rounding": "halfEven"}],
        "ruleBases": [{"name": "main", "rules": [
            "IF amount IS above100 AND mcc IS highAll THEN r IS a",
            "IF amount IS gt_250 OR amount IS le_50 THEN r IS b",
            "IF amount IS not_gt_250 AND amount IS ge_100 THEN r IS c",
            "IF mcc IS notLow THEN r IS d"
        ]}]
    })
}

fn short() -> Value {
    json!({
        "inputs": {
            "amount": {"range": [0, 2000], "terms": {
                "above100": {"85": 0, "95": 1},
                "gt_250": "x > 250",
                "ge_100": "x >= 100",
                "le_50": "<= 50",
                "not_gt_250": "not gt_250"}},
            "mcc": {"categories": ["low", "high", "veryHigh"], "terms": {
                "highAll": ["high", "veryHigh"],
                "notLow": "not low"}}
        },
        "outputs": {"r": {"defuzzify": "degrees", "terms": {"a": null, "b": null, "c": null, "d": null},
            "scale": 1000, "rounding": "halfEven"}},
        "ruleBases": long()["ruleBases"].clone()
    })
}

fn block(model: &Value) -> Result<Block, String> {
    let settings = json!({"from": "${input}", "model": model});
    let settings: &Map<String, Value> = settings.as_object().unwrap();
    Block::new("fuzzy", settings, &|p: &str| {
        Err(format!("no document '{p}'"))
    })
}

fn call(b: &Block, amount: f64, mcc: &str) -> Value {
    {
        b.evaluate(&decyra_values::DecyraValue::from(
            &json!({"amount":amount,"mcc":mcc}),
        ))
        .unwrap()
        .to_json()
    }
}

#[test]
fn both_forms_give_the_same_values() {
    let (long, short) = (block(&long()).unwrap(), block(&short()).unwrap());
    for amount in [0.0, 50.0, 90.0, 100.0, 250.0, 251.0, 2000.0] {
        for mcc in ["low", "high", "veryHigh", "other"] {
            assert_eq!(
                call(&long, amount, mcc),
                call(&short, amount, mcc),
                "{amount} {mcc}"
            );
        }
    }
    assert_eq!(call(&short, 90.0, "high")["r"]["a"], json!(500.0));
}

#[test]
fn a_wrong_short_form_says_what_is_meant() {
    let error = |term: Value| {
        let mut m = short();
        m["inputs"]["amount"]["terms"]["bad"] = term;
        block(&m).err().unwrap_or_default()
    };
    assert!(error(json!("x ~ 3")).contains("'x ~ 3' is no comparison"));
    assert!(error(json!("x >> 3")).contains("'x >> 3': '> 3' is no number"));
    assert!(error(json!("x > big")).contains("'big' is no number"));
    assert!(error(json!({"85": "half"})).contains("the degree at 85 is no number"));
    assert!(error(json!({"tri": [0, 1, 2]})).contains("unknown field `tri`"));
}

/// YAML reads `[false, true]` as booleans: in a term list their text is the
/// name, so the rules may name them.
#[test]
fn bare_values_in_a_term_list_are_names() {
    let mut m = short();
    m["outputs"]["r"]["terms"] = json!([false, true, 3, "d"]);
    m["ruleBases"][0]["rules"] = json!([
        "IF mcc IS highAll THEN r IS true",
        "IF mcc IS notLow THEN r IS 3"
    ]);
    let b = block(&m).unwrap();
    let r = &call(&b, 90.0, "high")["r"];
    assert_eq!(
        (&r["true"], &r["3"], &r["false"]),
        (&json!(1000.0), &json!(1000.0), &json!(0.0))
    );
}

/// `ramp: [a, b]` is the points `(a, 0), (b, 1)` (falling when a > b), and
/// `points` may be a map value → degree.
#[test]
fn ramp_and_point_maps_are_points() {
    let mut forms = short();
    let terms = &mut forms["inputs"]["amount"]["terms"];
    terms["above100"] = json!({"ramp": [85, 95]});
    terms["gt_250"] = json!({"points": {"250": 0, "250.000001": 1}});
    let mut falling = long();
    falling["inputs"][0]["terms"][0] = json!({"name": "above100", "ramp": [95, 85]});
    let (long, ramps, falling) = (
        block(&long()).unwrap(),
        block(&forms).unwrap(),
        block(&falling).unwrap(),
    );
    for amount in [0.0, 85.0, 90.0, 95.0, 250.0, 251.0, 2000.0] {
        assert_eq!(
            call(&long, amount, "high"),
            call(&ramps, amount, "high"),
            "{amount}"
        );
    } // Falling: 1 up to 85, 0 from 95.
    assert_eq!(call(&falling, 0.0, "high")["r"]["a"], json!(1000.0));
    assert_eq!(call(&falling, 90.0, "high")["r"]["a"], json!(500.0));
    assert_eq!(call(&falling, 2000.0, "high")["r"]["a"], json!(0.0));
    let mut same = short();
    same["inputs"]["amount"]["terms"]["above100"] = json!({"ramp": [5, 5]});
    assert!(
        block(&same)
            .err()
            .unwrap_or_default()
            .contains("ramp needs two different values")
    );
}

/// `defaults.output`: settings every output shares; an output's own keys win.
#[test]
fn output_defaults_are_shared() {
    let mut shared = short();
    shared["defaults"] = json!({"output": {"defuzzify": "degrees", "scale": 1000, "rounding": "halfEven", "type": "int", "clamp": [0, 600]}});
    shared["outputs"] =
        json!({"r": {"terms": ["a", "b", "c", "d"], "clamp": [0, 1000]}, "s": {"terms": ["x"]}});
    shared["ruleBases"][0]["rules"] = json!([
        "IF mcc IS highAll THEN r IS a",
        "IF mcc IS highAll THEN s IS x"
    ]);
    let b = block(&shared).unwrap();
    let out = call(&b, 90.0, "high");
    // r keeps its own clamp (1000); s takes the shared one (600).
    assert_eq!(
        (&out["r"]["a"], &out["s"]["x"]),
        (&json!(1000.0), &json!(600.0))
    );
    let mut wrong = short();
    wrong["defaults"] = json!({"input": {}});
    assert!(
        block(&wrong)
            .err()
            .unwrap_or_default()
            .contains("`defaults` has `output`")
    );
}
