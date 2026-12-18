//! A file overlay: a copy of the unit folder with proposed files laid over
//! it, so a change is tried without touching the folder on disk. The copy
//! is kept under the temp dir by a digest of the folder as it stands and
//! of the overlay, so the same question is answered from the same copy and
//! a changed folder gets a new one.

use std::io::{Error, ErrorKind};
use std::path::{Component, Path, PathBuf};

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

/// The name every overlay copy starts with (under the temp dir).
pub(super) const PREFIX: &str = "decyra-overlay-";

/// A copy of `root` under the temp dir with `overlay` applied.
pub(super) fn materialize(root: &Path, overlay: &Map<String, Value>) -> std::io::Result<PathBuf> {
    let mut digest = Sha256::new();
    digest.update(root.to_string_lossy().as_bytes());
    digest.update(fingerprint(root).as_bytes());
    for (path, content) in overlay {
        inside(path)?;
        digest.update(path.as_bytes());
        digest.update([0]);
        digest.update(content.as_str().unwrap_or_default().as_bytes());
        digest.update([0]);
    }
    let hex = hex(&digest.finalize()[..16]);
    let dir = std::env::temp_dir().join(format!("{PREFIX}{hex}"));
    if dir.exists() {
        return Ok(dir);
    }
    let staging = dir.with_extension(format!("tmp{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    copy_dir(root, &staging)?;
    for (path, content) in overlay {
        if let Some(text) = content.as_str() {
            let file = staging.join(path);
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(file, text)?;
        }
    }
    // Another request may have made the same copy meanwhile: that one stands.
    if std::fs::rename(&staging, &dir).is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    Ok(dir)
}

/// Bytes as lowercase hex.
pub(super) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// A path of an overlay stays inside the unit: relative, without `..`.
fn inside(path: &str) -> std::io::Result<()> {
    let plain = Path::new(path)
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if plain && !path.is_empty() {
        Ok(())
    } else {
        Err(Error::new(
            ErrorKind::InvalidInput,
            format!("the file path '{path}' leaves the unit"),
        ))
    }
}

/// The folder as it stands: every file's path, size and change time, in
/// path order (a changed file changes the text).
pub(super) fn fingerprint(root: &Path) -> String {
    let mut lines = Vec::new();
    stamp(root, root, &mut lines);
    lines.sort_unstable();
    lines.join("\n")
}

fn stamp(base: &Path, dir: &Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            stamp(base, &path, out);
        } else if let Ok(meta) = entry.metadata() {
            let changed = (meta.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            let rel = path.strip_prefix(base).unwrap_or(&path).to_string_lossy();
            out.push(format!("{rel}\t{}\t{changed}", meta.len()));
        }
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)?.flatten() {
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if src.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}
