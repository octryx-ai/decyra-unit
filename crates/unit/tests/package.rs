//! A unit as a signed package: packed from its solution, loaded after the
//! signature is checked, answering as the solution does; a changed byte,
//! another key or no package at all is refused before anything is read.

use std::path::{Path, PathBuf};

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::Ed25519KeyPair;
use decyra_unit::{Unit, package};
use serde_json::json;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini")
}

fn key() -> Vec<u8> {
    Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
        .unwrap()
        .as_ref()
        .to_vec()
}

fn written(bytes: &[u8], name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("decyra-unit-{}-{name}.dcu", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn a_package_answers_as_its_solution() {
    let key = key();
    let bytes = package::pack(&fixture(), "total", "mini", "1.0", &key).unwrap();
    let path = written(&bytes, "ok");
    let public = package::public_key(&key).unwrap();
    let unit = Unit::load_package(&path, &public).unwrap();
    let folder = Unit::load(&fixture(), "total").unwrap();
    let event = json!({"a": 2, "b": 3});
    assert_eq!(
        unit.run(&event, &json!({}), 0),
        folder.run(&event, &json!({}), 0)
    );
    assert_eq!(unit.run(&event, &json!({}), 0).unwrap()["total"], json!(10));
    let (manifest, files) = package::open(&bytes, &public).unwrap();
    assert_eq!(
        (manifest.name.as_str(), manifest.set.as_str()),
        ("mini", "total")
    );
    assert_eq!(manifest.interface["outputs"], json!(["total"]));
    // Only compiled files: no solution YAML.
    assert!(
        files.keys().all(|p| p.starts_with("decyra-compiled/")),
        "{:?}",
        files.keys()
    );
    // Internal variables use numbered slots.
    let program = files
        .get("decyra-compiled/unit-program.json")
        .expect("a program");

    check_native(&bytes, program, files.keys());
    let docs = files.get("decyra-compiled/unit.yaml").expect("the docs");
    assert!(
        !docs.contains("v_sum") && !docs.contains("\"set\""),
        "{docs}"
    );
    let _ = std::fs::remove_file(path);
}

fn check_native<'a>(bytes: &[u8], program: &str, mut paths: impl Iterator<Item = &'a String>) {
    assert!(bytes.starts_with(b"DCU2"));
    assert!(
        !program.contains("v_sum")
            && !program.contains("v_total")
            && !program.contains("formula_lib_")
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(program).unwrap()["version"],
        2
    );
    assert!(paths.all(|path| {
        !std::path::Path::new(path)
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("rhai"))
    }));
}

#[test]
fn a_changed_or_foreign_package_is_refused() {
    let key = key();
    let bytes = package::pack(&fixture(), "total", "mini", "1.0", &key).unwrap();
    let public = package::public_key(&key).unwrap();
    let mut changed = bytes.clone();
    let middle = changed.len() / 2;
    changed[middle] ^= 1;
    let refused = |b: &[u8], k: &[u8]| package::open(b, k).err().unwrap_or_default();
    assert!(refused(&changed, &public).contains("the signature does not match"));
    let other = package::public_key(&self::key()).unwrap();
    assert!(refused(&bytes, &other).contains("the signature does not match"));
    assert!(
        refused(
            b"not a package at all, long enough to carry a signature of sixty-four bytes",
            &public
        )
        .contains("unsupported package format")
    );
}

#[test]
fn legacy_packages_explain_the_migration() {
    let message = package::open(b"DCU1", &[]).err().unwrap();
    assert!(message.contains("Recompile DCU1 from native source"));
    assert!(message.contains("DCU2"));
}
