//! `check`: the problems and warnings of a unit, each with file, line,
//! column, severity, code and text. Authoring problems (a broken YAML or
//! model file, an unknown reference) come with their own position; a formula
//! that does not compile is found when the unit is built, and located in the
//! source here.

use std::path::Path;

use decyra_model::Diagnostic;
use serde_json::{Value, json};

use super::Loaded;

/// `{problems: [...]}` of a loaded unit: the authoring warnings, plus the
/// formula compile error (with file, line and column) when the unit does not
/// build.
pub(super) fn check(loaded: &Loaded) -> Value {
    let mut problems = problems_list(&[], &loaded.compiled.warnings);
    if let Err(message) = &loaded.unit {
        problems.insert(0, formula_problem(&loaded.root, message));
    } else if let Ok(unit) = &loaded.unit {
        let interface = unit.interface();
        let inputs = input_names(&loaded.root);
        let types: Vec<String> = interface.types.keys().cloned().collect();
        problems.extend(super::names::warnings(
            &loaded.root,
            &loaded.set,
            &inputs,
            &types,
        ));
        problems.extend(super::types::undeclared(&loaded.root, interface));
    }
    json!({ "problems": problems })
}

/// The unit's declared input names (`inputs.yaml` keys, or a list of names).
fn input_names(root: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(root.join("inputs.yaml")) else {
        return Vec::new();
    };
    match decyra_model::data_file::parse("inputs.yaml", &text) {
        Ok(Value::Object(map)) => map.keys().cloned().collect(),
        Ok(Value::Array(items)) => items
            .iter()
            .filter_map(|i| i.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

/// `{problems: [...]}` from load errors (severity `error`) and warnings
/// (severity `warning`), each `{file, line, column, severity, code, message}`.
pub(super) fn problems_value(errors: &[Diagnostic], warnings: &[Diagnostic]) -> Value {
    json!({ "problems": problems_list(errors, warnings) })
}

fn problems_list(errors: &[Diagnostic], warnings: &[Diagnostic]) -> Vec<Value> {
    let one = |d: &Diagnostic, severity: &str| {
        let (line, column) = d.position.as_ref().map_or((0, 0), |p| (p.line, p.column));
        json!({
            "file": d.file.clone().unwrap_or_else(|| d.at.clone()),
            "line": line,
            "column": column,
            "severity": severity,
            "code": format!("{:?}", d.code),
            "message": d.message,
        })
    };
    (errors.iter().map(|d| one(d, "error")))
        .chain(warnings.iter().map(|d| one(d, "warning")))
        .collect()
}

/// A problem for a formula that does not compile: the message as calc gives
/// it, a stable code, and the file, line and column located from the entry
/// name and column the message names (best effort; the fields are left out
/// when not found).
pub(super) fn formula_problem(root: &Path, message: &str) -> Value {
    let column = after(message, "column ")
        .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|n| n.parse::<usize>().ok());
    let entry = between(message, "'", "'");
    let (file, line) = entry
        .and_then(|name| locate(root, name))
        .map_or((Value::Null, Value::Null), |(f, l)| (json!(f), json!(l)));
    let mut problem = json!({
        "severity": "error",
        "code": "formula",
        "message": message,
        "file": file,
        "line": line,
    });
    if let Some(column) = column {
        problem["column"] = json!(column);
    }
    problem
}

/// A located place: a file (relative to the unit) and a 1-based line.
type Place = Option<(String, usize)>;

/// The file (relative to the unit) and 1-based line where a set entry `name`
/// is written, scanning the unit's YAML files. A set entry (`- name:`) wins
/// over a bare `name:` (e.g. a type declaration of the same name).
fn locate(root: &Path, name: &str) -> Place {
    let head = format!("{name}:");
    let (mut entry, mut bare): (Place, Place) = (None, None);
    visit(root, root, &mut |rel, text| {
        for (i, raw) in text.lines().enumerate() {
            let trimmed = raw.trim_start();
            if entry.is_none() && trimmed.starts_with("- ") && trimmed[2..].starts_with(&head) {
                entry = Some((rel.to_owned(), i + 1));
            } else if bare.is_none() && trimmed.starts_with(&head) {
                bare = Some((rel.to_owned(), i + 1));
            }
        }
    });
    entry.or(bare)
}

/// Calls `f(relative_path, text)` for each `.yaml` file under `dir`.
fn visit(base: &Path, dir: &Path, f: &mut dyn FnMut(&str, &str)) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            visit(base, &path, f);
        } else if path.extension().is_some_and(|e| e == "yaml" || e == "yml")
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            let rel = path.strip_prefix(base).unwrap_or(&path);
            f(&rel.to_string_lossy(), &text);
        }
    }
}

/// The text after the first `marker`, if present.
fn after<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    text.split_once(marker).map(|(_, rest)| rest)
}

/// The text between the first `open` and the next `close` after it.
fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    after(text, open).and_then(|rest| rest.split_once(close).map(|(inner, _)| inner))
}
