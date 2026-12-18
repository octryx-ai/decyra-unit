use crate::native::Files;
use decyra_calc::native::Project;
use decyra_models::block::Block;
use decyra_values::DecyraValue as V;
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
pub(crate) type Models = BTreeMap<String, Arc<Block>>;
type Calls = Vec<(String, V)>;
thread_local! {
 static NOTES:RefCell<Option<Calls>>=const{RefCell::new(None)};
}
pub(crate) fn noting<T>(run: impl FnOnce() -> T) -> (T, Calls) {
    let previous = NOTES.replace(Some(Vec::new()));
    let result = run();
    (result, NOTES.replace(previous).unwrap_or_default())
}

#[derive(Default)]
pub struct Linked {
    pub project: Project,
    pub models: Models,
    pub reads: BTreeMap<String, BTreeSet<String>>,
}
impl Linked {
    pub fn of(files: &Files, docs: &[Value]) -> Result<Self, String> {
        let mut linked = Self::default();
        for path in files.keys().filter(|p| decyra_calc::is_library(p)) {
            linked
                .project
                .add_library(&decyra_model::data_file::parse(path, &files[path])?)?;
        }
        for doc in docs
            .iter()
            .filter(|d| d["kind"] == "Models" || d["kind"] == "Script")
        {
            let Some(blocks) = doc["spec"]["blocks"].as_object() else {
                continue;
            };
            for (name, entry) in blocks {
                let block = entry
                    .as_object()
                    .filter(|b| b.len() == 1)
                    .ok_or("invalid block")?;
                let (kind, settings) = block.iter().next().ok_or("missing kind")?;
                if matches!(kind.as_str(), "classify" | "matrix_filter" | "fuzzy") {
                    linked.add(files, name, kind, settings)?;
                }
            }
        }
        Ok(linked)
    }
    fn add(
        &mut self,
        files: &Files,
        name: &str,
        kind: &str,
        settings: &Value,
    ) -> Result<(), String> {
        let reads = RefCell::new(BTreeSet::new());
        let read = |path: &str| {
            reads.borrow_mut().insert(path.to_owned());
            decyra_model::data_file::parse(
                path,
                files
                    .get(path)
                    .ok_or_else(|| format!("missing document '{path}'"))?,
            )
        };
        let model = Arc::new(
            Block::new(kind, settings.as_object().ok_or("invalid settings")?, &read)
                .map_err(|e| format!("block '{name}': {e}"))?,
        );
        self.reads.insert(name.into(), reads.into_inner());
        self.models.insert(name.into(), model.clone());
        let key = name.to_owned();
        self.project.register(
            name,
            model.ports(),
            Arc::new(move |v| {
                NOTES.with_borrow_mut(|notes| {
                    if let Some(calls) = notes {
                        calls.push((key.clone(), v.clone()));
                    }
                });
                model.evaluate(v)
            }),
        )
    }
}
