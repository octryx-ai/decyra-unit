use serde_json::{Map, Value};

mod around;

#[path = "native/blocks.rs"]
mod blocks;
mod bundle;

mod native;

pub use native::Unit;
mod detail;
pub mod package;
pub mod workbench;

/// A unit's inputs and outputs, as `describe` reports them.
#[derive(Default)]
pub struct Interface {
    pub outputs: Vec<String>,
    pub types: Map<String, Value>,
    pub inputs: Vec<String>,
}

/// Whether the pipeline `pipeline` building the set as step `step` also has
/// the step that feeds the set's inputs (the `map` named by the formula's
/// `bind.in`); a bare pipeline without it would leave the set's `in` empty.
fn feeds_in(docs: &[Value], pipeline: &str, step: &str) -> bool {
    let Ok(config) = bundle::step(docs, pipeline, step) else {
        return false;
    };
    let Some(node) = (config.get("bind").and_then(|b| b.get("in"))).and_then(Value::as_str) else {
        return true;
    };
    around::Around::of(docs, pipeline, step)
        .is_ok_and(|around| around.step_kinds().iter().any(|(name, _)| name == node))
}

/// The interface of a compiled set step: its outputs, their declared types,
/// and the event fields its formulas read (`event.<field>`).
fn interface(config: &Map<String, Value>) -> Interface {
    let outputs = (config
        .get("outputs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten())
    .filter_map(Value::as_str)
    .map(str::to_owned)
    .collect();
    let types = config
        .get("types")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut inputs: Vec<String> = Vec::new();
    let text = config
        .get("set")
        .map_or_else(String::new, ToString::to_string);
    let mut rest = text.as_str();
    while let Some(pos) = rest.find("event.") {
        let after = &rest[pos + 6..];
        let end = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(after.len());
        let field = &after[..end];
        if !field.is_empty() && !inputs.iter().any(|f| f == field) {
            inputs.push(field.to_owned());
        }
        rest = &after[end..];
    }
    Interface {
        outputs,
        types,
        inputs,
    }
}
