//! The unit's declared value types, resolved for the inputs and the outputs and
//! worded for the views, shared by `describe` and `check`. A name's type comes
//! from `types.yaml`, the set's own declarations, the value form a step assigns
//! it (`{text: …}`, `{int: …}`), or — for an output under a stream name — the
//! unit name the output is set from.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};

const KINDS: [&str; 11] = [
    "text", "int", "float", "number", "bool", "any", "date", "datetime", "time", "list", "table",
];

/// The resolved type sources of a unit.
pub(super) struct Types {
    /// From `types.yaml` and the set's own declarations.
    map: serde_json::Map<String, Value>,
    /// Names typed by the value form a step assigns (`{text: …}`).
    forms: serde_json::Map<String, Value>,
    /// Output → the unit name it is set from (a bare name).
    sources: serde_json::Map<String, Value>,
}

impl Types {
    pub(super) fn of(root: &Path, interface: &crate::Interface) -> Self {
        let (mut forms, mut sources) = (serde_json::Map::new(), serde_json::Map::new());
        let outputs: BTreeSet<&str> = interface.outputs.iter().map(String::as_str).collect();
        for rel in yaml_files(root) {
            if let Ok(text) = std::fs::read_to_string(root.join(&rel))
                && let Ok(Value::Array(items)) = decyra_model::data_file::parse(&rel, &text)
            {
                scan(&items, &outputs, &mut forms, &mut sources);
            }
        }
        Self {
            map: type_map(root, interface),
            forms,
            sources,
        }
    }

    /// The type definition of `name`, if the unit declares or implies one.
    fn def(&self, name: &str) -> Option<&Value> {
        self.map
            .get(name)
            .or_else(|| self.forms.get(name))
            .or_else(|| {
                let src = self.sources.get(name)?.as_str()?;
                self.map.get(src).or_else(|| self.forms.get(src))
            })
    }

    /// The worded type of `name`, or `null`.
    pub(super) fn worded(&self, name: &str) -> Value {
        worded_type(self.def(name))
    }
}

/// The unit's inputs from `inputs.yaml` with their stream name and worded type.
pub(super) fn inputs(root: &Path, types: &Types) -> Option<Vec<Value>> {
    let text = std::fs::read_to_string(root.join("inputs.yaml")).ok()?;
    let value = decyra_model::data_file::parse("inputs.yaml", &text).ok()?;
    let one = |name: &str, stream: Option<&str>| json!({"name": name, "stream": stream, "type": types.worded(name)});
    let list = match value {
        Value::Object(map) => (map.iter()).map(|(n, s)| one(n, s.as_str())).collect(),
        Value::Array(items) => (items.iter())
            .filter_map(|i| i.as_str().map(|n| one(n, None)))
            .collect(),
        _ => return None,
    };
    Some(list)
}

/// Warnings for inputs and outputs the unit gives no type.
pub(super) fn undeclared(root: &Path, interface: &crate::Interface) -> Vec<Value> {
    let types = Types::of(root, interface);
    let ins = std::fs::read_to_string(root.join("inputs.yaml"))
        .ok()
        .and_then(|t| decyra_model::data_file::parse("inputs.yaml", &t).ok());
    let input_names: Vec<String> = match ins {
        Some(Value::Object(m)) => m.keys().cloned().collect(),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|i| i.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    };
    let warn = |name: &str, what: &str| {
        json!({
            "severity": "warning",
            "code": "undeclared-type",
            "message": format!("the {what} '{name}' has no declared type"),
        })
    };
    (input_names
        .iter()
        .filter(|n| types.worded(n).is_null())
        .map(|n| warn(n, "input")))
    .chain(
        (interface.outputs.iter())
            .filter(|n| types.worded(n).is_null())
            .map(|n| warn(n, "output")),
    )
    .collect()
}

