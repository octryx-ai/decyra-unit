//! A solution in a temporary folder, removed on drop.

use std::path::{Path, PathBuf};

use serde_json::Value;

pub struct Solution(pub PathBuf);

impl Solution {
    /// The files by path; `server.yaml` defaults to a minimal one.
    pub fn new(files: &[(&str, &str)]) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("decyra-authoring-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let solution = Self(dir);
        solution.write("server.yaml", "server: demo\n");
        for (path, text) in files {
            solution.write(path, text);
        }
        solution
    }

    pub fn write(&self, path: &str, text: &str) {
        let target = self.0.join(path);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(target, text).unwrap();
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// The compiled steps of `pipeline`: one JSON value per step line.
    pub fn steps(&self, pipeline: &str) -> Vec<Value> {
        let compiled =
            decyra_authoring::compile(self.path(), None).unwrap_or_else(|p| panic!("{p:?}"));
        let file = format!("decyra-compiled/streams/{pipeline}.yaml");
        let text = &compiled.files[&file];
        (text.lines())
            .filter_map(|l| l.strip_prefix("    - "))
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    /// The problems as `file:line code message`.
    pub fn problems(&self) -> Vec<String> {
        let found = decyra_authoring::compile(self.path(), None)
            .err()
            .unwrap_or_default();
        (found.iter())
            .map(|d| {
                let line = d.position.map_or(0, |p| p.line);
                format!(
                    "{}:{line} {} {}",
                    d.file.clone().unwrap_or_default(),
                    d.code,
                    d.message
                )
            })
            .collect()
    }
}

impl Drop for Solution {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `(block, name, after, if)` of a compiled step.
pub fn shape(step: &Value) -> (String, String, Value, Value) {
    let (block, body) = step.as_object().unwrap().iter().next().unwrap();
    let name = body["name"].as_str().unwrap_or(block).to_owned();
    (
        block.clone(),
        name,
        body.get("after").cloned().unwrap_or(Value::Null),
        body.get("if").cloned().unwrap_or(Value::Null),
    )
}
