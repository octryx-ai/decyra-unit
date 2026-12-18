//! `names`: the index of the unit's names — for each name, who sets it and who
//! reads it (the step, the file and the line), and its worded type. The full
//! index drives search; one name drives "follow a value".

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

use super::{Loaded, flow, types::Types};

/// Keys of the set form that are structure, not names.
const STRUCTURAL: [&str; 13] = [
    "block", "include", "model", "if", "elif", "else", "then", "each", "stopIf", "for", "in", "as",
    "set",
];

/// Where a name is set or read.
#[derive(Default)]
struct Uses {
    sets: Vec<Value>,
    reads: Vec<Value>,
}

/// `names`: the whole index, or one name when `only` is given.
pub(super) fn names(loaded: &Loaded, only: Option<&str>) -> Value {
    let interface = match loaded.unit() {
        Ok(unit) => unit.interface(),
        Err(problems) => return problems,
    };
    let types = Types::of(&loaded.root, interface);
    let index = build(loaded);
    let entries: Vec<Value> = (index.iter())
        .filter(|(name, _)| only.is_none_or(|n| n == name.as_str()))
        .map(|(name, uses)| {
            json!({
                "name": name,
                "type": types.worded(name),
                "setBy": distinct(&uses.sets),
                "readBy": distinct(&uses.reads),
            })
        })
        .collect();
    match only {
        Some(name) => entries.into_iter().next().unwrap_or_else(
            || json!({"name": name, "type": Value::Null, "setBy": [], "readBy": []}),
        ),
        None => json!({ "names": entries }),
    }
}

/// Every function the unit's formulas call, to the distinct places that call it
/// (file relative to the unit, 1-based line) — the real `usedBy` of `functions`.
pub(super) fn calls(loaded: &Loaded) -> BTreeMap<String, Vec<Value>> {
    let mut out: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut add = |name: String, place: Value| {
        let places = out.entry(name).or_default();
        if !places.iter().any(|p| p == &place) {
            places.push(place);
        }
    };
    let mut files = Vec::new();
    yaml_files(&loaded.root, &loaded.root, &mut files);
    files.sort_unstable();
    for file in files {
        // functions.yaml holds the functions' own examples and bodies, not the
        // unit's uses of them.
        if file.ends_with("functions.yaml") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(loaded.root.join(&file)) else {
            continue;
        };
        for (i, raw) in text.lines().enumerate() {
            for name in line_calls(raw) {
                add(name, json!({"file": file, "line": i + 1}));
            }
        }
    }
    out
}

/// Every `.yaml`/`.yml` file under the unit (relative paths).
fn yaml_files(base: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            yaml_files(base, &path, out);
        } else if path.extension().is_some_and(|e| e == "yaml" || e == "yml")
            && let Ok(rel) = path.strip_prefix(base)
        {
            out.push(rel.to_string_lossy().into_owned());
        }
    }
}

