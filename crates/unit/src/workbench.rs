//! The workbench interface: JSON commands over a calculation unit, for the
//! VS Code extension. Every command gives a JSON value; a problem the unit
//! reports is part of the answer, not a non-zero exit. One-shot commands
//! take a unit folder; `workbench --stdio` keeps the unit loaded and
//! answers one JSON request per line (a what-if in milliseconds).
//!
//! The shapes are documented, with a sample each, in
//! `docs/workbench-interface.md`; the extension follows them.

use std::io::{BufRead, Write};
use std::path::Path;

use serde_json::{Map, Value, json};

use crate::Unit;

mod build;
mod cases;
mod catalogue;
mod check;
mod describe;
mod edit;
mod flow;
mod index;
mod model;
mod names;
mod overlay;
mod produces;
mod serve;
mod types;

/// The time a workbench run uses for `meta.now` (epoch ms): a fixed instant,
/// so a case answers the same whenever it is run. Overridable per request.
const NOW: i64 = 1_796_774_400_000;

/// A loaded unit kept for the stdio mode: the compiled solution, the chosen
/// set, the runnable unit and its saved cases.
struct Loaded {
    compiled: decyra_authoring::Compiled,
    set: String,
    unit: Result<Unit, String>,
    cases: Vec<Value>,
    /// The unit folder, for reading its source (the flow `describe` shows).
    root: std::path::PathBuf,
}

impl Loaded {
    fn of(root: &Path) -> Result<Self, Value> {
        let result = if decyra_authoring::is_unit(root) {
            decyra_authoring::compile_unit(root)
        } else {
            decyra_authoring::compile(root, None)
        };
        let compiled = match result {
            Ok(compiled) => compiled,
            Err(problems) => return Err(check::problems_value(&problems, &[])),
        };
        let set = pick_set(&compiled)
            .ok_or_else(|| json!({"error": "the folder has no calculation unit (a formula set a pipeline runs)"}))?;
        let files = crate::bundle::files(root, &compiled);
        let cases = cases::saved(&files);
        let unit = Unit::load(root, &set);
        Ok(Self {
            compiled,
            set,
            unit,
            cases,
            root: root.to_path_buf(),
        })
    }

    /// The built unit, or the problems (the same list `check` gives) when it
    /// does not build, so every command answers a failure the same way.
    fn unit(&self) -> Result<&Unit, Value> {
        self.unit.as_ref().map_err(|_| check::check(self))
    }
}

/// The set a pipeline runs (the first, when several): the unit of the folder.
fn pick_set(compiled: &decyra_authoring::Compiled) -> Option<String> {
    (compiled.lines.sets.iter())
        .find(|(_, steps)| !steps.is_empty())
        .map(|(name, _)| name.clone())
}

/// `decyra-unit <command> <root> …`: the JSON answer and the process exit
/// code (0 unless the arguments are wrong).
pub fn command(args: &[String]) -> (Value, i32) {
    match args {
        [cmd, left, right] if cmd == "compare-local" => {
            build::compare(Path::new(left), Path::new(right))
        }
        [cmd, root] if cmd == "verify-local" => build::build(Path::new(root), None),
        [cmd, root, dest] if cmd == "build-local" => {
            build::build(Path::new(root), Some(Path::new(dest)))
        }
        [cmd, ..] if cmd == "build-local" => {
            (json!({"error":"build-local <unit> <new-folder>"}), 2)
        }
        [cmd, sub, folder] if cmd == "workbench" && sub == "--stdio" => {
            (stdio(Path::new(folder)), 0)
        }
        [cmd] if cmd == "version" => (version(), 0),
        [cmd, sub, rest @ ..] if cmd == "serve" && sub == "--workbench" => serve::serve(rest),
        [cmd, root, rest @ ..] if cmd != "workbench" => (run_one(cmd, Path::new(root), rest), 0),
        _ => (
            json!({"error": "usage: decyra-unit <describe|check|model|cases|run|what-if|functions|names> <folder> [options], or decyra-unit workbench --stdio <folder>"}),
            2,
        ),
    }
}

/// One command on a freshly loaded unit (the one-shot path).
fn run_one(cmd: &str, root: &Path, rest: &[String]) -> Value {
    let opts = options(rest);
    let answer = match loaded_with(root, &opts.overlay) {
        Ok(loaded) => dispatch(&loaded, cmd, &opts),
        // A load failure is itself the set of problems; `check` wants exactly that.
        Err(problems) => problems,
    };
    overlaid(answer, &opts)
}

/// The commands a workbench answers, for `version`.
const COMMANDS: [&str; 11] = [
    "describe",
    "check",
    "model",
    "edit",
    "cases",
    "run",
    "what-if",
    "functions",
    "names",
    "version",
    "reload",
];

/// `version`: what this core is and what it can do, so a host can tell an
/// older core from a newer one without probing.
fn version() -> Value {
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "commit": option_env!("DECYRA_UNIT_COMMIT"),
        "commands": COMMANDS,
        "overlay": true,
        "engine": "native",
        "packageFormat": "DCU2",
    })
}

