#![allow(dead_code)]
//! Shared helpers for the workbench integration tests.

use std::path::{Path, PathBuf};

use decyra_unit::workbench::command;
use serde_json::{Value, json};

pub fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/shop-risk")
}

pub fn run(args: &[&str]) -> Value {
    let mut full = vec![args[0].to_owned(), example().to_string_lossy().into_owned()];
    full.extend(args[1..].iter().map(|s| (*s).to_owned()));
    command(&full).0
}

/// A copy of the example unit in a temp dir, with `edit` applied to the file at
/// the given relative path (a `(find, replace)` or a whole-file replacement).
pub fn broken(rel: &str, find: &str, replace: &str) -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    // nextest runs each test in its own process, so include the pid.
    let token = format!("{}-{n}", std::process::id());
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("broken-{token}-{}", sanitise(rel)));
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(&example(), &dir);
    let file = dir.join(rel);
    let text = std::fs::read_to_string(&file).unwrap();
    let text = if find.is_empty() {
        replace.to_owned()
    } else {
        assert!(text.contains(find), "'{find}' not in {rel}");
        text.replace(find, replace)
    };
    std::fs::write(&file, text).unwrap();
    dir
}

pub fn sanitise(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

pub fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if src.is_dir() {
            copy_dir(&src, &dst);
        } else {
            std::fs::copy(&src, &dst).unwrap();
        }
    }
}

pub fn check(dir: &Path) -> Value {
    command(&["check".to_owned(), dir.to_string_lossy().into_owned()]).0
}

pub fn first_problem(dir: &Path) -> Value {
    let v = check(dir);
    v["problems"]
        .as_array()
        .and_then(|p| p.first())
        .cloned()
        .unwrap_or_else(|| panic!("no problem reported for {}: {v}", dir.display()))
}

pub fn find<'a>(d: &'a Value, group: &str, name: &str) -> &'a Value {
    d[group]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["name"] == json!(name))
        .unwrap()
}

/// `edit` on the unit at `dir`: the step and the change asked for.
pub fn edit_step(dir: &Path, step: &str, op: &Value) -> Value {
    let dir = dir.to_string_lossy().into_owned();
    let args = ["edit", &dir, "--step", step, "--op", &op.to_string()];
    command(&args.map(str::to_owned)).0
}

/// `edit` on the rule step of the unit at `dir`.
pub fn edit_in(dir: &Path, op: &Value) -> Value {
    edit_step(dir, "02-rules", op)
}

/// `edit` on the rule step of the example unit.
pub fn edit(op: &Value) -> Value {
    edit_in(&example(), op)
}
