//! Resolve profile types stored in lookup tables.

use std::collections::BTreeSet;
use std::rc::Rc;

use serde_json::Value;

use crate::producers::{Known, Producer, Scope};

/// The largest file read for its types.
const LIMIT: u64 = 1 << 20;

/// How deep the values of a field are looked at.
const DEPTH: usize = 4;

/// Find matching profile types among table values.
pub(crate) fn types(
    known: &Known,
    scope: &Scope,
    step: &str,
    field: &str,
    types: &[String],
) -> Option<Vec<String>> {
    let Some(Producer::Data(file)) = scope.get(step) else {
        return None;
    };
    if file.contains("${") {
        return None;
    }
    let value = read(known, file)?;
    let mut at = &*value;
    for seg in field.split('.').filter(|s| !s.is_empty()) {
        at = at.get(seg)?;
    }
    let mut found = BTreeSet::new();
    collect(at, 0, &mut found);
    Some(
        (types.iter())
            .filter(|t| found.contains(t.as_str()))
            .cloned()
            .collect(),
    )
}

/// The parsed file `file` of the solution, read once.
fn read(known: &Known, file: &str) -> Option<Rc<Value>> {
    if let Some(found) = known.tables.borrow().get(file) {
        return found.clone();
    }
    let path = known.parsed.root.join(file);
    let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= LIMIT);
    let value = small
        .then(|| known.data(file))
        .flatten()
        .and_then(|text| decyra_model::data_file::parse(file, &text).ok())
        .map(Rc::new);
    (known.tables.borrow_mut()).insert(file.to_owned(), value.clone());
    value
}

/// The texts of `value`: strings, and the keys of objects.
fn collect<'v>(value: &'v Value, depth: usize, out: &mut BTreeSet<&'v str>) {
    if depth > DEPTH {
        return;
    }
    match value {
        Value::String(text) => {
            out.insert(text);
        }
        Value::Array(items) => items.iter().for_each(|v| collect(v, depth + 1, out)),
        Value::Object(map) => {
            for (key, v) in map {
                out.insert(key);
                collect(v, depth + 1, out);
            }
        }
        _ => {}
    }
}
