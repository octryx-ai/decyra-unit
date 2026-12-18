//! `functions`: the formula-function catalogue as JSON — the platform's
//! functions and the unit's own (from its `functions.yaml`). Each carries its
//! signature, category, description, parameters, blank note, examples, where the
//! unit really calls it (`usedBy`: the file and line of each call), and a scope
//! so the views group a unit's own functions under it.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::Loaded;

/// At most this many call places are listed inline.
const PLACES: usize = 20;

/// `decyra_calc`'s catalogue over the unit's files, with the real call places
/// and the unit's own functions marked.
pub(super) fn functions(loaded: &Loaded) -> Value {
    let files = crate::bundle::files(&loaded.root, &loaded.compiled);
    let mut cat = match decyra_calc::catalog(&files) {
        Ok(cat) => cat,
        Err(e) => return json!({"error": e, "code": "catalog"}),
    };
    let calls = super::index::calls(loaded);
    let defined = unit_function_lines(loaded);
    let unit = unit_name(loaded);
    if let Some(list) = cat["functions"].as_array_mut() {
        for f in list {
            let name = f["name"].as_str().unwrap_or_default().to_owned();
            set_used_by(f, calls.get(&name));
            if !f["scope"].is_null() {
                f["scope"] = json!(unit);
                f["origin"] = json!("unit");
                if let Some(place) = defined.get(&name) {
                    f["definedIn"] = place.clone();
                }
            }
        }
    }
    cat
}

/// Replaces `usedBy` with the real call places (count and the first `PLACES`),
/// or removes it when the unit never calls the function.
fn set_used_by(f: &mut Value, places: Option<&Vec<Value>>) {
    match places {
        Some(places) => {
            let first: Vec<Value> = places.iter().take(PLACES).cloned().collect();
            f["usedBy"] = json!({"count": places.len(), "places": first});
        }
        None => {
            if let Some(obj) = f.as_object_mut() {
                obj.remove("usedBy");
            }
        }
    }
}

/// The unit's name for the scope marker: the resource label, else "unit".
fn unit_name(loaded: &Loaded) -> String {
    std::fs::read_to_string(loaded.root.join("calc.yaml"))
        .ok()
        .and_then(|t| decyra_model::data_file::parse("calc.yaml", &t).ok())
        .and_then(|c| {
            c["processor_resources"][0]["label"]
                .as_str()
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "unit".to_owned())
}

/// Each unit function to where it is defined (`functions.yaml`, 1-based line).
fn unit_function_lines(loaded: &Loaded) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(loaded.root.join("functions.yaml")) else {
        return out;
    };
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim_start().trim_start_matches("- ");
        if let Some(rest) = line.strip_prefix("name:") {
            let name = rest.trim().trim_matches(['"', '\'']).to_owned();
            if !name.is_empty() {
                out.insert(name, json!({"file": "functions.yaml", "line": i + 1}));
            }
        }
    }
    out
}
