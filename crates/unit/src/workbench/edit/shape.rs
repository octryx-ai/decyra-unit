//! A term's shape, asked for as `{kind, params | op + value | of}`, in the
//! short form a rule set's input files use: `{ramp: [85, 95]}`, `x > 250`,
//! `not other`, `[high, veryHigh]`, `{points: {5: 1, 30: 0.8}}`, `{direct:
//! true}`.

use serde_json::{Map, Value, json};

use super::number;

/// The written form of `shape`.
pub(super) fn form(shape: &Value) -> Result<Value, String> {
    let kind = shape["kind"].as_str().unwrap_or_default();
    Ok(match kind {
        "ramp" | "shoulderLeft" | "shoulderRight" | "gaussian" => {
            json!({kind: numbers(shape, kind, 2)?})
        }
        "triangle" => json!({kind: numbers(shape, kind, 3)?}),
        "trapezoid" => json!({kind: numbers(shape, kind, 4)?}),
        "singleton" => json!({kind: numbers(shape, kind, 1)?[0]}),
        "points" => json!({"points": points(shape)?}),
        "compare" => json!(comparison(shape)?),
        "not" => json!(format!("not {}", names(shape, kind)?[0])),
        "oneOf" => json!(names(shape, kind)?),
        "anyOf" | "allOf" => json!({kind: names(shape, kind)?}),
        "direct" => json!({"direct": true}),
        other => return Err(format!("'{other}' is no kind of term")),
    })
}

/// The `n` values of a shape, as a file writes numbers.
fn numbers(shape: &Value, kind: &str, n: usize) -> Result<Value, String> {
    let params: Vec<Value> = (shape["params"].as_array().into_iter().flatten())
        .filter_map(Value::as_f64)
        .map(number)
        .collect();
    if params.len() == n {
        Ok(Value::Array(params))
    } else {
        Err(format!("a {kind} has {n} values"))
    }
}

/// The terms or classes a shape names.
fn names<'s>(shape: &'s Value, kind: &str) -> Result<Vec<&'s str>, String> {
    let of: Vec<&str> = (shape["of"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    if of.is_empty() {
        Err(format!("`{kind}` names at least one term or class"))
    } else {
        Ok(of)
    }
}

/// `x > 250` (also `>=`, `<`, `<=`, `=`).
fn comparison(shape: &Value) -> Result<String, String> {
    let op = shape["op"]
        .as_str()
        .filter(|o| [">", ">=", "<", "<=", "="].contains(o));
    let op = op.ok_or("a comparison is >, >=, <, <= or =")?;
    let value = shape["value"]
        .as_f64()
        .ok_or("a comparison needs a number")?;
    Ok(format!("x {op} {}", number(value)))
}

/// A free curve `[[value, degree], …]` as the map `{value: degree}` the
/// files write, values rising.
fn points(shape: &Value) -> Result<Value, String> {
    let mut out = Map::new();
    let mut last = f64::NEG_INFINITY;
    for point in shape["params"].as_array().into_iter().flatten() {
        let (Some(x), Some(y)) = (point[0].as_f64(), point[1].as_f64()) else {
            return Err("a point of a curve is [value, degree]".into());
        };
        if x < last || !(0.0..=1.0).contains(&y) {
            return Err("the points of a curve have rising values and degrees from 0 to 1".into());
        }
        last = x;
        out.insert(number(x).to_string(), number(y));
    }
    if out.len() < 2 {
        return Err("a curve has at least two points".into());
    }
    Ok(Value::Object(out))
}
