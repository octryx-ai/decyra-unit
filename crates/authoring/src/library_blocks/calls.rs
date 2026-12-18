//! Collect named block calls from formulas and scripts.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::Def;
use crate::compile::Parsed;
use crate::emit::{OUT_DIR, Writer};
use crate::out_stream::Scripts;

/// The generated resource that holds the called library blocks.
const RESOURCE: &str = "decyra-library-blocks";

/// Emit a model resource only when a library block is used.
pub(crate) fn write(parsed: &Parsed, copies: &[String], scripts: &Scripts, w: &mut Writer) {
    let defs = &parsed.library.defs;
    if defs.is_empty() {
        return;
    }
    super::rhai::runs(scripts, w);
    let chosen = chosen(defs, parsed, copies, w);
    let Some(first) = chosen.first() else {
        return;
    };
    let file = format!("{OUT_DIR}/library-blocks.yaml");
    let catalogues: Vec<Option<Value>> = (chosen.iter())
        .map(|def| super::set_types::catalogues(parsed, def, w))
        .collect();
    let out = w.doc(&file, "Models", RESOURCE, &first.src);
    out.line("  blocks:", Some(&first.src));
    for (def, catalogues) in chosen.iter().zip(catalogues) {
        let mut settings = super::rhai::settings(def);
        if let Some(paths) = catalogues {
            settings.insert("typeCatalogs".into(), paths);
        }
        let block = json!({ &def.block: settings });
        out.field(4, &def.name, &block, Some(&def.src));
    }
    super::rhai::units(&chosen, &file, w);
}

/// Include blocks called by other selected blocks.
fn chosen<'a>(defs: &'a [Def], parsed: &Parsed, copies: &[String], w: &Writer) -> Vec<&'a Def> {
    let mut called = BTreeSet::new();
    for text in w.texts() {
        names(text, &mut called);
    }
    for text in copied(parsed, copies) {
        names(&text, &mut called);
    }
    let mut chosen: Vec<&Def> = Vec::new();
    loop {
        let new: Vec<&Def> = (defs.iter())
            .filter(|d| called.contains(&d.name) && !chosen.iter().any(|c| c.name == d.name))
            .collect();
        if new.is_empty() {
            break;
        }
        for def in new {
            names(
                &Value::Object(def.settings.clone()).to_string(),
                &mut called,
            );
            chosen.push(def);
        }
    }
    chosen
}

/// The texts of the copied scripts and YAML documents.
fn copied(parsed: &Parsed, copies: &[String]) -> Vec<String> {
    copies.iter().filter_map(|f| text(parsed, f)).collect()
}

/// Skip model data when scanning scripts and documents.
pub(super) fn text(parsed: &Parsed, file: &str) -> Option<String> {
    let data = parsed.tree.data.iter().any(|(rel, _)| rel == file);
    let rhai = std::path::Path::new(file)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("rhai"));
    if data || !(rhai || crate::source::is_yaml(file)) {
        return None;
    }
    let at = (parsed.tree.origins.get(file)).map_or_else(|| parsed.root.join(file), Clone::clone);
    std::fs::read_to_string(at).ok()
}

/// Recognize literal block calls in source and JSON strings.
pub(crate) fn names(text: &str, out: &mut BTreeSet<String>) {
    let lower = text.to_ascii_lowercase();
    for (at, call) in lower.match_indices("block(") {
        let before = text[..at].chars().next_back();
        let own_word = !before.is_some_and(|c| c.is_alphanumeric() || c == '_');
        if !own_word && !lower[..at].ends_with("run_") {
            continue;
        }
        let rest = text[at + call.len()..].trim_start();
        let rest = rest.strip_prefix('\\').unwrap_or(rest);
        let Some(rest) = rest.strip_prefix('"') else {
            continue;
        };
        let end = rest.find(['"', '\\']).unwrap_or(rest.len());
        out.insert(rest[..end].to_owned());
    }
    // A `block` entry of a formula set (`{"block":"x"}` as generated).
    for (at, key) in text.match_indices("\"block\":") {
        let rest = text[at + key.len()..].trim_start();
        if let Some(rest) = rest.strip_prefix('"') {
            let end = rest.find('"').unwrap_or(rest.len());
            out.insert(rest[..end].to_owned());
        }
    }
}
