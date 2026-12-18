//! The pipeline around a unit as the solution compiled it (a calculation
//! resource, its tests, a stream around it): the input, `data` files, the
//! maps that pick and rename the unit's inputs and outputs and merge them
//! back, and the unit, run without the processor; a `respond` step changes
//! no value. A step of another kind, a conditional step and other map
//! operations need the processor.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

/// Settings every compiled step may carry that change nothing here.
const IGNORED: [&str; 4] = ["name", "after", "authoredAt", "part"];
/// The map operations run here.
const MAP_OPS: [&str; 4] = ["from", "merge", "keep", "rename"];

/// The unit run on the values of the steps before it.
pub(crate) type RunUnit<'a> = &'a dyn Fn(&Map<String, Value>) -> Result<Value, String>;

/// The steps of one compiled pipeline: kind and settings.
pub(crate) struct Around {
    steps: Vec<(String, Map<String, Value>)>,
    unit: String,
}

/// Why a step of the pipeline cannot run here; `None` when it can.
fn unsupported(kind: &str, body: &Map<String, Value>, unit: &str) -> Option<String> {
    let name = body.get("name").and_then(Value::as_str).unwrap_or_default();
    let own = |allowed: &[&str]| {
        body.keys()
            .find(|k| !IGNORED.contains(&k.as_str()) && !allowed.contains(&k.as_str()))
            .cloned()
    };
    let extra = match kind {
        "formula" if name == unit => None,
        // It answers with a value of the steps; it changes none.
        "respond" => None,
        "data" => own(&["file", "fields"]),
        "map" => own(&MAP_OPS),
        _ if name == "stream" => None,
        other => {
            return Some(format!(
                "step '{name}': a `{other}` step needs the processor"
            ));
        }
    };
    extra.map(|key| format!("step '{name}': `{key}` of a `{kind}` step needs the processor"))
}

impl Around {
    /// The steps of `pipeline` in the compiled `files`, if each runs here.
    pub(crate) fn of(docs: &[Value], pipeline: &str, unit: &str) -> Result<Self, String> {
        let named = |doc: &Value| doc["kind"] == "Pipeline" && doc["metadata"]["name"] == pipeline;
        let doc = (docs.iter())
            .find(|doc| named(doc))
            .ok_or_else(|| format!("no pipeline '{pipeline}'"))?;
        let mut steps = Vec::new();
        for step in doc["spec"]["steps"].as_array().into_iter().flatten() {
            let Some((kind, Value::Object(body))) = step.as_object().and_then(|s| s.iter().next())
            else {
                return Err(format!(
                    "pipeline '{pipeline}': a step that is no single block needs the processor"
                ));
            };
            if let Some(why) = unsupported(kind, body, unit) {
                return Err(format!("pipeline '{pipeline}': {why}"));
            }
            steps.push((kind.clone(), body.clone()));
        }
        Ok(Self {
            steps,
            unit: unit.to_owned(),
        })
    }

    /// The value of the last step for the input `event` (a step reads it as
    /// `event`) and `stream` (the value of a step named `stream`, as a test
    /// gives it); `unit` runs the unit on the values of the steps before it.
    pub(crate) fn run(
        &self,
        files: &BTreeMap<String, String>,
        io: (&Value, &Value),
        unit: RunUnit<'_>,
    ) -> Result<Value, String> {
        let (_, last) = self.run_nodes(files, io, unit)?;
        Ok(last)
    }

    /// As `run`, keeping the value of every step by name (for the workbench):
    /// the node map and the last step's value.
    pub(crate) fn run_nodes(
        &self,
        files: &BTreeMap<String, String>,
        (event, stream): (&Value, &Value),
        unit: RunUnit<'_>,
    ) -> Result<(Map<String, Value>, Value), String> {
        let (mut nodes, mut last) = (Map::new(), Value::Null);
        nodes.insert("event".into(), event.clone());
        for (kind, body) in self.steps.iter().filter(|(kind, _)| kind != "respond") {
            let name = body.get("name").and_then(Value::as_str).unwrap_or_default();
            let value = match kind.as_str() {
                "data" => data(body, files)?,
                "map" => map(body, &nodes),
                "formula" if name == self.unit => unit(&nodes)?,
                _ => stream.clone(),
            };
            nodes.insert(name.to_owned(), value.clone());
            last = value;
        }
        Ok((nodes, last))
    }

    /// The name of the node that runs the unit's set.
    pub(crate) fn unit_node(&self) -> &str {
        &self.unit
    }

    /// The step ids in run order, with their kind (`event` excluded).
    pub(crate) fn step_kinds(&self) -> Vec<(String, String)> {
        (self.steps.iter())
            .map(|(kind, body)| {
                let name = body.get("name").and_then(Value::as_str).unwrap_or_default();
                (name.to_owned(), kind.clone())
            })
            .collect()
    }
}

/// A `data` step: the file, or the named fields of it.
fn data(body: &Map<String, Value>, files: &BTreeMap<String, String>) -> Result<Value, String> {
    let path = body.get("file").and_then(Value::as_str).unwrap_or_default();
    let text = files
        .get(path)
        .ok_or_else(|| format!("data: no file '{path}'"))?;
    let value =
        decyra_model::data_file::parse(path, text).map_err(|e| format!("data '{path}': {e}"))?;
    let fields: Vec<&str> = body
        .get("fields")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if fields.is_empty() {
        return Ok(value);
    }
    let picked = fields
        .iter()
        .filter_map(|f| Some(((*f).to_owned(), value.get(*f)?.clone())));
    Ok(Value::Object(picked.collect()))
}

/// A `map` step: `from`, then `merge`, `keep`, `rename` (sources read first).
fn map(body: &Map<String, Value>, nodes: &Map<String, Value>) -> Value {
    let record = |name: &Value| {
        name.as_str()
            .and_then(|n| nodes.get(n))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    };
    let mut out = body.get("from").map_or_else(Map::new, record);
    for merged in body
        .get("merge")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        out.extend(record(merged));
    }
    if let Some(keep) = body.get("keep").and_then(Value::as_array) {
        out.retain(|k, _| keep.iter().any(|f| f == k));
    }
    if let Some(rename) = body.get("rename").and_then(Value::as_object) {
        let moved: Vec<(String, Value)> = (rename.iter())
            .filter_map(|(old, new)| Some((new.as_str()?.to_owned(), out.remove(old)?)))
            .collect();
        out.extend(moved);
    }
    Value::Object(out)
}
