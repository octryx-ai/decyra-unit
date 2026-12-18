//! The unit's flow: the content steps of its set in run order, each mapped to
//! its `sequence/NN-…` folder, with kind, title, heading, description, files
//! and produced names. Read from `calc.yaml` and the step/model files, so
//! `describe` and `run` agree on the steps and their ids.

use std::path::Path;

use serde_json::Value;

/// One content step of the flow: its folder id, display kind, worded title, the
/// file's first comment line (heading) and the lines after it (description),
/// its files, and the names it adds to the record (`run`'s per-step values).
pub(super) struct Step {
    pub id: String,
    pub kind: &'static str,
    pub title: String,
    pub heading: Option<String>,
    pub description: Option<String>,
    pub files: Vec<String>,
    pub produces: Vec<String>,
    /// The model block the step runs (its name in `blocks:`), if it runs one.
    pub block: Option<String>,
}

/// The display kind of a block kind (or `None`: a formula step).
fn kind_of(block: Option<&str>) -> &'static str {
    match block {
        Some("classify") => "classifier",
        Some("matrix_filter") => "filter",
        Some("fuzzy") => "rule set",
        Some("data") => "table step",
        _ => "formula step",
    }
}

/// The flow of the set `set` of the unit at `root`; `None` when there is no
/// readable `calc.yaml` (a compiled solution).
pub(super) fn flow(root: &Path, set: &str) -> Option<Vec<Step>> {
    let text = std::fs::read_to_string(root.join("calc.yaml")).ok()?;
    let calc = decyra_model::data_file::parse("calc.yaml", &text).ok()?;
    let entries = calc["formula_sets"][set]["set"].as_array()?;
    let blocks = &calc["blocks"];
    let mut steps = Vec::new();
    for entry in entries {
        if let Some(name) = entry.get("block").and_then(Value::as_str)
            && let Some(mut step) = block_step(root, &blocks[name])
        {
            step.block = Some(name.to_owned());
            steps.push(step);
        } else if let Some(path) = entry.get("include").and_then(Value::as_str)
            && let Some(step) = include_step(root, path, blocks)
        {
            steps.push(step);
        }
    }
    Some(steps)
}

/// A step for a `- block: name` entry: its model's kind and produced names.
fn block_step(root: &Path, def: &Value) -> Option<Step> {
    let (kind, body) = def.as_object().and_then(|m| m.iter().next())?;
    let model = rel(body.get("model").and_then(Value::as_str)?);
    let folder = folder_of(&model)?;
    let names = super::produces::model_outputs(root, &model, kind);
    Some(step(root, &folder, kind_of(Some(kind)), vec![model], names))
}

/// An `- include: sequence/NN/step.yaml` step: a formula step, unless its file
/// runs a model block (then that model's kind, and both files).
fn include_step(root: &Path, path: &str, blocks: &Value) -> Option<Step> {
    let step_file = rel(path);
    let folder = folder_of(&step_file)?;
    let doc = read_yaml(root, &step_file);
    let mut names = Vec::new();
    if let Some(items) = doc.as_ref().and_then(Value::as_array) {
        super::produces::assigned_in(items, &mut names);
    }
    let block = doc.as_ref().and_then(block_name);
    if let Some(name) = &block
        && let Some((kind, body)) = blocks[&name].as_object().and_then(|m| m.iter().next())
    {
        let model = body.get("model").and_then(Value::as_str).map(rel);
        let mut files = vec![step_file];
        files.extend(model.clone());
        if let Some(m) = &model {
            names.extend(super::produces::model_outputs(root, m, kind));
        }
        let mut step = step(root, &folder, kind_of(Some(kind)), files, names);
        step.block = block;
        return Some(step);
    }
    Some(step(root, &folder, "formula step", vec![step_file], names))
}

/// Builds a step with its title (from the folder), and heading/description
/// (from the main file's leading comment, or explicit keys of a model file).
fn step(
    root: &Path,
    folder: &str,
    kind: &'static str,
    files: Vec<String>,
    produces: Vec<String>,
) -> Step {
    let main = files.first().cloned().unwrap_or_default();
    let (mut heading, mut description) = comment_of(root, &main);
    for file in &files {
        if let Some(doc) = read_yaml(root, file) {
            if let Some(t) = doc.get("title").and_then(Value::as_str) {
                heading = Some(t.to_owned());
            }
            if let Some(d) = doc.get("description").and_then(Value::as_str) {
                description = Some(d.to_owned());
            }
        }
    }
    Step {
        id: folder.to_owned(),
        kind,
        title: worded(folder),
        heading,
        description,
        files,
        produces,
        block: None,
    }
}

/// The folder name worded (`05-history-and-profile-counts` → `History and profile counts`).
pub(super) fn worded(folder: &str) -> String {
    let rest = folder.split_once('-').map_or(folder, |(head, tail)| {
        if head.chars().all(|c| c.is_ascii_digit()) {
            tail
        } else {
            folder
        }
    });
    let spaced = rest.replace('-', " ");
    let mut chars = spaced.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + chars.as_str()
    })
}

/// The `sequence/NN-name` folder of a path.
fn folder_of(path: &str) -> Option<String> {
    let rest = path.strip_prefix("sequence/")?;
    rest.split('/')
        .next()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// A path without its `./` prefix or `#…` pointer.
fn rel(text: &str) -> String {
    text.trim_start_matches("./")
        .split('#')
        .next()
        .unwrap_or(text)
        .to_owned()
}

fn read_yaml(root: &Path, rel: &str) -> Option<Value> {
    let text = std::fs::read_to_string(root.join(rel)).ok()?;
    decyra_model::data_file::parse(rel, &text).ok()
}

/// The `block:` a step file runs, if it is a single-block step file.
fn block_name(doc: &Value) -> Option<String> {
    doc.as_array()?
        .iter()
        .find_map(|e| e.get("block").and_then(Value::as_str))
        .map(str::to_owned)
}

/// The file's leading `#` comment: first line the heading, the rest the description.
pub(super) fn comment_of(root: &Path, rel: &str) -> (Option<String>, Option<String>) {
    let Ok(text) = std::fs::read_to_string(root.join(rel)) else {
        return (None, None);
    };
    let mut lines = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix('#') {
            let rest = rest.trim();
            if rest.is_empty() {
                if !lines.is_empty() {
                    break;
                }
            } else {
                lines.push(rest.to_owned());
            }
        } else if trimmed.is_empty() {
            if !lines.is_empty() {
                break;
            }
        } else {
            break;
        }
    }
    if lines.is_empty() {
        return (None, None);
    }
    let heading = lines.remove(0);
    let description = lines.join(" ");
    (
        Some(heading),
        (!description.is_empty()).then_some(description),
    )
}
