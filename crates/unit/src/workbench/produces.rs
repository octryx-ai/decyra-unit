//! Per-step produced names: the names each step of the flow sets, so `run`
//! can show a value beside every step. Read from the step files and models.

use std::path::Path;

use serde_json::Value;

/// Reads and parses a YAML file under the unit.
fn read_yaml(root: &Path, rel: &str) -> Option<Value> {
    let text = std::fs::read_to_string(root.join(rel)).ok()?;
    decyra_model::data_file::parse(rel, &text).ok()
}

/// The names assigned anywhere in a list of set entries: every non-structural
/// key, the targets of `row`/`rows`, and the names set inside `each` and the
/// branches of `if`/`then`/`else`.
pub(super) fn assigned_in(entries: &[Value], out: &mut Vec<String>) {
    const STRUCTURAL: [&str; 17] = [
        "block", "include", "model", "if", "elif", "else", "then", "each", "stopIf", "for", "in",
        "as", "set", "scope", "loop", "skip", "name",
    ];
    for entry in entries {
        let Some(map) = entry.as_object() else {
            continue;
        };
        let normalized = normalize(map);
        let map = normalized.as_ref().unwrap_or(map);
        for (key, value) in map {
            if key == "each" || key == "scope" || key == "loop" {
                // A nested sub-set (each/loop/scope) sets names too.
                if let Some(inner) = value.get("set").and_then(Value::as_array) {
                    assigned_in(inner, out);
                }
            } else if (key == "then" || key == "else" || key == "elif")
                && let Some(inner) = value.as_array()
            {
                assigned_in(inner, out);
            } else if !STRUCTURAL.contains(&key.as_str()) && !out.contains(key) {
                out.push(key.clone());
            }
        }
        for key in ["row", "rows"] {
            if let Some(targets) = map.get(key).and_then(Value::as_object) {
                out.extend(targets.keys().cloned());
            }
        }
    }
}

/// The output names a model declares, by its kind (resolving an `{include:}`).
pub(super) fn model_outputs(root: &Path, model: &str, kind: &str) -> Vec<String> {
    let Some(doc) = read_yaml(root, model) else {
        return Vec::new();
    };
    let dir = model.rsplit_once('/').map_or("", |(d, _)| d);
    match kind {
        "classify" => (resolve(root, dir, &doc["classifiers"])
            .as_array()
            .into_iter()
            .flatten())
        .filter_map(|c| c.get("name").and_then(Value::as_str))
        .map(str::to_owned)
        .collect(),
        "fuzzy" => named(&resolve(root, dir, &doc["outputs"])),
        // A matrix filter's outputs sit in `outputs:` maps in the model and in
        // the group files beside it (one per history/profile).
        "matrix_filter" => {
            let mut out = Vec::new();
            collect_outputs(&doc, &mut out);
            for sibling in yaml_siblings(root, dir) {
                if let Some(value) = read_yaml(root, &sibling) {
                    collect_outputs(&value, &mut out);
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

/// A value with a one-level `{include: file|[files]}` expanded (files are read
/// relative to `dir`); a list merges, a map merges, else the value as it is.
fn resolve(root: &Path, dir: &str, value: &Value) -> Value {
    let Some(include) = value.get("include") else {
        return value.clone();
    };
    let files: Vec<&str> = match include {
        Value::String(f) => vec![f.as_str()],
        Value::Array(fs) => fs.iter().filter_map(Value::as_str).collect(),
        _ => return value.clone(),
    };
    let mut list = Vec::new();
    let mut map = serde_json::Map::new();
    for file in files {
        let rel = if dir.is_empty() {
            file.to_owned()
        } else {
            format!("{dir}/{file}")
        };
        match read_yaml(root, &rel) {
            Some(Value::Array(items)) => list.extend(items),
            Some(Value::Object(m)) => map.extend(m),
            _ => {}
        }
    }
    if list.is_empty() {
        Value::Object(map)
    } else {
        Value::Array(list)
    }
}

/// The names of a list-or-map `named` form (`[{name: x}]` or `{x: …}`).
fn named(value: &Value) -> Vec<String> {
    match value {
        Value::Object(map) => map.keys().cloned().collect(),
        Value::Array(items) => (items.iter())
            .filter_map(|i| {
                i.as_str()
                    .map(str::to_owned)
                    .or_else(|| i.get("name").and_then(Value::as_str).map(str::to_owned))
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn collect_outputs(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if let Some(o) = map.get("outputs").and_then(Value::as_object) {
                out.extend(o.keys().cloned());
            }
            map.values().for_each(|v| collect_outputs(v, out));
        }
        Value::Array(items) => items.iter().for_each(|v| collect_outputs(v, out)),
        _ => {}
    }
}

/// The `.yaml` files in the directory `dir` under the unit (relative paths).
fn yaml_siblings(root: &Path, dir: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
        return Vec::new();
    };
    (entries.flatten())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let yaml = Path::new(&name)
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("yaml") || x.eq_ignore_ascii_case("yml"));
            yaml.then(|| {
                if dir.is_empty() {
                    name
                } else {
                    format!("{dir}/{name}")
                }
            })
        })
        .collect()
}

#[test]
fn readable_entries_report_targets_not_keywords() {
    let mut names = Vec::new();
    assigned_in(
        &[
            serde_json::json!({"name":"score","value":"10"}),
            serde_json::json!({"name":"Risk","when":"amount > 500","then":[{"name":"score","value":"score + 25"}],"else":[{"reason":"0"}]}),
        ],
        &mut names,
    );
    assert_eq!(names, ["score", "reason"]);
}

pub(super) fn normalize(
    map: &serde_json::Map<String, Value>,
) -> Option<serde_json::Map<String, Value>> {
    let name = map.get("name")?.as_str()?;
    if map.len() == 2
        && let Some(value) = map.get("value")
    {
        return Some(serde_json::Map::from_iter([(
            name.to_owned(),
            value.clone(),
        )]));
    }
    if map.contains_key("then")
        && map.contains_key("when")
        && map
            .keys()
            .all(|k| matches!(k.as_str(), "name" | "when" | "then" | "else" | "elif"))
    {
        let mut normalized = map.clone();
        normalized.remove("name");
        let guard = normalized.remove("when")?;
        normalized.insert("if".to_owned(), guard);
        return Some(normalized);
    }
    None
}
