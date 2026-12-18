//! `cases`, `run` and `what-if`: the unit's saved cases, their outputs and
//! the value of every step; a case run with some inputs replaced.

use serde_json::{Map, Value, json};

use super::{Loaded, flow, now_of};
use crate::Unit;

pub(super) use crate::bundle::saved;
/// Whether a step kind is content (shown in the flow), not plumbing.
pub(super) fn is_content(kind: &str) -> bool {
    matches!(
        kind,
        "formula" | "classify" | "matrix_filter" | "fuzzy" | "data"
    )
}

/// `{cases: [{id, inputs, expected}]}`.
pub(super) fn list(loaded: &Loaded) -> Value {
    let cases: Vec<Value> = (loaded.cases.iter())
        .map(|c| {
            json!({
                "id": c["name"],
                "inputs": case_inputs(c),
                "expected": c["expect"]["values"],
            })
        })
        .collect();
    json!({ "cases": cases })
}

/// `run`: one case (by id) or all; each `{case, outputs, equal, expected, steps}`.
pub(super) fn run(loaded: &Loaded, case: Option<&str>) -> Value {
    let unit = match loaded.unit() {
        Ok(unit) => unit,
        Err(problems) => return problems,
    };
    let chosen: Vec<&Value> = match case {
        Some(id) => loaded
            .cases
            .iter()
            .filter(|c| c["name"] == json!(id))
            .collect(),
        None => loaded.cases.iter().collect(),
    };
    if case.is_some() && chosen.is_empty() {
        return json!({"error": format!("no case '{}'", case.unwrap_or_default())});
    }
    let flow = super::flow::flow(&loaded.root, &loaded.set);
    // One case is told in detail (what happened inside each step); all cases
    // at once give values only.
    let results: Vec<Value> = (chosen.iter())
        .map(|c| one(unit, c, &Map::new(), flow.as_deref(), case.is_some()))
        .collect();
    json!({ "results": results })
}

/// `what-if`: a case (by id, else the first) run with `inputs` laid over its
/// payload; the same answer shape as one `run` result.
pub(super) fn what_if(loaded: &Loaded, case: Option<&str>, inputs: &Map<String, Value>) -> Value {
    let unit = match loaded.unit() {
        Ok(unit) => unit,
        Err(problems) => return problems,
    };
    let chosen = match case {
        Some(id) => loaded.cases.iter().find(|c| c["name"] == json!(id)),
        None => loaded.cases.first(),
    };
    let flow = super::flow::flow(&loaded.root, &loaded.set);
    match chosen {
        Some(c) => json!({ "results": [one(unit, c, inputs, flow.as_deref(), true)] }),
        None => json!({"error": "the unit has no saved case to vary; give --case"}),
    }
}

/// One case run (with `extra` laid over its payload): outputs, whether they
/// equal the expected, and the value of every step.
fn one(
    unit: &Unit,
    case: &Value,
    extra: &Map<String, Value>,
    flow: Option<&[flow::Step]>,
    detailed: bool,
) -> Value {
    // A closed unit is called with its input in the request body (the `event`),
    // and the entry stream lays it into the stream; a what-if lays its changed
    // inputs over the case's input.
    let mut input = case_inputs(case).as_object().cloned().unwrap_or_default();
    for (k, v) in extra {
        input.insert(k.clone(), v.clone());
    }
    let input = Value::Object(input);
    let nodes = match unit.run_stream_nodes(&input, &input, now_of(case)) {
        Ok(nodes) => nodes,
        Err(e) => return json!({"case": case["name"], "error": e}),
    };
    let record = final_record(unit, &nodes);
    let outputs = outputs_of(unit, &record);
    let expected = case["expect"]["values"].clone();
    let equal = extra.is_empty() && matches(&record, &expected);
    // The full record (every name the set assigns) gives each step its own
    // values; it falls back to the merged record when there is no full set.
    let (full, details) = if detailed {
        unit.details(&input, &input, now_of(case))
            .unwrap_or_else(|_| (record.clone(), Map::new()))
    } else {
        let full = unit.full_record(&input, &input, now_of(case));
        (full.unwrap_or_else(|_| record.clone()), Map::new())
    };
    let steps = step_values(unit, flow, &full, &nodes, &details);
    json!({
        "case": case["name"],
        "inputs": input,
        "outputs": outputs,
        "equal": equal,
        "expected": expected,
        "steps": steps,
    })
}