/// The answer marked when it is the answer for overlaid files.
fn overlaid(mut answer: Value, opts: &Options) -> Value {
    if !opts.overlay.is_empty()
        && let Some(object) = answer.as_object_mut()
    {
        object.insert("overlay".into(), json!(true));
    }
    answer
}

/// The unit loaded from `root`, with an optional `overlay` (path → content) laid
/// over its files for this request (a proposed change previewed before it is
/// written). An empty overlay loads the folder as it is.
fn loaded_with(root: &Path, overlay: &Map<String, Value>) -> Result<Loaded, Value> {
    if overlay.is_empty() {
        return Loaded::of(root);
    }
    let dir = overlay::materialize(root, overlay)
        .map_err(|e| json!({"error": format!("overlay: {e}"), "code": "overlay"}))?;
    Loaded::of(&dir)
}

/// A command against an already-loaded unit.
fn dispatch(loaded: &Loaded, cmd: &str, opts: &Options) -> Value {
    match cmd {
        "describe" => describe::describe(loaded),
        "check" => check::check(loaded),
        "functions" => catalogue::functions(loaded),
        "names" => index::names(loaded, opts.name.as_deref()),
        "model" => model::model(loaded, opts.step.as_deref()),
        "edit" => edit::edit(loaded, opts.step.as_deref(), &opts.op),
        "cases" => cases::list(loaded),
        "run" => cases::run(loaded, opts.case.as_deref()),
        "what-if" => cases::what_if(loaded, opts.case.as_deref(), &opts.inputs),
        other => json!({"error": format!("unknown command '{other}'")}),
    }
}

/// `--stdio`: keep the unit loaded, answer one request per line
/// (`{"cmd": "...", "case": "...", "inputs": {...}}`); `{"cmd":"reload"}`
/// reloads the folder.
fn stdio(root: &Path) -> Value {
    let mut loaded = Loaded::of(root);
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines().map_while(Result::ok) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let request: Value = serde_json::from_str(line).unwrap_or(Value::Null);
        let cmd = request["cmd"].as_str().unwrap_or_default();
        let opts = Options::from(&request);
        let answer = if cmd == "reload" {
            loaded = Loaded::of(root);
            json!({"reloaded": loaded.is_ok()})
        } else if cmd == "version" {
            version()
        } else if !opts.overlay.is_empty() {
            // An overlaid request loads its own (cached) copy, not the base unit.
            let answer = match loaded_with(root, &opts.overlay) {
                Ok(l) => dispatch(&l, cmd, &opts),
                Err(problems) => problems,
            };
            overlaid(answer, &opts)
        } else {
            match &loaded {
                Ok(l) => dispatch(l, cmd, &opts),
                Err(problems) => problems.clone(),
            }
        };
        let _ = writeln!(out, "{answer}");
        let _ = out.flush();
    }
    Value::Null
}

/// The options a command reads.
#[derive(Default)]
struct Options {
    case: Option<String>,
    name: Option<String>,
    step: Option<String>,
    /// The change `edit` is asked for.
    op: Value,
    inputs: Map<String, Value>,
    /// Files (path → content) laid over the unit folder for this request.
    overlay: Map<String, Value>,
}

impl Options {
    /// From a stdio request object.
    fn from(request: &Value) -> Self {
        Self {
            case: request["case"].as_str().map(str::to_owned),
            name: request["name"].as_str().map(str::to_owned),
            step: request["step"].as_str().map(str::to_owned),
            op: request["op"].clone(),
            inputs: request["inputs"].as_object().cloned().unwrap_or_default(),
            overlay: request["overlay"].as_object().cloned().unwrap_or_default(),
        }
    }
}

/// `--case <id>`, `--input <json object>` and `--overlay <json object>` from the
/// one-shot arguments.
fn options(rest: &[String]) -> Options {
    let mut opts = Options::default();
    let mut it = rest.iter();
    let object = |it: &mut std::slice::Iter<'_, String>| {
        it.next()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .and_then(|v| v.as_object().cloned())
    };
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--case" => opts.case = it.next().cloned(),
            "--name" => opts.name = it.next().cloned(),
            "--step" => opts.step = it.next().cloned(),
            "--op" => opts.op = json_arg(it.next()),
            "--input" => opts.inputs = object(&mut it).unwrap_or_default(),
            "--overlay" => opts.overlay = object(&mut it).unwrap_or_default(),
            _ => {}
        }
    }
    opts
}

/// A JSON argument (null when it is missing or no JSON).
fn json_arg(text: Option<&String>) -> Value {
    text.and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default()
}

/// The epoch-ms `now` a case run uses (`request.at` overrides the default).
fn now_of(case: &Value) -> i64 {
    case["request"]["at"].as_i64().unwrap_or(NOW)
}
