//! Compile ordered stream steps into processors. Each step reads the previous result.

use serde_json::{Map, Value, json};

mod forms;
mod formula_step;
mod io;
pub(crate) mod lock;
mod parallel;
mod procs;
mod resource_step;
mod switch;

use forms::rename_value;
pub(crate) use procs::{of_steps, resource_procs, with_stream};

/// Map operations a step may carry on its own.
pub(crate) const MAP_OPS: [&str; 8] = [
    "drop",
    "dropEmpty",
    "keep",
    "rename",
    "renameAll",
    "copy",
    "set",
    "default",
];

/// Lowered retains the source path for diagnostics.
pub(crate) struct Lowered {
    pub proc: Value,
    pub path: Vec<Place>,
    /// The lanes of a `parallel` step (its `proc` an empty `branch`).
    pub lanes: Vec<Vec<Lowered>>,
}

#[derive(Clone)]
pub(crate) enum Place {
    Key(String),
    Index(usize),
}

/// Bind the stream only when the formula reads it.
pub(crate) fn reads_stream(value: &Value) -> bool {
    match value {
        Value::String(text) => {
            decyra_model::steps::formula_reads(text, &|n| n == "stream").contains("stream")
        }
        Value::Array(items) => items.iter().any(reads_stream),
        Value::Object(map) => map.values().any(reads_stream),
        _ => false,
    }
}

/// `blank` and `local` beside a formula step, taken off the step.
fn modifiers(main: &mut Map<String, Value>) -> Result<(Blank, Option<Value>), String> {
    let blank = main.remove("blank");
    let into_stream =
        (main.values()).any(|v| v.get("into").and_then(Value::as_str) == Some("stream"));
    let local = main.remove("local");
    if local.is_some() && !matches!(main.get("formula"), Some(Value::Array(_))) {
        return Err("`local` belongs to a formula step written here (`formula: [entries]`)".into());
    }
    let formula = main.contains_key("formula") || main.contains_key("record");
    let blank = match blank.as_ref().map(Value::as_str) {
        None => Blank::Write,
        Some(Some("remove")) if formula => Blank::Remove,
        Some(Some("skip")) if into_stream => Blank::Skip,
        Some(_) if formula => {
            return Err("blank: `remove` (a blank result removes the field)".into());
        }
        Some(_) if into_stream => {
            return Err("blank: `skip` (a blank field leaves the stream's)".into());
        }
        Some(_) => {
            return Err(
                "`blank` belongs to a formula or record step, or a step `into: stream`".into(),
            );
        }
    };
    Ok((blank, local))
}

/// What a blank field of a step's result does to the stream.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Blank {
    Write,
    /// `blank: remove` on a formula or record step: removes the field.
    Remove,
    /// `blank: skip` on a step `into: stream`: leaves the field.
    Skip,
}

/// The step name a resource label gives its result (`-` → `_`).
pub(crate) fn result_name(label: &str) -> String {
    label.split('@').next().unwrap_or(label).replace('-', "_")
}

pub(super) struct Lower {
    pub(super) ns: String,
    pub(super) n: usize,
    pub(super) cur: String,
    pub(super) out: Vec<Lowered>,
}

/// Compile steps and optionally name the final result.
pub(crate) fn lower(
    steps: &Value,
    ns: &str,
    start: &str,
    end: Option<&str>,
) -> Result<Vec<Lowered>, String> {
    let list = steps.as_array().ok_or("steps: expected a list")?;
    let mut l = Lower {
        ns: ns.to_owned(),
        n: 0,
        cur: start.to_owned(),
        out: Vec::new(),
    };
    l.list(list, &[], None)?;
    if let Some(end) = end {
        l.finish(end, start);
    }
    Ok(l.out)
}

impl Lower {
    pub(super) fn name(&mut self) -> String {
        self.n += 1;
        format!("{}__{}", self.ns, self.n)
    }

