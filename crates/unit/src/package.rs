//! Packages sign the version, manifest and compressed files with Ed25519.
//! Verify the signature before decompressing the payload.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

mod comparison;

use aws_lc_rs::signature::{self, Ed25519KeyPair, KeyPair, UnparsedPublicKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const MAGIC: &[u8; 4] = b"DCU2";
const SIGNATURE: usize = 64;
/// The file of the slice that holds its documents.
const DOCS: &str = "decyra-compiled/unit.yaml";
/// The translated program of the unit (in place of the step's formula text).
pub(crate) const PROGRAM: &str = "decyra-compiled/unit-program.json";
/// The keys of a formula step that spell out the logic; replaced by the
/// program, so a package carries no readable formula text.
const LOGIC: [&str; 11] = [
    "set",
    "formula",
    "outputs",
    "types",
    "availableTypes",
    "typeCatalogs",
    "local",
    "keepBlank",
    "numbers",
    "compare",
    "divideByZero",
];

/// What a package says of itself.
pub struct Manifest {
    pub name: String,
    pub version: String,
    /// The library formula set the unit runs.
    pub set: String,
    /// The pipeline around it and the step that runs it.
    pub pipeline: String,
    pub step: String,
    /// The outputs and their declared types.
    pub interface: Value,
    /// sha256 (hex) of the compressed files.
    pub content: String,
}

/// The compiled files a unit reads: its documents, library functions, type
/// catalogues, scripts, the files its model blocks read and its data files.
pub struct Slice {
    files: BTreeMap<String, String>,
    pipeline: String,
    step: String,
    interface: Value,
}

impl Slice {
    pub(crate) fn of(
        files: &BTreeMap<String, String>,
        docs: &[Value],
        (pipeline, step): (&str, &str),
        read: &BTreeSet<String>,
        program: String,
    ) -> Self {
        let named = |d: &Value| d["kind"] == "Pipeline" && d["metadata"]["name"] == pipeline;
        let mut kept: Vec<Value> = (docs.iter())
            .filter(|d| named(d) || d["kind"] == "Models" || d["kind"] == "Script")
            .cloned()
            .collect();
        let mut wanted: BTreeSet<String> = read.clone();
        for doc in &kept {
            wanted.extend(doc["spec"]["file"].as_str().map(str::to_owned));
            data_files(&doc["spec"], &mut wanted);
        }
        // Only the files the unit reads at load (recorded while its blocks are
        // built, plus its scripts and data). The library functions are inlined
        // in the program, so their files (formula text) are left out.
        let mut out: BTreeMap<String, String> = (files.iter())
            .filter(|(p, _)| wanted.contains(*p))
            .map(|(p, t)| (p.clone(), t.clone()))
            .collect();
        // The formula text of the unit's step goes out; the program takes its place.
        for doc in &mut kept {
            if doc["kind"] == "Pipeline" {
                strip_step(&mut doc["spec"], step);
            }
        }
        out.insert(PROGRAM.into(), program);
        let texts: Vec<String> = kept.iter().map(ToString::to_string).collect();
        out.insert(DOCS.into(), texts.join("\n---\n"));
        let interface = interface(docs, pipeline, step);
        Self {
            files: out,
            pipeline: pipeline.into(),
            step: step.into(),
            interface,
        }
    }
}

/// The `file` of every `data` step below `spec`.
fn data_files(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            if let Some(file) = map
                .get("data")
                .and_then(|d| d.get("file"))
                .and_then(Value::as_str)
            {
                out.insert(file.to_owned());
            }
            map.values().for_each(|v| data_files(v, out));
        }
        Value::Array(items) => items.iter().for_each(|v| data_files(v, out)),
        _ => {}
    }
}

