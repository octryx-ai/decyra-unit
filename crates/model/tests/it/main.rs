//! Bundle loading against fixture directories.

mod compressed;
mod data_files;
mod gate;
mod list_use;
mod listener;
mod plugin_grants;
mod pointer;
mod steps;
mod steps_formula;
mod support;

use std::path::{Path, PathBuf};

use decyra_model::pipeline::OnError;
use decyra_model::{Code, digest_dir, load_dir, stamp_dir};
use serde_json::json;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn valid_bundle_is_typed_and_referenced_files_are_kept() {
    let bundle = load_dir(&fixture("valid")).expect("valid bundle");

    assert_eq!(bundle.datasources["entities"].spec.kind, "dynamodb");
    assert_eq!(
        bundle.datasources["entities"].spec.config["table"],
        "entities"
    );
    assert_eq!(bundle.entrypoints["worker"].spec.pipeline_ref, "record");
    assert_eq!(bundle.pipelines["evaluate"].spec.timeout_ms, 50);

    let nodes = &bundle.pipelines["evaluate"].spec.nodes;
    assert_eq!(nodes[1].kind, "batch_lookup");
    assert_eq!(nodes[1].depends_on, ["keys"]);
    assert!(matches!(nodes[2].on_error, OnError::Fallback(_)));
    let record = &bundle.pipelines["record"].spec.nodes;
    assert_eq!(record[1].when.as_deref(), Some("event.count > 0"));
    // YAML 1.1 booleans (`NO`, `n`) must stay strings.
    assert_eq!(
        record[1].config["ops"][1],
        json!({"set": {"path": "country", "value": "NO"}})
    );
    assert_eq!(record[1].config["ops"][2], json!({"remove": {"path": "n"}}));

    assert!(
        bundle
            .script_source("keys")
            .is_some_and(|s| s.contains("entity:"))
    );
}

#[test]
fn digest_is_stable_and_ignores_dot_entries() {
    let bundle = load_dir(&fixture("valid")).expect("valid bundle");
    let digest = digest_dir(&fixture("valid")).expect("digest");

    assert_eq!(bundle.digest, digest);
    assert_eq!(digest.len(), 64);
}

/// The watcher's stamp: unchanged files keep it, a changed size, a new file
/// and a later modification time change it; dot entries do not count.
#[test]
fn stamp_follows_metadata_changes() {
    let dir = std::env::temp_dir().join(format!(
        "decyra-stamp-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
    ));
    std::fs::create_dir_all(dir.join("data")).unwrap();
    let file = dir.join("data/table.json");
    std::fs::write(&file, "[1]").unwrap();
    let first = stamp_dir(&dir).unwrap();

    assert_eq!(stamp_dir(&dir).unwrap(), first);
    std::fs::write(dir.join(".hidden"), "x").unwrap();
    assert_eq!(stamp_dir(&dir).unwrap(), first, "dot entries do not count");

    std::fs::write(&file, "[1, 2]").unwrap();
    let resized = stamp_dir(&dir).unwrap();
    assert_ne!(resized, first);

    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(later)
        .unwrap();
    let touched = stamp_dir(&dir).unwrap();
    assert_ne!(touched, resized, "same size, later modification time");

    std::fs::write(dir.join("extra.yaml"), "").unwrap();
    assert_ne!(stamp_dir(&dir).unwrap(), touched);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A binary file (a model, a table) does not stop the bundle from loading;
/// it is kept as bytes and counts in the digest.
#[test]
fn binary_files_are_kept_as_bytes() {
    let dir = std::env::temp_dir().join(format!(
        "decyra-binary-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
    ));
    copy_dir(&fixture("valid"), &dir);
    let model = [0x00, 0xff, 0xfe, 0x01, 0x80];
    std::fs::write(dir.join("model.bin"), model).unwrap();
    let bundle = load_dir(&dir).expect("loads with a binary file");
    assert_eq!(bundle.bytes("model.bin"), Some(&model[..]));
    assert_eq!(bundle.file("model.bin"), None, "not text");
    let before = load_dir(&fixture("valid")).unwrap().digest;
    assert_ne!(bundle.digest, before, "the binary counts in the digest");
    std::fs::remove_dir_all(&dir).unwrap();
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A broken link names its path: otherwise the cause is hard to find.
#[test]
fn read_errors_name_the_path() {
    let dir = std::env::temp_dir().join(format!(
        "decyra-broken-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::os::unix::fs::symlink(dir.join("nowhere.json"), dir.join("model.json")).unwrap();
    let error = digest_dir(&dir).unwrap_err().to_string();
    assert!(error.contains("model.json"), "{error}");
    let error = stamp_dir(&dir).unwrap_err().to_string();
    assert!(error.contains("model.json"), "{error}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn invalid_bundle_reports_every_problem() {
    let error = load_dir(&fixture("invalid")).expect_err("invalid bundle");
    let codes: Vec<Code> = error.diagnostics.iter().map(|d| d.code).collect();

    for expected in [
        Code::ApiVersion,
        Code::Name,
        Code::Duplicate,
        Code::MissingRef,
        Code::MissingFile,
        Code::Spec,
    ] {
        assert!(codes.contains(&expected), "missing {expected}:\n{error}");
    }
    let spec = error
        .diagnostics
        .iter()
        .find(|d| d.code == Code::Spec)
        .expect("spec error");
    assert!(spec.message.contains("retries"), "{spec}");
}

/// A new block version breaks flows when it removes or retypes what they
/// use or demands something new; additions with defaults do not.
#[test]
fn block_versions_tell_compatible_from_breaking() {
    use decyra_model::block::{BlockSpec, breaking_changes};
    let block = |extra: serde_json::Value| -> BlockSpec {
        let mut spec = json!({
            "library": "risk", "version": "1.0.0",
            "inputs": {"score": {"type": "number"}},
            "outputs": {"zone": {"type": "text"}},
            "settings": {"review_from": {"type": "number", "default": 600}},
            "implementation": {"rhai": {"scriptRef": "zone"}}
        });
        for (key, value) in extra.as_object().unwrap() {
            spec[key] = value.clone();
        }
        serde_json::from_value(spec).unwrap()
    };
    let old = block(json!({}));
    let added = block(json!({
        "outputs": {"zone": {"type": "text"}, "reason": {"type": "text"}},
        "settings": {"review_from": {"type": "number", "default": 600},
                     "label": {"type": "text", "default": "x"}}
    }));
    assert_eq!(breaking_changes(&old, &added), Vec::<String>::new());
    let retyped =
        block(json!({"inputs": {"score": {"type": "text"}, "country": {"type": "text"}}}));
    assert_eq!(
        breaking_changes(&old, &retyped),
        [
            "input 'score' changed its type",
            "new required input 'country'"
        ]
    );
}
