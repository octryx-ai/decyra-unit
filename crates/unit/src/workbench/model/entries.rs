//! The entries of a step file in the order they run: each `name: formula`
//! with the conditions, loops and scopes around it, and each model block
//! the step runs with where its results go. Every entry carries the YAML
//! path of its list item in the file.

use std::path::Path;

use serde_json::{Value, json};

/// Keys of a set entry that are structure, not a name it sets.
const STRUCTURAL: [&str; 16] = [
    "block", "include", "model", "if", "elif", "else", "then", "each", "stopIf", "for", "in", "as",
    "set", "scope", "loop", "row",
];

/// The entries of the step file `file` (relative to the unit at `root`),
/// the entries of the part files it includes in their place.
pub(super) fn of(root: &Path, file: &str) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(Value::Array(items)) = read(root, file) {
        walk(root, &items, file, &[], &[], &mut out);
    }
    out
}

fn read(root: &Path, file: &str) -> Option<Value> {
    let text = std::fs::read_to_string(root.join(file)).ok()?;
    decyra_model::data_file::parse(file, &text).ok()
}

/// The files an `{include: file}` or `{include: [files]}` names, relative
/// to the unit (they are written relative to the including `file`).
fn included(value: &Value, file: &str) -> Vec<String> {
    let dir = file.rsplit_once('/').map_or("", |(d, _)| d);
    let names: Vec<&str> = match value.get("include") {
        Some(Value::String(one)) => vec![one.as_str()],
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    let join = |name: &str| format!("{dir}/{}", name.trim_start_matches("./"));
    names.into_iter().map(join).collect()
}

/// Walks a `set`: a list of entries, or the part files it includes.
fn set(
    root: &Path,
    body: &Value,
    file: &str,
    path: &[Value],
    under: &[Value],
    out: &mut Vec<Value>,
) {
    if let Value::Array(items) = body {
        walk(root, items, file, path, under, out);
    }
    for part in included(body, file) {
        if let Some(Value::Array(items)) = read(root, &part) {
            walk(root, &items, &part, &[], under, out);
        }
    }
}

/// Walks a list of set entries at YAML path `path`, inside the conditions
/// and loops `under` (outermost first).
fn walk(
    root: &Path,
    items: &[Value],
    file: &str,
    path: &[Value],
    under: &[Value],
    out: &mut Vec<Value>,
) {
    for (n, item) in items.iter().enumerate() {
        let Some(entry) = item.as_object() else {
            continue;
        };
        let here: Vec<Value> = path.iter().cloned().chain([json!(n)]).collect();
        let place = |key: &str| {
            let path: Vec<Value> = here.iter().cloned().chain([json!(key)]).collect();
            json!({"file": file, "path": path})
        };
        if let Some(block) = entry.get("block") {
            out.push(
                json!({"block": block, "row": entry.get("row"), "rows": entry.get("rows"),
                            "under": under, "place": place("block")}),
            );
        }
        if let Some(stop) = entry.get("stopIf") {
            out.push(json!({"stopIf": stop, "under": under, "place": place("stopIf")}));
        }
        nested(root, entry, file, &here, under, out);
        for (key, value) in entry {
            if !STRUCTURAL.contains(&key.as_str()) && key != "rows" {
                out.push(assignment(key, value, under, place(key)));
            }
        }
    }
}

/// The entries inside an `if` / `then` / `else`, an `each`, a `loop` or a
/// `scope` of `entry`.
fn nested(
    root: &Path,
    entry: &serde_json::Map<String, Value>,
    file: &str,
    here: &[Value],
    under: &[Value],
    out: &mut Vec<Value>,
) {
    let inside = |key: &str, what: Value| -> (Vec<Value>, Vec<Value>) {
        let path = here.iter().cloned().chain([json!(key)]).collect();
        let under = under.iter().cloned().chain([what]).collect();
        (path, under)
    };
    let condition = entry.get("if").map(text);
    for (key, holds) in [("then", true), ("else", false)] {
        if let Some(body) = entry.get(key) {
            let (path, under) = inside(key, json!({"if": condition, "holds": holds}));
            set(root, body, file, &path, &under, out);
        }
    }
    for key in ["each", "loop", "scope"] {
        let Some(body) = entry.get(key) else {
            continue;
        };
        if let Some(inner) = body.get("set") {
            // The loop's or scope's own settings (what it runs over, its name).
            let mut head = body.as_object().cloned().unwrap_or_default();
            head.retain(|k, _| k != "set" && k != "types");
            let what = json!({key: head});
            let (mut path, under) = inside(key, what);
            path.push(json!("set"));
            set(root, inner, file, &path, &under, out);
        }
    }
}

/// One `name: …` entry: a formula (a number or true/false as written), or
/// the value itself where it is a table or a typed start value.
fn assignment(name: &str, value: &Value, under: &[Value], place: Value) -> Value {
    let mut out = json!({"name": name, "under": under});
    out["place"] = place;
    if value.is_object() || value.is_array() {
        out["value"] = value.clone();
    } else {
        out["formula"] = json!(text(value));
    }
    out
}

/// A formula as text (a number or true/false as written).
fn text(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}
