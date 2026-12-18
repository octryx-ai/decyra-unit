//! The units the service holds loaded: a few, by the folder they were
//! loaded from (an overlay copy, or a named folder with its fingerprint),
//! so a second question on the same unit needs no second load.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::super::{Loaded, overlay};

/// Units kept loaded; the least recently asked goes first.
const KEPT: usize = 8;

/// A loaded unit, or the problems that keep it from loading.
pub(super) type Unit = Arc<Result<Loaded, Value>>;

#[derive(Default)]
pub(super) struct Cache {
    /// (folder, its fingerprint when it is a named folder, the unit); the
    /// most recently asked last.
    units: Mutex<Vec<(PathBuf, String, Unit)>>,
}

impl Cache {
    /// The unit at `dir`: the loaded one when `dir` still stands as it was
    /// loaded, else loaded now. An overlay copy never changes; a named
    /// folder is compared by its fingerprint.
    pub(super) fn unit(&self, dir: &Path) -> Unit {
        let mark = if is_copy(dir) {
            String::new()
        } else {
            overlay::fingerprint(dir)
        };
        if let Ok(mut units) = self.units.lock()
            && let Some(at) = units.iter().position(|(d, m, _)| d == dir && *m == mark)
        {
            let hit = units.remove(at);
            let unit = Arc::clone(&hit.2);
            units.push(hit);
            return unit;
        }
        // Loaded outside the lock: other units stay answerable meanwhile.
        let unit: Unit = Arc::new(Loaded::of(dir));
        if let Ok(mut units) = self.units.lock() {
            units.retain(|(d, _, _)| d != dir);
            units.push((dir.to_path_buf(), mark, Arc::clone(&unit)));
            while units.len() > KEPT {
                let (gone, _, _) = units.remove(0);
                if is_copy(&gone) {
                    let _ = std::fs::remove_dir_all(gone);
                }
            }
        }
        unit
    }
}

/// True for an overlay copy under the temp dir (made by `overlay::materialize`).
fn is_copy(dir: &Path) -> bool {
    dir.file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with(overlay::PREFIX))
}
