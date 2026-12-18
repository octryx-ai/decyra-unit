//! One `POST /workbench` request to its status and answer: the unit from
//! the request's files or a named folder, the command on it, and the
//! status that says whether it was answered.

use std::path::PathBuf;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::super::{COMMANDS, Options, dispatch, overlay, version};
use super::Settings;
use super::cache::Cache;

/// The service's settings, its loaded units and an empty folder the files
/// of a request are laid over.
pub(super) struct State {
    pub settings: Settings,
    cache: Cache,
    empty: PathBuf,
}

impl State {
    pub(super) fn new(settings: Settings) -> Self {
        let empty = std::env::temp_dir().join("decyra-unit-empty");
        let _ = std::fs::create_dir_all(&empty);
        Self {
            settings,
            cache: Cache::default(),
            empty,
        }
    }

    /// `GET /health`: the service answers, which core it is, and a digest
    /// of the platform's function catalogue (two services with the same
    /// digest know the same functions).
    pub(super) fn health() -> Value {
        let catalogue = decyra_calc::catalog(&std::collections::BTreeMap::new())
            .ok()
            .map(|c| overlay::hex(&Sha256::digest(c.to_string().as_bytes())[..8]));
        let core = version();
        json!({"status": "ok", "version": core["version"], "commit": core["commit"],
               "catalogue": catalogue})
    }

    /// The status and the answer for a request body.
    pub(super) fn answer(&self, body: &[u8]) -> (u16, Value) {
        let Ok(Value::Object(request)) = serde_json::from_slice::<Value>(body) else {
            return (400, json!({"error": "the request is not a JSON object"}));
        };
        let id = request.get("id").cloned();
        let (status, mut answer) = self.run(&request);
        if let (Some(id), Some(object)) = (id, answer.as_object_mut()) {
            object.insert("id".into(), id);
        }
        (status, answer)
    }

    fn run(&self, request: &Map<String, Value>) -> (u16, Value) {
        let command = ["command", "cmd"]
            .iter()
            .find_map(|k| request.get(*k)?.as_str());
        let Some(command) = command.filter(|c| COMMANDS.contains(c) && *c != "reload") else {
            let named = command.unwrap_or_default();
            return (
                400,
                json!({"error": format!("unknown command '{named}'"), "code": "unknown-command"}),
            );
        };
        if command == "version" {
            return (200, version());
        }
        let opts = Options::from(&Value::Object(request.clone()));
        let dir = match self.folder(request.get("unit"), &opts.overlay) {
            Ok(dir) => dir,
            Err(refused) => return refused,
        };
        let unit = self.cache.unit(&dir);
        let mut answer = match unit.as_ref() {
            Ok(loaded) => dispatch(loaded, command, &opts),
            Err(problems) => problems.clone(),
        };
        if !opts.overlay.is_empty()
            && let Some(object) = answer.as_object_mut()
        {
            object.insert("overlay".into(), json!(true));
        }
        (status(command, &answer), answer)
    }

    /// The folder a request's unit is loaded from: a copy holding its
    /// `files` (and the overlay), or the named folder under the service's
    /// root (a copy when an overlay is laid over it).
    fn folder(
        &self,
        unit: Option<&Value>,
        over: &Map<String, Value>,
    ) -> Result<PathBuf, (u16, Value)> {
        let bad = |why: &str| (400, json!({"error": why, "code": "unit"}));
        let texts = |m: &Map<String, Value>| m.values().all(Value::is_string);
        if !texts(over) {
            return Err(bad("the overlay maps file paths to texts"));
        }
        let unit = unit
            .and_then(Value::as_object)
            .ok_or_else(|| bad("the request needs a unit"))?;
        let (base, files) = if let Some(name) = unit.get("folder").and_then(Value::as_str) {
            let missing = || {
                (
                    404,
                    json!({"error": format!("no unit folder '{name}'"), "code": "unknown-folder"}),
                )
            };
            let root = self.settings.root.as_ref().ok_or_else(missing)?;
            let root = root.canonicalize().map_err(|_| missing())?;
            let dir = root.join(name).canonicalize().map_err(|_| missing())?;
            if !dir.starts_with(&root) || !dir.join("calc.yaml").is_file() {
                return Err(missing());
            }
            (dir, over.clone())
        } else {
            let files = unit
                .get("files")
                .and_then(Value::as_object)
                .filter(|f| texts(f));
            let mut files = files
                .cloned()
                .ok_or_else(|| bad("unit.files maps file paths to texts"))?;
            files.extend(over.clone());
            (self.empty.clone(), files)
        };
        if files.is_empty() {
            return Ok(base);
        }
        overlay::materialize(&base, &files).map_err(|e| bad(&e.to_string()))
    }
}

/// 200 for an answer; 400 for an error of the command; 422 when the unit
/// does not load and the command was not `check` (whose answer the
/// problems are).
fn status(command: &str, answer: &Value) -> u16 {
    if answer.get("error").is_some() {
        return 400;
    }
    let only_problems = answer.as_object().is_some_and(|o| {
        o.contains_key("problems") && o.keys().all(|k| k == "problems" || k == "overlay")
    });
    let failed =
        (answer["problems"].as_array().into_iter().flatten()).any(|p| p["severity"] == "error");
    if command != "check" && only_problems && failed {
        422
    } else {
        200
    }
}