/// The per-step values of a run: keyed by the sequence/NN folder id (the same
/// ids `describe` gives), each the names that step sets, read from the full
/// record. Without a readable flow (a compiled solution) it falls back to the
/// compiled nodes.
fn step_values(
    unit: &Unit,
    flow: Option<&[flow::Step]>,
    full: &Value,
    nodes: &Map<String, Value>,
    details: &Map<String, Value>,
) -> Vec<Value> {
    if let Some(flow) = flow {
        // The full record holds a name's FINAL value. A name set in a later step
        // too would be wrong beside this one, so show it only on its last
        // producer (correct there); the value right after an earlier step needs
        // the snapshot hook.
        let mut last: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for (i, s) in flow.iter().enumerate() {
            for name in &s.produces {
                last.insert(name.as_str(), i);
            }
        }
        return (flow.iter().enumerate())
            .map(|(i, s)| {
                let values: Map<String, Value> = (s.produces.iter())
                    .filter(|n| last.get(n.as_str()) == Some(&i))
                    .filter_map(|n| Some((n.clone(), full.get(n)?.clone())))
                    .collect();
                let mut step = json!({"step": s.id, "values": values});
                if let Some(detail) = s.block.as_ref().and_then(|b| details.get(b)) {
                    step["detail"] = detail.clone();
                }
                step
            })
            .collect();
    }
    (unit.steps().into_iter())
        .filter(|(id, kind)| !id.is_empty() && is_content(kind))
        .map(|(id, _)| json!({"step": id, "values": nodes.get(&id)}))
        .collect()
}

/// The unit's final record: the last step whose value is an object (the merge
/// of the unit's outputs back into the stream).
fn final_record(unit: &Unit, nodes: &Map<String, Value>) -> Value {
    (unit.steps().into_iter().rev())
        .find_map(|(id, _)| nodes.get(&id).filter(|v| v.is_object()).cloned())
        .unwrap_or(Value::Null)
}

/// The unit's declared outputs, read from the final record.
fn outputs_of(unit: &Unit, record: &Value) -> Value {
    let names = &unit.interface().outputs;
    if names.is_empty() {
        return record.clone();
    }
    let picked = (names.iter())
        .filter_map(|n| Some((n.clone(), record.get(n)?.clone())))
        .collect::<Map<String, Value>>();
    Value::Object(picked)
}

/// Whether every expected field equals the final record's value. The expected
/// is grouped by the resource's label (`{order_score: {…}}`); the output fields
/// are merged into the record under their own names.
fn matches(record: &Value, expected: &Value) -> bool {
    let Some(expected) = expected.as_object() else {
        return true;
    };
    expected.values().all(|fields| {
        fields
            .as_object()
            .is_some_and(|fields| fields.iter().all(|(k, v)| record.get(k) == Some(v)))
    })
}

/// The inputs a case gives: its `given.stream` (where a closed unit reads
/// its inputs), else the `request.payload`.
fn case_inputs(case: &Value) -> Value {
    match &case["given"]["stream"] {
        Value::Null => case["request"]["payload"].clone(),
        stream => stream.clone(),
    }
}

pub(super) fn verify_package(loaded: &Loaded, package: &Unit) -> Result<(), Value> {
    let source = loaded.unit()?;
    for (i, case) in loaded.cases.iter().enumerate() {
        let input = case_inputs(case);
        let run = |unit: &Unit| {
            unit.run_stream_nodes(&input, &input, now_of(case))
                .map(|nodes| final_record(unit, &nodes))
                .map_err(|e| json!({"error": e, "caseNumber": i + 1}))
        };
        let expected = run(source)?;
        if !matches(&expected, &case["expect"]["values"]) {
            return Err(json!({"error": "Case differs from expected values", "caseNumber": i + 1}));
        }
        if run(package)? != expected {
            return Err(json!({"error": "Package differs from source", "caseNumber": i + 1}));
        }
    }
    Ok(())
}
