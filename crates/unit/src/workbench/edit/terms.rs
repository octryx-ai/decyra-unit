//! Changes to the terms of a rule set's input: a new term, another shape
//! for a term, a term taken out. A term is written where the input's terms
//! stand: its own `terms` map, or the shared file its `terms: {include: …}`
//! names.

use std::path::Path;

use serde_json::{Value, json};

use super::shape::form;
use super::{beside, deeper, find, written};

/// The edits for `kind` (`term.add`, `term.change`, `term.remove`) on the
/// rule set with the model view `view`.
pub(super) fn edit(root: &Path, view: &Value, kind: &str, op: &Value) -> Result<Value, String> {
    let input_name = op["input"].as_str().unwrap_or_default();
    let input = find(view, "inputs", input_name)
        .ok_or_else(|| format!("the rule set has no input '{input_name}'"))?;
    let place = input
        .get("place")
        .ok_or("the input has no place in a file")?;
    let raw = written(root, place).ok_or("the input could not be read")?;
    let terms = Terms::of(place, &raw);
    let key = if kind == "term.add" { "name" } else { "term" };
    let term = (op[key].as_str().filter(|n| !n.trim().is_empty()))
        .ok_or_else(|| format!("the change needs `{key}`"))?;
    let edit = match kind {
        "term.add" => {
            if (input["terms"].as_array().into_iter().flatten()).any(|t| t["name"] == term) {
                return Err(format!("'{input_name}' already has a term '{term}'"));
            }
            terms.set(term, &form(&op["shape"])?)
        }
        "term.change" => {
            terms.own(root, term)?;
            json!({"file": terms.place["file"], "action": "replace", "path": terms.at(term),
                   "value": form(&op["shape"])?})
        }
        _ => {
            terms.own(root, term)?;
            unused(view, input, input_name, term)?;
            json!({"file": terms.place["file"], "action": "remove", "path": terms.at(term)})
        }
    };
    Ok(json!({"edits": [edit], "words": {"what": kind, "input": input_name, "term": term}}))
}

/// Refuses when a rule asks for `term` or another term is built on it.
fn unused(view: &Value, input: &Value, input_name: &str, term: &str) -> Result<(), String> {
    let asked = rules_asking(view, input_name, Some(term));
    if asked > 0 {
        return Err(format!(
            "{asked} rules ask for '{term}'; change or remove them first"
        ));
    }
    let built = (input["terms"].as_array().into_iter().flatten())
        .find(|t| (t["of"].as_array().into_iter().flatten()).any(|o| o == term));
    match built {
        Some(other) => Err(format!(
            "the term '{}' is built on '{term}'; change it first",
            other["name"].as_str().unwrap_or_default()
        )),
        None => Ok(()),
    }
}

/// How many rules ask about `input` (with `term`: for that term).
pub(super) fn rules_asking(view: &Value, input: &str, term: Option<&str>) -> usize {
    let rules = (view["ruleBases"].as_array().into_iter().flatten())
        .flat_map(|b| b["rules"].as_array().into_iter().flatten());
    let asks = |r: &&Value| {
        (r["when"].as_array().into_iter().flatten())
            .any(|c| c["input"] == input && term.is_none_or(|t| c["term"] == t))
    };
    rules.filter(asks).count()
}

/// Where the terms of an input are written.
struct Terms {
    /// The map the terms are entries of; for an input without terms, the
    /// input itself.
    place: Value,
    missing: bool,
}

impl Terms {
    fn of(input: &Value, raw: &Value) -> Self {
        let file = input["file"].as_str().unwrap_or_default();
        let (place, missing) = match raw.get("terms") {
            None => (input.clone(), true),
            Some(terms) => match terms.get("include").and_then(Value::as_str) {
                Some(shared) => (json!({"file": beside(file, shared), "path": []}), false),
                None => (deeper(input, &[json!("terms")]), false),
            },
        };
        Self { place, missing }
    }

    /// The path of the term `term`.
    fn at(&self, term: &str) -> Value {
        deeper(&self.place, &[json!(term)])["path"].clone()
    }

    /// The edit that writes `term: form` (a new term).
    fn set(&self, term: &str, form: &Value) -> Value {
        let (key, value) = if self.missing {
            ("terms", json!({term: form}))
        } else {
            (term, form.clone())
        };
        // A first term brings its `terms` map, one term per line.
        let block = if self.missing { json!([[]]) } else { json!([]) };
        json!({"file": self.place["file"], "action": "set", "path": self.place["path"],
               "key": key, "value": value, "block": block})
    }

    /// Checks that `term` is written among these terms (a class of the
    /// input is a term without being written; it cannot be changed here).
    fn own(&self, root: &Path, term: &str) -> Result<(), String> {
        let written =
            !self.missing && written(root, &self.place).is_some_and(|map| map.get(term).is_some());
        if written {
            Ok(())
        } else {
            Err(format!(
                "'{term}' is a class of the input, not a term written for it; it cannot be changed or removed here"
            ))
        }
    }
}
