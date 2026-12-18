//! `describe`: the unit header, its flow (steps mapped to their folders), and
//! its interface (inputs and outputs with a worded type and stream name).

use serde_json::{Value, json};

use super::{Loaded, flow, types::Types};

/// `{unit: {...}, steps: [...], inputs: [...], outputs: [...]}`.
pub(super) fn describe(loaded: &Loaded) -> Value {
    let unit = match loaded.unit() {
        Ok(unit) => unit,
        Err(problems) => return problems,
    };
    let steps = flow::flow(&loaded.root, &loaded.set).map_or_else(
        || compiled_flow(unit),
        |f| f.iter().map(step_json).collect(),
    );
    let interface = unit.interface();
    let types = Types::of(&loaded.root, interface);
    let outputs: Vec<Value> = (interface.outputs.iter())
        .map(|name| json!({"name": name, "type": types.worded(name)}))
        .collect();
    let inputs = super::types::inputs(&loaded.root, &types).unwrap_or_else(|| {
        (interface.inputs.iter())
            .map(|n| json!({"name": n}))
            .collect()
    });
    let unit_meta = unit_meta(loaded, &steps, &inputs, &outputs);
    json!({
        "unit": unit_meta,
        "steps": steps,
        "inputs": inputs,
        "outputs": outputs,
    })
}

/// The unit header: set, resource name, worded title, heading/description
/// (from `calc.yaml`'s leading comment, an explicit key winning), version, counts.
fn unit_meta(loaded: &Loaded, steps: &[Value], inputs: &[Value], outputs: &[Value]) -> Value {
    let calc = std::fs::read_to_string(loaded.root.join("calc.yaml"))
        .ok()
        .and_then(|t| decyra_model::data_file::parse("calc.yaml", &t).ok())
        .unwrap_or(Value::Null);
    let resource = &calc["processor_resources"][0];
    let label = resource["label"].as_str();
    let (heading, comment) = flow::comment_of(&loaded.root, "calc.yaml");
    let title = (resource["title"].as_str().map(str::to_owned)).or_else(|| label.map(flow::worded));
    let description = resource["description"]
        .as_str()
        .map(str::to_owned)
        .or(comment);
    json!({
        "set": loaded.set,
        "name": label,
        "title": title,
        "heading": heading,
        "description": description,
        "version": resource.get("version"),
        "steps": steps.len(),
        "inputs": inputs.len(),
        "outputs": outputs.len(),
        "cases": loaded.cases.len(),
    })
}

/// One flow step as JSON.
fn step_json(step: &flow::Step) -> Value {
    json!({
        "id": step.id,
        "kind": step.kind,
        "title": step.title,
        "heading": step.heading,
        "description": step.description,
        "file": step.files.first(),
        "files": step.files,
    })
}

/// The flow from the compiled pipeline (a solution, or a unit without a
/// readable source): the content steps by their compiled node id.
fn compiled_flow(unit: &crate::Unit) -> Vec<Value> {
    (unit.steps().into_iter())
        .filter(|(id, kind)| !id.is_empty() && super::cases::is_content(kind))
        .map(|(id, kind)| json!({"id": id, "kind": flow_kind(&kind)}))
        .collect()
}

fn flow_kind(kind: &str) -> &'static str {
    match kind {
        "classify" => "classifier",
        "matrix_filter" => "filter",
        "fuzzy" => "rule set",
        "data" => "table step",
        _ => "formula step",
    }
}
