//! Changes to the results of a rule set and to its rule bases: a new term
//! of a result (for a result that lists the rules that fired: a new rule
//! name with what is known of it), a term taken out, a new rule base. Each
//! is written where it stands: the result's `terms` list, the rows of its
//! `data`, the model's `ruleBases`, or a new part file beside the others.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::shape::form;
use super::{beside, deeper, find, number, written};

/// The edits for `kind` (`result.term.add`, `result.term.remove`,
/// `base.add`) on the rule set with the model view `view`, whose model file
/// is `model`.
pub(super) fn edit(
    root: &Path,
    view: &Value,
    model: &str,
    kind: &str,
    op: &Value,
) -> Result<Value, String> {
    if kind == "base.add" {
        return add_base(root, view, model, op);
    }
    let name = op["output"].as_str().unwrap_or_default();
    let output = find(view, "outputs", name)
        .ok_or_else(|| format!("the rule set has no result '{name}'"))?;
    let place = output
        .get("place")
        .ok_or("the result has no place in a file")?;
    let raw = written(root, place).ok_or("the result could not be read")?;
    let term =
        (op["term"].as_str().filter(|t| !t.trim().is_empty())).ok_or("the change needs `term`")?;
    let known = (output["terms"].as_array().into_iter().flatten()).position(|t| t["name"] == term);
    let edit = if kind == "result.term.add" {
        if known.is_some() {
            return Err(format!("'{name}' already has a term '{term}'"));
        }
        add_term(place, &raw, term, op)?
    } else {
        let at = known.ok_or_else(|| format!("'{name}' has no term '{term}'"))?;
        let given = rules_giving(view, name, term);
        if given > 0 {
            return Err(format!(
                "{given} rules give '{term}'; change or remove them first"
            ));
        }
        let path = match (&raw["data"]["rows"], &raw["terms"]) {
            (Value::Object(_), _) => deeper(place, &[json!("data"), json!("rows"), json!(term)]),
            (_, Value::Array(_)) => deeper(place, &[json!("terms"), json!(at)]),
            _ => deeper(place, &[json!("terms"), json!(term)]),
        };
        json!({"file": place["file"], "action": "remove", "path": path["path"]})
    };
    Ok(json!({"edits": [edit], "words": {"what": kind, "output": name, "term": term}}))
}

/// How many rules give `output` the term `term`.
fn rules_giving(view: &Value, output: &str, term: &str) -> usize {
    let rules = (view["ruleBases"].as_array().into_iter().flatten())
        .flat_map(|b| b["rules"].as_array().into_iter().flatten());
    let gives = |r: &&Value| {
        (r["then"].as_array().into_iter().flatten())
            .any(|g| g["output"] == output && g["term"] == term)
    };
    rules.filter(gives).count()
}

/// The edit that adds `term` to a result: a row of its `data` (one cell per
/// column, from `op.data`), an item of its `terms` list, or a term with a
/// shape in its `terms` map.
fn add_term(place: &Value, raw: &Value, term: &str, op: &Value) -> Result<Value, String> {
    if raw["data"]["rows"].is_object() {
        let columns = raw["data"]["columns"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let cell = |column: &Value| {
            let name = column
                .as_str()
                .or_else(|| column["name"].as_str())
                .unwrap_or_default();
            op["data"].get(name).cloned().unwrap_or_else(|| json!(""))
        };
        let row: Vec<Value> = columns.iter().map(cell).collect();
        let rows = deeper(place, &[json!("data"), json!("rows")]);
        return Ok(
            json!({"file": rows["file"], "action": "set", "path": rows["path"], "key": term, "value": row}),
        );
    }
    match &raw["terms"] {
        Value::Array(_) => {
            let terms = deeper(place, &[json!("terms")]);
            Ok(
                json!({"file": terms["file"], "action": "append", "path": terms["path"], "value": term}),
            )
        }
        Value::Object(_) => {
            let terms = deeper(place, &[json!("terms")]);
            Ok(
                json!({"file": terms["file"], "action": "set", "path": terms["path"], "key": term,
                      "value": form(&op["shape"])?}),
            )
        }
        _ => Err("this result has no list of terms to add to".into()),
    }
}

/// A new rule base with the settings of the last one: an item of the
/// model's `ruleBases` list, or — where the rule bases are part files — a
/// new part file and its name in the list of files.
fn add_base(root: &Path, view: &Value, model: &str, op: &Value) -> Result<Value, String> {
    let name =
        (op["name"].as_str().filter(|n| !n.trim().is_empty())).ok_or("the change needs `name`")?;
    let bases = view["ruleBases"].as_array().map_or(&[][..], Vec::as_slice);
    if bases.iter().any(|b| b["name"] == name) {
        return Err(format!(
            "the rule set already has a group of rules '{name}'"
        ));
    }
    let mut base = Map::new();
    base.insert("name".into(), json!(name));
    for key in ["and", "or", "aggregation", "weightScale", "weighting"] {
        if let Some(value) = bases.last().and_then(|last| last.get(key)) {
            // A number as a file writes it (100, not 100.0).
            base.insert(
                key.into(),
                value.as_f64().map_or_else(|| value.clone(), number),
            );
        }
    }
    base.insert("rules".into(), json!([]));
    let raw = written(root, &json!({"file": model, "path": ["ruleBases"]})).unwrap_or(Value::Null);
    let words = json!({"what": "base.add", "name": name});
    if raw.is_array() {
        let edit = json!({"file": model, "action": "append", "path": ["ruleBases"], "value": base});
        return Ok(json!({"edits": [edit], "words": words}));
    }
    if !raw["include"].is_array() {
        return Err(
            "the rule set does not list its groups of rules in a form a new one can be added to"
                .into(),
        );
    }
    let part = format!("rule-base-{}.yaml", slug(name));
    let edits = [
        json!({"file": beside(model, &part), "action": "create", "value": [base]}),
        json!({"file": model, "action": "append", "path": ["ruleBases", "include"], "value": part}),
    ];
    Ok(json!({"edits": edits, "words": words}))
}

/// A name as part of a file name: lower case, letters and digits, `-` between.
fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}