/// The function names called in one line of text (any `NAME(` where NAME is a
/// function identifier). A cheap scan that also catches filter-condition calls.
fn line_calls(line: &str) -> Vec<String> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut start = None;
    for (i, &b) in bytes.iter().enumerate() {
        let ident = b.is_ascii_alphanumeric() || b == b'_';
        match (start, ident) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                if b == b'(' {
                    let word = &line[s..i];
                    if word.starts_with(|c: char| c.is_ascii_uppercase()) {
                        out.push(word.to_owned());
                    }
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// The whole index: calc.yaml's set-level io copies, then every step's files and
/// its block/model results.
fn build(loaded: &Loaded) -> BTreeMap<String, Uses> {
    let mut index: BTreeMap<String, Uses> = BTreeMap::new();
    if let Ok(text) = std::fs::read_to_string(loaded.root.join("calc.yaml"))
        && let Ok(calc) = decyra_model::data_file::parse("calc.yaml", &text)
        && let Some(entries) = calc["formula_sets"][&loaded.set]["set"].as_array()
    {
        walk(entries, "calc.yaml", &loaded.set, &text, &mut index);
    }
    for step in flow::flow(&loaded.root, &loaded.set).unwrap_or_default() {
        for file in &step.files {
            collect(&loaded.root, file, &step.id, &mut index);
        }
        // A block's results are set by the step, in its model file — not a
        // formula line; add them only where no formula line already set the name.
        let model = step.files.last().map_or("", String::as_str);
        for name in &step.produces {
            let uses = index.entry(name.clone()).or_default();
            if uses.sets.is_empty() {
                uses.sets.push(place(&step.id, model, None));
            }
        }
    }
    index
}

/// Records the sets and reads in one file (relative to the unit) for step `step`.
fn collect(root: &Path, file: &str, step: &str, index: &mut BTreeMap<String, Uses>) {
    let Ok(text) = std::fs::read_to_string(root.join(file)) else {
        return;
    };
    let Ok(Value::Array(items)) = decyra_model::data_file::parse(file, &text) else {
        return;
    };
    walk(&items, file, step, &text, index);
}

fn walk(items: &[Value], file: &str, step: &str, text: &str, index: &mut BTreeMap<String, Uses>) {
    for item in items {
        let Some(obj) = item.as_object() else {
            continue;
        };
        for (key, value) in obj {
            if (key == "scope" || key == "loop" || key == "each")
                && let Some(inner) = value.get("set").and_then(Value::as_array)
            {
                walk(inner, file, step, text, index);
            } else if (key == "then" || key == "else")
                && let Some(inner) = value.as_array()
            {
                walk(inner, file, step, text, index);
            } else if !STRUCTURAL.contains(&key.as_str()) {
                assign(key, value, file, step, text, index);
            }
        }
        for key in ["row", "rows"] {
            if let Some(targets) = item.get(key).and_then(Value::as_object) {
                for name in targets.keys() {
                    let line = line_of(text, name);
                    index
                        .entry(name.clone())
                        .or_default()
                        .sets
                        .push(place(step, file, line));
                }
            }
        }
    }
}

/// Records one `name: formula` assignment: the name set, each name the formula
/// reads, all at the assignment's line.
fn assign(
    key: &str,
    value: &Value,
    file: &str,
    step: &str,
    text: &str,
    index: &mut BTreeMap<String, Uses>,
) {
    let line = line_of(text, key);
    index
        .entry(key.to_owned())
        .or_default()
        .sets
        .push(place(step, file, line));
    for name in reads(value) {
        index
            .entry(name)
            .or_default()
            .reads
            .push(place(step, file, line));
    }
}

fn place(step: &str, file: &str, line: Option<usize>) -> Value {
    json!({"step": step, "file": file, "line": line})
}

/// The distinct places, in order (a name set or read several times at one line
/// is listed once; the line is best-effort for a name used more than once in a
/// file).
fn distinct(places: &[Value]) -> Vec<Value> {
    let mut seen = std::collections::BTreeSet::new();
    (places.iter())
        .filter(|p| seen.insert(p.to_string()))
        .cloned()
        .collect()
}

/// The bare names a formula value reads (`in.<field>` as the field).
fn reads(value: &Value) -> Vec<String> {
    let Some(text) = value.as_str() else {
        return Vec::new();
    };
    let Ok(expr) = decyra_calc::parser::parse(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    collect_reads(&expr, &mut out);
    out
}

fn collect_reads(expr: &decyra_calc::parser::Expr, out: &mut Vec<String>) {
    use decyra_calc::parser::Kind;
    match &expr.kind {
        Kind::Path(segs) => {
            if segs.first().map(String::as_str) == Some("in") {
                out.extend(segs.get(1).cloned());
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

/// The 1-based line where `name` is a key (`name:` or `- name:`), if found.
fn line_of(text: &str, name: &str) -> Option<usize> {
    let head = format!("{name}:");
    text.lines().enumerate().find_map(|(i, raw)| {
        let t = raw.trim_start();
        (t.starts_with(&head) || t.strip_prefix("- ").is_some_and(|r| r.starts_with(&head)))
            .then_some(i + 1)
    })
}
