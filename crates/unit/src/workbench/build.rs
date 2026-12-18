use super::{Loaded, check};
use crate::{Unit, package};
use aws_lc_rs::{rand::SystemRandom, signature::Ed25519KeyPair};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) fn build(root: &Path, destination: Option<&Path>) -> (Value, i32) {
    match compile(root, destination) {
        Ok(report) => (report, 0),
        Err(problem) => (problem, 1),
    }
}

fn compile(root: &Path, destination: Option<&Path>) -> Result<Value, Value> {
    let loaded = Loaded::of(root)?;
    loaded.unit()?;
    let checks = check::check(&loaded);
    if checks["problems"]
        .as_array()
        .is_some_and(|ps| ps.iter().any(|p| p["severity"] == "error"))
    {
        return Err(checks);
    }
    let error = |message: String| json!({"error":message});
    let key =
        Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).map_err(|e| error(e.to_string()))?;
    let public = package::public_key(key.as_ref()).map_err(error)?;
    let bytes =
        package::pack(root, &loaded.set, &loaded.set, "local", key.as_ref()).map_err(error)?;
    let package = Unit::load_bytes(&bytes, &public).map_err(error)?;
    super::cases::verify_package(&loaded, &package)?;
    let report = json!({"set":loaded.set,"bytes":bytes.len(),"verified":true,"cases":loaded.cases.len(),"outputs":loaded.unit()?.interface().outputs});
    let Some(destination) = destination else {
        return Ok(report);
    };
    fs::create_dir(destination).map_err(|e| error(e.to_string()))?;
    let file = destination.join("unit.dcu");
    let key_file = destination.join("unit.pub");
    let result = (|| {
        fs::write(&file, &bytes).map_err(|e| error(e.to_string()))?;
        fs::write(&key_file, &public).map_err(|e| error(e.to_string()))?;
        Unit::load_package(&file, &public).map_err(error)?;
        Ok(report)
    })();
    if result.is_err() {
        let _ = fs::remove_file(file);
        let _ = fs::remove_file(key_file);
        let _ = fs::remove_dir(destination);
    }
    result
}

/// Compare both compiled units in memory without exposing their contents.
pub(super) fn compare(left: &Path, right: &Path) -> (Value, i32) {
    let load = |root: &Path| -> Result<_, Value> {
        let unit = Loaded::of(root)?;
        let (_, slice) =
            Unit::compile(root, &unit.set).map_err(|_| json!({"error":"compile failed"}))?;
        Ok((unit.set, slice))
    };
    match (load(left), load(right)) {
        (Ok((a, first)), Ok((b, second))) => (first.comparison(&second, a == b), 0),
        _ => (json!({"error":"cannot compare units"}), 1),
    }
}
