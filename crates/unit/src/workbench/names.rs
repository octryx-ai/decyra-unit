//! The unknown-name check: a warning for a name a formula, condition or rule
//! input reads that is set nowhere in the unit and is no declared input — a
//! mistyped name that would silently read as blank. Assigned names are
//! collected liberally (every non-structural key anywhere in the set, the step
//! files and the models), so the warning fires only when a name is truly set
//! nowhere; a close declared or set name is offered as "did you mean".

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};

/// Keys of the set form that are structure, not names a step assigns.
const STRUCTURAL: [&str; 18] = [
    "block", "include", "model", "from", "rows", "row", "each", "for", "in", "set", "outputs",
    "inputs", "if", "then", "elif", "else", "stopIf", "as",
];

/// Roots a formula may read besides the unit's own names and inputs.
const ROOTS: [&str; 6] = ["in", "event", "meta", "stream", "nodes", "now"];

/// The unknown-name warnings for the unit at `root` (set `set`), given its
/// declared input names and declared type names.
pub(super) fn warnings(root: &Path, set: &str, inputs: &[String], types: &[String]) -> Vec<Value> {
    let Some((entries, blocks)) = set_entries(root, set) else {
        return Vec::new();
    };
    let mut assigned = BTreeSet::new();
    let mut reads: Vec<(String, String)> = Vec::new(); // (name, file)
    walk(
        root,
        &entries,
        &blocks,
        "calc.yaml",
        &mut assigned,
        &mut reads,
    );

    let mut universe: BTreeSet<String> = assigned.iter().cloned().collect();
    universe.extend(inputs.iter().cloned());
    universe.extend(types.iter().cloned());
    universe.extend(ROOTS.iter().map(|s| (*s).to_owned()));

    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (name, file) in reads {
        if universe.contains(&name) || !seen.insert(name.clone()) {
            continue;
        }
        let hint = closest(&name, &assigned, inputs);
        let message = match &hint {
            Some(near) => {
                format!("'{name}' is read but set nowhere in the unit; did you mean '{near}'?")
            }
            None => format!("'{name}' is read but set nowhere in the unit"),
        };
        out.push(json!({
            "file": file,
            "severity": "warning",
            "code": "unknown-name",
            "message": message,
        }));
    }
    out
}

/// The `set:` entries of the unit's set and the `blocks:` map from `calc.yaml`.
fn set_entries(root: &Path, set: &str) -> Option<(Vec<Value>, Value)> {
    let text = std::fs::read_to_string(root.join("calc.yaml")).ok()?;
    let calc = decyra_model::data_file::parse("calc.yaml", &text).ok()?;
    let entries = calc["formula_sets"][set]["set"].as_array().cloned()?;
    Some((entries, calc["blocks"].clone()))
}

/// Walks a list of set entries, collecting assigned names and (read name, file)
/// pairs from every formula, condition and included step file.
fn walk(
    root: &Path,
    entries: &[Value],
    blocks: &Value,
    file: &str,
    assigned: &mut BTreeSet<String>,
    reads: &mut Vec<(String, String)>,
) {
    for entry in entries {
        let Some(map) = entry.as_object() else {
            continue;
        };
        let normalized = super::produces::normalize(map);
        let map = normalized.as_ref().unwrap_or(map);
        // An included step file: walk its own entries under its own file name.
        if let Some(path) = map.get("include").and_then(Value::as_str) {
            let rel = path.trim_start_matches("./");
            if let Some(inner) = read_list(root, rel) {
                walk(root, &inner, blocks, rel, assigned, reads);
            }
        }
        // A block (in the set or a step file) adds its model's result names.
        if let Some(name) = map.get("block").and_then(Value::as_str) {
            block_model_names(root, &blocks[name], assigned);
        }
        for (key, value) in map {
            if matches!(key.as_str(), "then" | "else" | "elif")
                && let Some(inner) = value.as_array()
            {
                walk(root, inner, blocks, file, assigned, reads);
            } else if matches!(key.as_str(), "if" | "elif" | "stopIf") {
                formula_reads(value, file, reads);
            } else if key == "each" {
                if let Some(inner) = value.get("set").and_then(Value::as_array) {
                    walk(root, inner, blocks, file, assigned, reads);
                }
            } else if !STRUCTURAL.contains(&key.as_str()) {
                assigned.insert(key.clone());
                formula_reads(value, file, reads);
            }
        }
        // row/rows map a block's results to names: those names are set.
        for key in ["row", "rows"] {
            if let Some(targets) = map.get(key).and_then(Value::as_object) {
                assigned.extend(targets.keys().cloned());
            }
        }
    }
}

/// Adds the result names of a block definition's model to `assigned`.
fn block_model_names(root: &Path, def: &Value, assigned: &mut BTreeSet<String>) {
    let Some(model) = def
        .as_object()
        .and_then(|m| m.values().find_map(|v| v.get("model")))
        .and_then(Value::as_str)
    else {
        return;
    };
    let rel = model
        .trim_start_matches("./")
        .split('#')
        .next()
        .unwrap_or(model);
    if let Ok(text) = std::fs::read_to_string(root.join(rel))
        && let Ok(value) = decyra_model::data_file::parse(rel, &text)
    {
        keys_everywhere(&value, assigned);
    }
}

/// Reads of a formula value (a string): its bare names and `in.<field>`.
fn formula_reads(value: &Value, file: &str, reads: &mut Vec<(String, String)>) {
    let Some(text) = value.as_str() else { return };
    let Ok(expr) = decyra_calc::parser::parse(text) else {
        return;
    };
    let mut names = Vec::new();
    collect_reads(&expr, &mut names);
    for name in names {
        reads.push((name, file.to_owned()));
    }
}

/// The names an expression reads: a bare path's base, or an input field after
/// `in.`; a function's name is not a read, its arguments are.
fn collect_reads(expr: &decyra_calc::parser::Expr, out: &mut Vec<String>) {
    use decyra_calc::parser::Kind;
    match &expr.kind {
        Kind::Path(segs) => {
            if segs.first().map(String::as_str) == Some("in") {
                if let Some(field) = segs.get(1) {
                    out.push(field.clone());
                }
            } else if let Some(base) = segs.first() {
                out.push(base.clone());
            }
        }
        Kind::Neg(inner) => collect_reads(inner, out),
        Kind::Binary(_, a, b) => {
            collect_reads(a, out);
            collect_reads(b, out);
        }
        Kind::Call(_, args) => args.iter().for_each(|a| collect_reads(a, out)),
        Kind::Number(_) | Kind::Text(_) | Kind::Bool(_) => {}
    }
}

/// Every object key anywhere in a value (model result and term names are set).
fn keys_everywhere(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                out.insert(k.clone());
                keys_everywhere(v, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|v| keys_everywhere(v, out)),
        _ => {}
    }
}

fn read_list(root: &Path, rel: &str) -> Option<Vec<Value>> {
    let text = std::fs::read_to_string(root.join(rel)).ok()?;
    decyra_model::data_file::parse(rel, &text)
        .ok()?
        .as_array()
        .cloned()
}

/// The declared or set name closest to `name` (edit distance ≤ 2), if any.
fn closest(name: &str, assigned: &BTreeSet<String>, inputs: &[String]) -> Option<String> {
    let candidates = assigned.iter().chain(inputs.iter());
    candidates
        .map(|c| (distance(name, c), c))
        .filter(|(d, _)| *d <= 2)
        .min_by_key(|(d, _)| *d)
        .map(|(_, c)| c.clone())
}

/// Levenshtein distance.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}
