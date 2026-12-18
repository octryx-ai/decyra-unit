//! Changes to the inputs of a rule set: a new input with its range or
//! classes and its terms, an input taken out. An input is written where the
//! rule set writes its inputs: its `inputs` map, or the last file its
//! `inputs: {include: …}` names.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::shape::form;
use super::terms::rules_asking;
use super::{beside, find, number, written};

/// The edits for `kind` (`input.add`, `input.remove`) on the rule set with
/// the model view `view`, whose model file is `model`.
pub(super) fn edit(
    root: &Path,
    view: &Value,
    model: &str,
    kind: &str,
    op: &Value,
) -> Result<Value, String> {
    let key = if kind == "input.add" { "name" } else { "input" };
    let name = (op[key].as_str().filter(|n| !n.trim().is_empty()))
        .ok_or_else(|| format!("the change needs `{key}`"))?;
    let edit = if kind == "input.add" {
        if find(view, "inputs", name).is_some() {
            return Err(format!("the rule set already has an input '{name}'"));
        }
        let value = Value::Object(input(op, name)?);
        // The input and its terms stand line by line, as the input files write them.
        let (file, path) = match parts(root, model).last() {
            Some(part) => (part.clone(), json!([])),
            None => (model.to_owned(), json!(["inputs"])),
        };
        json!({"file": file, "action": "set", "path": path, "key": name, "value": value,
               "block": [[], ["terms"]]})
    } else {
        let found = find(view, "inputs", name)
            .ok_or_else(|| format!("the rule set has no input '{name}'"))?;
        let place = found
            .get("place")
            .ok_or("the input has no place in a file")?;
        let asked = rules_asking(view, name, None);
        if asked > 0 {
            return Err(format!(
                "{asked} rules ask about '{name}'; change or remove them first"
            ));
        }
        json!({"file": place["file"], "action": "remove", "path": place["path"]})
    };
    Ok(json!({"edits": [edit], "words": {"what": kind, "input": name}}))
}

/// The files `inputs: {include: …}` of the model names (relative to the unit).
fn parts(root: &Path, model: &str) -> Vec<String> {
    let raw = written(root, &json!({"file": model, "path": ["inputs"]})).unwrap_or(Value::Null);
    let names: Vec<&str> = match raw.get("include") {
        Some(Value::String(one)) => vec![one.as_str()],
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    names.into_iter().map(|part| beside(model, part)).collect()
}

/// The input as it is written: what it reads when that is another name,
/// its classes (with what an unknown class counts as) or its range, and its
/// terms.
fn input(op: &Value, name: &str) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    if let Some(reads) = op["reads"].as_str().filter(|r| *r != name && !r.is_empty()) {
        out.insert("field".into(), json!(reads));
    }
    if let Some(classes) = op["categories"].as_array().filter(|c| !c.is_empty()) {
        out.insert("categories".into(), json!(classes));
        if !op["unknown"].is_null() {
            out.insert("unknown".into(), json!({"default": op["unknown"]}));
        }
    } else {
        let ends: Vec<f64> = (op["range"].as_array().into_iter().flatten())
            .filter_map(Value::as_f64)
            .collect();
        let [lo, hi] = ends[..] else {
            return Err("an input has a range [lowest, highest] or a list of classes".into());
        };
        if lo >= hi {
            return Err("the range's lowest value is below its highest".into());
        }
        out.insert("range".into(), json!([number(lo), number(hi)]));
    }
    let mut terms = Map::new();
    for term in op["terms"].as_array().into_iter().flatten() {
        let term_name =
            (term["name"].as_str().filter(|n| !n.is_empty())).ok_or("every term has a name")?;
        terms.insert(term_name.to_owned(), form(&term["shape"])?);
    }
    if !terms.is_empty() {
        out.insert("terms".into(), Value::Object(terms));
    }
    Ok(out)
}
