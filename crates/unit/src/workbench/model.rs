//! `model`: one step as a view draws it, without running a case. A formula
//! step gives its entries (name, formula, the conditions and loops around
//! it); a classifier, a filter and a rule set give the model as a reader
//! sees it (`decyra_models::view`: rows, filters, terms with their curves,
//! rules). Every element says where it is written: a file relative to the
//! unit and a YAML path, so a view can jump to it and change it.

use serde_json::{Map, Value, json};

use super::{Loaded, flow};

mod entries;
mod places;

/// `model --step <id>`: the step's model, or an error naming what is missing.
pub(super) fn model(loaded: &Loaded, step: Option<&str>) -> Value {
    let Some(steps) = flow::flow(&loaded.root, &loaded.set) else {
        return error("no-source", "the unit has no readable calc.yaml");
    };
    let Some(id) = step else {
        return error(
            "usage",
            "model needs a step: --step <id> (ids: see describe)",
        );
    };
    let Some(step) = steps.iter().find(|s| s.id == id) else {
        return error("unknown-step", &format!("the unit has no step '{id}'"));
    };
    let mut out = Map::new();
    out.insert("step".into(), json!(step.id));
    out.insert("kind".into(), json!(step.kind));
    out.insert("title".into(), json!(step.title));
    out.insert("heading".into(), json!(step.heading));
    out.insert("description".into(), json!(step.description));
    out.insert("files".into(), json!(step.files));
    if let Some(file) = step.files.iter().find(|f| !is_model(step, f)) {
        out.insert("entries".into(), json!(entries::of(&loaded.root, file)));
    }
    if let Some(kind) = block_kind(step.kind)
        && let Some(file) = step.files.last()
    {
        match block_view(loaded, kind, file) {
            Ok(view) => out.insert("model".into(), view),
            Err(e) => return error("model", &format!("step '{id}': {e}")),
        };
    }
    Value::Object(out)
}

fn error(code: &str, message: &str) -> Value {
    json!({"error": message, "code": code})
}

/// The block kind behind a step's display kind (none: a formula step).
fn block_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "classifier" => Some("classify"),
        "filter" => Some("matrix_filter"),
        "rule set" => Some("fuzzy"),
        _ => None,
    }
}

/// True for the model file of a model step (its last file).
fn is_model(step: &flow::Step, file: &str) -> bool {
    block_kind(step.kind).is_some() && step.files.last().is_some_and(|f| f == file)
}

/// The model of the block whose model file is `file`, with a place on every
/// element.
pub(super) fn block_view(loaded: &Loaded, kind: &str, file: &str) -> Result<Value, String> {
    let files = crate::bundle::files(&loaded.root, &loaded.compiled);
    let docs: Vec<Value> = crate::bundle::resources(&files).collect();
    let settings = (docs.iter())
        .filter(|d| d["kind"] == "Models" || d["kind"] == "Script")
        .filter_map(|d| d["spec"]["blocks"].as_object())
        .flat_map(Map::values)
        .filter_map(|block| block.get(kind)?.as_object())
        .find(|settings| model_file(settings) == Some(file))
        .ok_or_else(|| format!("no {kind} block reads '{file}'"))?;
    let documents = |path: &str| {
        let text = files
            .get(path)
            .ok_or_else(|| format!("no file '{path}' in the bundle"))?;
        decyra_model::data_file::parse(path, text).map_err(|e| format!("'{path}': {e}"))
    };
    let mut view = decyra_models::view(kind, settings, &documents)?;
    places::add(&loaded.root, file, kind, &mut view);
    Ok(view)
}

/// The file a block's `model: <file>#…` names.
fn model_file(settings: &Map<String, Value>) -> Option<&str> {
    let model = settings.get("model")?.as_str()?;
    Some(
        model
            .trim_start_matches("./")
            .split('#')
            .next()
            .unwrap_or(model),
    )
}