/// Records value-form types (`name: {text: …}`) and output sources
/// (`out: source`), recursing through `scope`/`loop`/`each` and `if` branches.
fn scan(
    items: &[Value],
    outputs: &BTreeSet<&str>,
    forms: &mut serde_json::Map<String, Value>,
    sources: &mut serde_json::Map<String, Value>,
) {
    for item in items {
        let Some(obj) = item.as_object() else {
            continue;
        };
        for (key, value) in obj {
            if (key == "scope" || key == "loop" || key == "each")
                && let Some(inner) = value.get("set").and_then(Value::as_array)
            {
                scan(inner, outputs, forms, sources);
            } else if (key == "then" || key == "else")
                && let Some(inner) = value.as_array()
            {
                scan(inner, outputs, forms, sources);
            } else {
                // A typed constant `name: {text: …}` gives the name that type.
                if let Some(kind) = value.as_object().and_then(|m| m.keys().next())
                    && KINDS.contains(&kind.as_str())
                {
                    forms.insert(key.clone(), json!({"type": kind}));
                }
                // `out: source` (a bare name) is where an output takes its type.
                if outputs.contains(key.as_str())
                    && let Some(text) = value.as_str()
                    && let Ok(expr) = decyra_calc::parser::parse(text)
                    && let decyra_calc::parser::Kind::Path(segs) = &expr.kind
                    && segs.len() == 1
                {
                    sources.insert(key.clone(), json!(segs[0]));
                }
            }
        }
    }
}

/// Every name the unit gives a type in `types.yaml`, and the set's own types.
fn type_map(root: &Path, interface: &crate::Interface) -> serde_json::Map<String, Value> {
    let mut map = serde_json::Map::new();
    if let Ok(text) = std::fs::read_to_string(root.join("types.yaml"))
        && let Ok(Value::Object(top)) = decyra_model::data_file::parse("types.yaml", &text)
    {
        for (key, value) in top {
            match &value {
                Value::Array(names) if KINDS.contains(&key.as_str()) => {
                    for name in names.iter().filter_map(Value::as_str) {
                        map.insert(name.to_owned(), json!({"type": key}));
                    }
                }
                Value::Object(obj) if obj.contains_key("names") => {
                    let mut def = obj.clone();
                    def.remove("names");
                    def.remove("label");
                    for name in obj["names"].as_array().into_iter().flatten() {
                        if let Some(name) = name.as_str() {
                            map.insert(name.to_owned(), Value::Object(def.clone()));
                        }
                    }
                }
                Value::Object(obj) if obj.contains_key("type") => {
                    map.insert(key, value);
                }
                _ => {}
            }
        }
    }
    for (name, def) in &interface.types {
        map.insert(name.clone(), def.clone());
    }
    map
}

/// A type as a plain phrase the views can show, or `null`.
fn worded_type(def: Option<&Value>) -> Value {
    let Some(def) = def else { return Value::Null };
    let Some(kind) = def.get("type").and_then(Value::as_str) else {
        if let Some(include) = def.get("include").and_then(Value::as_str) {
            let layout = include.rsplit('/').next().unwrap_or(include);
            return json!(format!(
                "table {}",
                layout.strip_suffix(".yaml").unwrap_or(layout)
            ));
        }
        return Value::Null;
    };
    let text = match kind {
        "int" => match (num(def, "min"), num(def, "max")) {
            (Some(lo), Some(hi)) => format!("whole number {lo}-{hi}"),
            _ => "whole number".to_owned(),
        },
        "float" | "number" => "number".to_owned(),
        "text" => "text".to_owned(),
        "bool" => "true or false".to_owned(),
        "category" => categories(def).map_or_else(
            || "a category".to_owned(),
            |names| format!("one of: {}", names.join(", ")),
        ),
        "table" | "matrix" | "list" => def
            .get("layout")
            .and_then(Value::as_str)
            .map_or_else(|| "table".to_owned(), |layout| format!("table {layout}")),
        other => other.to_owned(),
    };
    json!(text)
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "a type's min/max is a small whole number, written as a float or an int"
)]
fn num(def: &Value, key: &str) -> Option<i64> {
    let value = def.get(key)?;
    value.as_i64().or_else(|| value.as_f64().map(|f| f as i64))
}

fn categories(def: &Value) -> Option<Vec<String>> {
    let names: Vec<String> = (def.get("categories").or_else(|| def.get("values")))
        .and_then(Value::as_array)?
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    (!names.is_empty()).then_some(names)
}

/// Every `.yaml` file under the unit (relative paths).
fn yaml_files(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}

fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(base, &path, out);
        } else if path.extension().is_some_and(|e| e == "yaml" || e == "yml")
            && let Ok(rel) = path.strip_prefix(base)
        {
            out.push(rel.to_string_lossy().into_owned());
        }
    }
}