/// The unit's outputs and the types its step declares for them.
fn interface(docs: &[Value], pipeline: &str, step: &str) -> Value {
    let config = crate::bundle::step(docs, pipeline, step).unwrap_or_default();
    let outputs = config.get("outputs").cloned().unwrap_or(json!([]));
    let declared = config.get("types").and_then(Value::as_object);
    let of_outputs: serde_json::Map<String, Value> = (outputs.as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .filter_map(|o| declared?.get(o).map(|t| (o.to_owned(), t.clone())))
        .collect();
    json!({"outputs": outputs, "types": of_outputs})
}

/// The package of the set `set` of the solution at `root`, signed with the
/// Ed25519 key `pkcs8` (PKCS#8 bytes).
pub fn pack(
    root: &Path,
    set: &str,
    name: &str,
    version: &str,
    pkcs8: &[u8],
) -> Result<Vec<u8>, String> {
    let (_, slice) = crate::Unit::compile(root, set)?;
    let key = Ed25519KeyPair::from_pkcs8(pkcs8)
        .map_err(|_| "the signing key is no Ed25519 PKCS#8 key")?;
    let files = serde_json::to_vec(&slice.files).map_err(|e| e.to_string())?;
    let payload = zstd::encode_all(files.as_slice(), 19).map_err(|e| e.to_string())?;
    let manifest = json!({
        "name": name, "version": version, "set": set,
        "pipeline": slice.pipeline, "step": slice.step,
        "interface": slice.interface, "content": hex(&Sha256::digest(&payload)),
    });
    let manifest = serde_json::to_vec(&manifest).map_err(|e| e.to_string())?;
    let mut out = MAGIC.to_vec();
    for part in [&manifest, &payload] {
        let len = u32::try_from(part.len()).map_err(|_| "the package is too large")?;
        out.extend(len.to_be_bytes());
        out.extend_from_slice(part);
    }
    let signature = key.sign(&out);
    out.extend_from_slice(signature.as_ref());
    Ok(out)
}

/// The raw public key of a PKCS#8 Ed25519 key (for the configuration).
pub fn public_key(pkcs8: &[u8]) -> Result<Vec<u8>, String> {
    let key = Ed25519KeyPair::from_pkcs8(pkcs8)
        .map_err(|_| "the signing key is no Ed25519 PKCS#8 key")?;
    Ok(key.public_key().as_ref().to_vec())
}

/// The manifest and files of `bytes`, after their signature and content
/// hash are checked against `public_key`.
pub fn open(
    bytes: &[u8],
    public_key: &[u8],
) -> Result<(Manifest, BTreeMap<String, String>), String> {
    let (manifest, payload) = verified(bytes, public_key)?;
    let manifest: Value =
        serde_json::from_slice(manifest).map_err(|_| refused("the manifest is no JSON"))?;
    if manifest["content"] != json!(hex(&Sha256::digest(payload))) {
        return Err(refused("the content does not match its manifest"));
    }
    let files = decompress(payload)?;
    let files = serde_json::from_slice(&files).map_err(|_| refused("the files are no JSON"))?;
    let text = |k: &str| manifest[k].as_str().unwrap_or_default().to_owned();
    let manifest = Manifest {
        name: text("name"),
        version: text("version"),
        set: text("set"),
        pipeline: text("pipeline"),
        step: text("step"),
        interface: manifest["interface"].clone(),
        content: text("content"),
    };
    Ok((manifest, files))
}

fn refused(why: &str) -> String {
    format!("not a valid unit package: {why}")
}

/// The manifest and the compressed files of a package whose signature
/// matches `public_key`.
fn verified<'b>(bytes: &'b [u8], public_key: &[u8]) -> Result<(&'b [u8], &'b [u8]), String> {
    if bytes.starts_with(b"DCU1") {
        return Err(refused(
            "Recompile DCU1 from native source to create a DCU2 package",
        ));
    }
    if bytes.len() < MAGIC.len() + SIGNATURE || &bytes[..4] != MAGIC {
        return Err(refused("unsupported package format"));
    }
    let (signed, signature) = bytes.split_at(bytes.len() - SIGNATURE);
    UnparsedPublicKey::new(&signature::ED25519, public_key)
        .verify(signed, signature)
        .map_err(|_| {
            refused("the signature does not match (changed, or signed with another key)")
        })?;
    let mut at = MAGIC.len();
    let mut part = || -> Result<&'b [u8], String> {
        let len: [u8; 4] = (signed.get(at..at + 4).and_then(|b| b.try_into().ok()))
            .ok_or_else(|| refused("cut short"))?;
        let len = u32::from_be_bytes(len) as usize;
        let body = signed
            .get(at + 4..at + 4 + len)
            .ok_or_else(|| refused("cut short"))?;
        at += 4 + len;
        Ok(body)
    };
    let parts = (part()?, part()?);
    if at != signed.len() {
        return Err(refused("unexpected trailing bytes"));
    }
    Ok(parts)
}

/// Removes the logic keys from the formula step `step` anywhere in `spec`.
fn strip_step(spec: &mut Value, step: &str) {
    match spec {
        Value::Object(map) => {
            if let Some(Value::Object(f)) = map.get_mut("formula")
                && f.get("name").and_then(Value::as_str) == Some(step)
            {
                for key in LOGIC {
                    f.remove(key);
                }
            }
            map.values_mut().for_each(|v| strip_step(v, step));
        }
        Value::Array(items) => items.iter_mut().for_each(|v| strip_step(v, step)),
        _ => {}
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

fn decompress(payload: &[u8]) -> Result<Vec<u8>, String> {
    use std::io::Read;
    const MAX: u64 = 128 * 1024 * 1024;
    let invalid = |_: std::io::Error| refused("the files do not decompress");
    let mut decoder = zstd::Decoder::new(payload).map_err(invalid)?;
    decoder.window_log_max(27).map_err(invalid)?;
    let mut files = Vec::new();
    decoder
        .take(MAX + 1)
        .read_to_end(&mut files)
        .map_err(invalid)?;
    if files.len() as u64 > MAX {
        return Err(refused("package exceeds decoded size limit"));
    }
    Ok(files)
}
