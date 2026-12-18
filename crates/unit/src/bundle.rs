//! The compiled solution in memory: its files, the step that runs a set,
//! and the libraries of its scripts.

use std::collections::BTreeMap;

use std::path::Path;

use decyra_authoring::Compiled;
use serde_json::{Map, Value};

/// Settings of a compiled step that only the processor reads.
const ENGINE_ONLY: [&str; 6] = ["name", "after", "authoredAt", "part", "if", "onError"];

/// The generated files and the solution's files copied as they are (text only).
pub(crate) fn files(root: &Path, compiled: &Compiled) -> BTreeMap<String, String> {
    let mut files = compiled.files.clone();
    for path in &compiled.copies {
        let source = compiled
            .origins
            .get(path)
            .cloned()
            .unwrap_or_else(|| root.join(path));
        if let Ok(text) = std::fs::read_to_string(source) {
            files.entry(path.clone()).or_insert(text);
        }
    }
    files
}

/// The documents of the compiled resource files.
pub(crate) fn resources(files: &BTreeMap<String, String>) -> impl Iterator<Item = Value> + '_ {
    let compiled = files
        .iter()
        .filter(|(p, _)| p.starts_with("decyra-compiled/") && decyra_model::data_file::is_yaml(p));
    compiled.flat_map(|(path, text)| {
        let docs = text
            .split("\n---\n")
            .filter_map(|doc| decyra_model::data_file::parse(path, doc).ok());
        docs.collect::<Vec<_>>()
    })
}

/// The settings of the `formula` step `step` of pipeline `pipeline`.
pub(crate) fn step(
    docs: &[Value],
    pipeline: &str,
    step: &str,
) -> Result<Map<String, Value>, String> {
    let named = |doc: &Value| doc["kind"] == "Pipeline" && doc["metadata"]["name"] == pipeline;
    let found = (docs.iter())
        .filter(|doc| named(doc))
        .find_map(|doc| formula(&doc["spec"], step));
    found.ok_or_else(|| format!("pipeline '{pipeline}' has no formula step '{step}'"))
}

/// The settings of the formula step named `step` anywhere below `value`.
fn formula(value: &Value, step: &str) -> Option<Map<String, Value>> {
    match value {
        Value::Object(map) => {
            let own = map
                .get("formula")
                .and_then(Value::as_object)
                .filter(|f| f["name"] == step);
            own.cloned()
                .or_else(|| map.values().find_map(|v| formula(v, step)))
        }
        Value::Array(items) => items.iter().find_map(|v| formula(v, step)),
        _ => None,
    }
}

/// The step's settings without those only the processor reads.
pub(crate) fn settings(mut config: Map<String, Value>) -> Map<String, Value> {
    for key in ENGINE_ONLY {
        config.remove(key);
    }
    config
}

/// The saved cases of every test suite (`kind: TestSuite`) in the bundle's
/// files (compiled or copied), in order.
pub(crate) fn saved(files: &BTreeMap<String, String>) -> Vec<Value> {
    let mut out = Vec::new();
    for (path, text) in files
        .iter()
        .filter(|(p, _)| decyra_model::data_file::is_yaml(p))
    {
        for doc in text.split("\n---\n") {
            let Ok(value) = decyra_model::data_file::parse(path, doc) else {
                continue;
            };
            if value["kind"] == "TestSuite" {
                out.extend(
                    value["spec"]["cases"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default(),
                );
            }
        }
    }
    out
}

impl crate::Unit {
    /// Load a closed source unit and its saved cases for cross-build checks.
    pub fn for_check(root: &std::path::Path) -> Result<(Self, Vec<Value>), String> {
        let source = decyra_authoring::compile_unit(root)
            .map_err(|e| format!("{} authoring errors", e.len()))?;
        let set = source
            .lines
            .sets
            .iter()
            .find(|(_, s)| !s.is_empty())
            .ok_or("no calculation unit")?
            .0;
        let unit = Self::load(root, set)?;
        if unit.full.is_none() {
            return Err("no full record program".into());
        }
        let scripts = unit
            .files
            .iter()
            .filter(|(path, text)| {
                Path::new(path)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("rhai"))
                    && !matches!(text.trim(), "" | "()")
            })
            .count();
        if scripts > 0 {
            return Err(format!(
                "{scripts} nonempty script files require compatibility review"
            ));
        }
        let cases = saved(&unit.files);
        Ok((unit, cases))
    }
}
