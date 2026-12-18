//! `edit`: a change someone asks for in a view ("add this rule", "give this
//! input a term", "remove it"), turned into what has to be written: the
//! file, the YAML path and the value in the form that file is written in (a
//! row of a rule table, an `if` / `then` rule, a term's short form). The
//! core knows the forms; a host splices the value in, tries the result as an
//! overlay and writes it only when a person says so. Nothing is written here.

use serde_json::{Value, json};

use super::{Loaded, flow, model};

mod inputs;
mod results;
mod rules;
mod shape;
mod terms;

/// `edit --step <id> --op <json>`: `{edits: [{file, action, path, value?,
/// key?}], words}` or `{error, code: "edit"}` with a sentence for a person.
/// `action` is `append` (a new item at the end of the list at `path`),
/// `replace` (the value at `path`), `set` (the key `key` of the map at
/// `path`), `remove` (the item or entry at `path`) or `create` (a new file
/// whose content is `value`).
pub(super) fn edit(loaded: &Loaded, step: Option<&str>, op: &Value) -> Value {
    change(loaded, step, op).unwrap_or_else(|why| json!({"error": why, "code": "edit"}))
}

fn change(loaded: &Loaded, step: Option<&str>, op: &Value) -> Result<Value, String> {
    let steps =
        flow::flow(&loaded.root, &loaded.set).ok_or("the unit has no readable calc.yaml")?;
    let id = step.ok_or("edit needs a step: --step <id>")?;
    let step = (steps.iter().find(|s| s.id == id))
        .ok_or_else(|| format!("the unit has no step '{id}'"))?;
    let kind = op["kind"].as_str().unwrap_or_default();
    if kind.is_empty() {
        return Err("edit needs an operation: --op '{\"kind\": …}'".into());
    }
    let of = kind.split('.').next().unwrap_or_default();
    if step.kind != "rule set" || !["rule", "term", "input", "result", "base"].contains(&of) {
        return Err(format!("'{kind}' is no change of a {}", step.kind));
    }
    let file = step.files.last().ok_or("the step has no model file")?;
    let view = model::block_view(loaded, "fuzzy", file)?;
    match kind {
        "rule.add" | "rule.change" | "rule.remove" => rules::edit(&loaded.root, &view, kind, op),
        "term.add" | "term.change" | "term.remove" => terms::edit(&loaded.root, &view, kind, op),
        "input.add" | "input.remove" => inputs::edit(&loaded.root, &view, file, kind, op),
        "result.term.add" | "result.term.remove" | "base.add" => {
            results::edit(&loaded.root, &view, file, kind, op)
        }
        _ => Err(format!("'{kind}' is no change of a {}", step.kind)),
    }
}

/// The value written at `place` (`{file, path}`) in the unit at `root`.
fn written(root: &std::path::Path, place: &Value) -> Option<Value> {
    let file = place["file"].as_str()?;
    let text = std::fs::read_to_string(root.join(file)).ok()?;
    let doc = decyra_model::data_file::parse(file, &text).ok()?;
    let found = (place["path"].as_array()?.iter()).try_fold(&doc, |value, key| match key {
        Value::String(k) => value.get(k),
        other => value.get(usize::try_from(other.as_u64()?).ok()?),
    })?;
    Some(found.clone())
}

/// The variable named `name` in the list `list` of a rule set's view.
fn find<'v>(view: &'v Value, list: &str, name: &str) -> Option<&'v Value> {
    view[list].as_array()?.iter().find(|v| v["name"] == name)
}

/// The path of `other`, written relative to the folder of `file`, relative
/// to the unit (`a/b/x.yaml` + `../../t/y.yaml` → `t/y.yaml`).
fn beside(file: &str, other: &str) -> String {
    let mut parts: Vec<&str> = file.split('/').collect();
    parts.pop();
    for part in other.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            name => parts.push(name),
        }
    }
    parts.join("/")
}

/// A place with `more` appended to its path.
fn deeper(place: &Value, more: &[Value]) -> Value {
    let mut path = place["path"].as_array().cloned().unwrap_or_default();
    path.extend(more.iter().cloned());
    json!({"file": place["file"], "path": path})
}

/// A number as a file writes it: whole when it is whole.
fn number(n: f64) -> Value {
    #[allow(clippy::cast_possible_truncation)]
    if n.fract() == 0.0 && n.abs() < 1e15 {
        json!(n as i64)
    } else {
        json!(n)
    }
}