    pub(super) fn list(
        &mut self,
        steps: &[Value],
        path: &[Place],
        when: Option<&str>,
    ) -> Result<(), String> {
        for (i, step) in steps.iter().enumerate() {
            let mut here = path.to_vec();
            here.push(Place::Index(i));
            self.step(step, &here, when)
                .map_err(|e| format!("steps[{i}]: {e}"))?;
        }
        Ok(())
    }

    pub(super) fn push(&mut self, proc: Value, path: &[Place]) {
        self.out.push(Lowered {
            proc,
            path: path.to_vec(),
            lanes: Vec::new(),
        });
    }

    /// Wrap an input event before binding it as a step.
    pub(super) fn bindable(&mut self, path: &[Place]) -> String {
        if self.cur == "event" {
            self.stream_map(&mut Map::new(), path, None);
        }
        self.cur.clone()
    }

    /// `stream` in a text as the current version.
    pub(super) fn here(&self) -> impl Fn(&str) -> Option<String> + '_ {
        move |n: &str| (n == "stream").then(|| self.cur.clone())
    }

    fn step(&mut self, step: &Value, path: &[Place], when: Option<&str>) -> Result<(), String> {
        let map = step.as_object().ok_or("a step is a mapping")?;
        if map.contains_key("then") {
            return self.branch(map, path, when);
        }
        if map.contains_key("cases") {
            return self.switch(map, path, when);
        }
        if let (1, Some(lanes)) = (map.len(), map.get("parallel")) {
            return self.parallel(lanes, path, when);
        }
        if map.keys().all(|k| MAP_OPS.contains(&k.as_str())) {
            let mut body = map.clone();
            self.stream_map(&mut body, path, when);
            return Ok(());
        }
        let mut main = map.clone();
        let (blank, local) = modifiers(&mut main)?;
        let (1, Some((key, value))) = (main.len(), main.iter().next()) else {
            return Err("a step has one main key (or only map operations)".into());
        };
        match key.as_str() {
            "resource" | "calc" => self.resource(value, path, when),
            "calc_set" => self.calc_set(value, path, when),
            "lock" => self.lock(value, path, when),
            "formula" | "record" => {
                let remove = blank == Blank::Remove;
                self.formula(key, value, (path, remove, local.as_ref()), when)
            }
            "merge" => {
                let mut body = Map::new();
                body.insert("merge".into(), value.clone());
                self.stream_map(&mut body, path, when);
                Ok(())
            }
            _ => self.block(key, value, (path, blank == Blank::Skip), when),
        }
    }

    /// One `map` from the current version: the next version.
    pub(super) fn stream_map(
        &mut self,
        body: &mut Map<String, Value>,
        path: &[Place],
        when: Option<&str>,
    ) {
        let name = self.name();
        body.insert("name".into(), json!(name));
        body.insert("from".into(), json!(self.cur));
        if let Some(Value::Object(set)) = body.get_mut("set") {
            for v in set.values_mut() {
                rename_value(v, &self.here());
            }
        }
        if let Some(w) = when {
            body.insert("if".into(), json!(w));
        }
        self.push(json!({"map": body}), path);
        self.cur = name;
    }

    /// Only rename the final map. Earlier names may still be referenced.
    fn finish(&mut self, end: &str, start: &str) {
        let last = (self.out.last_mut()).and_then(|l| {
            let body = l.proc.get_mut("map")?;
            (body.get("name").and_then(Value::as_str) == Some(self.cur.as_str())).then_some(body)
        });
        match last {
            Some(body) if self.cur != start => body["name"] = json!(end),
            _ => {
                let mut proc = json!({"map": {"name": end, "from": self.cur}});
                // Preserve blank input when the previous step did not run.
                if self.cur == start {
                    proc["map"]["if"] = json!(format!("{start} != ()"));
                }
                self.out.push(Lowered {
                    proc,
                    path: Vec::new(),
                    lanes: Vec::new(),
                });
            }
        }
        end.clone_into(&mut self.cur);
    }
}
