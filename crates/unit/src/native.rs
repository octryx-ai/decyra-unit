use crate::{
    Interface,
    around::Around,
    blocks::{Linked, Models},
    bundle, feeds_in,
    package::{self, Slice},
};
use decyra_calc::native::Program;
use serde_json::{Map, Value};
use std::{collections::BTreeMap, path::Path};
pub(super) type Files = BTreeMap<String, String>;

pub struct Unit {
    program: Program,
    pub(super) full: Option<Program>,
    stream: Option<String>,
    around: Result<Around, String>,
    pub(super) files: Files,
    pub(super) models: Models,
    interface: Interface,
}

impl Unit {
    pub fn load(root: &Path, set: &str) -> Result<Self, String> {
        Self::source(root, set, false).map(|(unit, _)| unit)
    }
    pub(crate) fn compile(root: &Path, set: &str) -> Result<(Self, Slice), String> {
        let (unit, slice) = Self::source(root, set, true)?;
        Ok((unit, slice.ok_or("missing compiled package")?))
    }
    fn source(root: &Path, set: &str, export: bool) -> Result<(Self, Option<Slice>), String> {
        let source = if decyra_authoring::is_unit(root) {
            decyra_authoring::compile_unit(root)
        } else {
            decyra_authoring::compile(root, None)
        };
        let compiled = source.map_err(|errors| {
            errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        })?;
        let files = bundle::files(root, &compiled);
        let docs: Vec<_> = bundle::resources(&files).collect();
        let steps = compiled
            .lines
            .sets
            .get(set)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("no step of the solution runs the formula set '{set}'"))?;
        let runs = |(p, s): &&(String, String)| Around::of(&docs, p, s).is_ok();
        let (pipeline, step) = steps
            .iter()
            .find(|pair| runs(pair) && feeds_in(&docs, &pair.0, &pair.1))
            .or_else(|| steps.iter().find(runs))
            .unwrap_or(&steps[0]);
        let linked = Linked::of(&files, &docs)?;
        let unit = Self::assemble(files, &docs, pipeline, step, &linked, None)?;
        let slice = if export {
            Some(unit.slice(docs, pipeline, step, &linked)?)
        } else {
            None
        };
        Ok((unit, slice))
    }
    fn slice(
        &self,
        mut docs: Vec<Value>,
        pipeline: &str,
        step: &str,
        linked: &Linked,
    ) -> Result<Slice, String> {
        let names = self.program.used_blocks();
        let reads = names
            .iter()
            .filter_map(|n| linked.reads.get(n))
            .flatten()
            .cloned()
            .collect();
        docs.retain_mut(|doc| {
            if doc["kind"] != "Models" && doc["kind"] != "Script" {
                return true;
            }
            let Some(blocks) = doc["spec"]["blocks"].as_object_mut() else {
                return false;
            };
            blocks.retain(|name, _| names.contains(name));
            if blocks.is_empty() {
                return false;
            }
            let blocks = std::mem::take(blocks);
            *doc = serde_json::json!({"kind":"Models","spec":{"blocks":blocks}});
            true
        });
        Ok(Slice::of(
            &self.files,
            &docs,
            (pipeline, step),
            &reads,
            self.program.encode()?,
        ))
    }
    fn assemble(
        files: Files,
        docs: &[Value],
        pipeline: &str,
        step: &str,
        linked: &Linked,
        image: Option<&str>,
    ) -> Result<Self, String> {
        let config = bundle::settings(bundle::step(docs, pipeline, step)?);
        let interface = crate::interface(&config);
        let stream = config
            .get("bind")
            .and_then(|b| b.get("stream"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let project = &linked.project;
        let (program, full) = if let Some(image) = image {
            (project.decode(image)?, None)
        } else {
            let read = |path: &str| {
                files
                    .get(path)
                    .cloned()
                    .ok_or_else(|| format!("missing file '{path}'"))
            };
            let program = project.compile(&Value::Object(config.clone()), &read)?;
            let mut all = config;
            all.remove("outputs");
            all.remove("local");
            (program, project.compile(&Value::Object(all), &read).ok())
        };
        Ok(Self {
            program,
            full,
            stream,
            around: Around::of(docs, pipeline, step),
            files,
            models: linked.models.clone(),
            interface,
        })
    }
    pub fn load_package(path: &Path, public_key: &[u8]) -> Result<Self, String> {
        Self::load_bytes(&std::fs::read(path).map_err(|e| e.to_string())?, public_key)
    }
    pub(crate) fn load_bytes(bytes: &[u8], key: &[u8]) -> Result<Self, String> {
        let (manifest, mut files) = package::open(bytes, key)?;
        let image = files
            .remove(package::PROGRAM)
            .ok_or("missing compiled instructions")?;
        let docs: Vec<_> = bundle::resources(&files).collect();
        let linked = Linked::of(&files, &docs)?;
        let mut unit = Self::assemble(
            files,
            &docs,
            &manifest.pipeline,
            &manifest.step,
            &linked,
            Some(&image),
        )?;
        unit.interface =
            crate::interface(manifest.interface.as_object().ok_or("invalid interface")?);
        Ok(unit)
    }
    pub fn interface(&self) -> &Interface {
        &self.interface
    }
    pub fn steps(&self) -> Vec<(String, String)> {
        self.around
            .as_ref()
            .map_or_else(|_| Vec::new(), Around::step_kinds)
    }
    pub fn run_stream(&self, event: &Value, stream: &Value, now: i64) -> Result<Value, String> {
        self.around
            .as_ref()
            .map_err(Clone::clone)?
            .run(&self.files, (event, stream), &|n| {
                self.program.run(event, n, now)
            })
    }
    pub fn run_stream_nodes(
        &self,
        event: &Value,
        stream: &Value,
        now: i64,
    ) -> Result<Map<String, Value>, String> {
        self.around
            .as_ref()
            .map_err(Clone::clone)?
            .run_nodes(&self.files, (event, stream), &|n| {
                self.program.run(event, n, now)
            })
            .map(|(n, _)| n)
    }
    pub fn run(&self, event: &Value, stream: &Value, now: i64) -> Result<Value, String> {
        let mut nodes = Map::new();
        if let Some(name) = &self.stream {
            nodes.insert(name.clone(), stream.clone());
        }
        self.program.run(event, &nodes, now)
    }
    pub fn full_record(&self, event: &Value, stream: &Value, now: i64) -> Result<Value, String> {
        let around = self.around.as_ref().map_err(Clone::clone)?;
        let program = self.full.as_ref().unwrap_or(&self.program);
        let (nodes, _) = around.run_nodes(&self.files, (event, stream), &|n| {
            program.run(event, n, now)
        })?;
        nodes
            .get(around.unit_node())
            .cloned()
            .ok_or_else(|| "missing unit result".into())
    }
}
