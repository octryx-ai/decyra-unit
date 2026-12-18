//! Where the elements of a model are written: the model file or one of the
//! part files beside it (an input file, a rule base file, a filter group
//! file), with the YAML path inside that file. Found by name in the files as
//! they are written, so an element in an included part points at the part.

use std::path::Path;

use serde_json::{Value, json};

/// The model file and the YAML files beside it, parsed as written.
struct Sources {
    /// (file relative to the unit, its document); the model file first.
    files: Vec<(String, Value)>,
}

impl Sources {
    fn of(root: &Path, model: &str) -> Self {
        let dir = model.rsplit_once('/').map_or("", |(d, _)| d);
        let mut names = vec![model.to_owned()];
        let mut beside: Vec<String> = std::fs::read_dir(root.join(dir))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| format!("{dir}/{}", e.file_name().to_string_lossy()))
            .filter(|f| f != model && decyra_model::data_file::is_yaml(f))
            .collect();
        beside.sort_unstable();
        names.extend(beside);
        let files = (names.into_iter())
            .filter_map(|file| {
                let text = std::fs::read_to_string(root.join(&file)).ok()?;
                let doc = decyra_model::data_file::parse(&file, &text).ok()?;
                Some((file, doc))
            })
            .collect();
        Self { files }
    }

    /// `name` as a key: of `section` in the model file, or at the top of a
    /// part file. The place and the value written there.
    fn keyed(&self, section: Option<&str>, name: &str) -> Option<(Value, &Value)> {
        let (model, doc) = self.files.first()?;
        let inside = section.map_or(doc, |s| &doc[s]);
        if let Some(found) = inside.get(name) {
            let path: Vec<Value> = section
                .into_iter()
                .chain([name])
                .map(|k| json!(k))
                .collect();
            return Some((json!({"file": model, "path": path}), found));
        }
        self.files[1..].iter().find_map(|(file, doc)| {
            let found = doc.as_object()?.get(name)?;
            Some((json!({"file": file, "path": [name]}), found))
        })
    }

    /// The value written at a place found here.
    fn at(&self, place: &Value) -> Option<&Value> {
        let (_, doc) = (self.files.iter()).find(|(file, _)| place["file"] == file.as_str())?;
        (place["path"].as_array()?.iter()).try_fold(doc, |value, key| match key {
            Value::String(k) => value.get(k),
            other => value.get(usize::try_from(other.as_u64()?).ok()?),
        })
    }

    /// The item named `name` of the list `section` of the model file, or of
    /// a part file that is a list (or one such item).
    fn listed(&self, section: &str, name: &str) -> Option<(String, Vec<Value>)> {
        let named = |item: &Value| item["name"] == name;
        let (model, doc) = self.files.first()?;
        if let Some(i) = doc[section]
            .as_array()
            .and_then(|l| l.iter().position(named))
        {
            return Some((model.clone(), vec![json!(section), json!(i)]));
        }
        self.files[1..].iter().find_map(|(file, doc)| match doc {
            Value::Array(list) => {
                let i = list.iter().position(named)?;
                Some((file.clone(), vec![json!(i)]))
            }
            other => named(other).then(|| (file.clone(), Vec::new())),
        })
    }
}

/// Adds a `place` to every element of the view of the model at `model`.
pub(super) fn add(root: &Path, model: &str, kind: &str, view: &mut Value) {
    let sources = Sources::of(root, model);
    match kind {
        "fuzzy" => fuzzy(&sources, view),
        "classify" => classify(&sources, view),
        _ => filters(&sources, view),
    }
}

fn each<'v>(view: &'v mut Value, key: &str) -> impl Iterator<Item = &'v mut Value> {
    view[key].as_array_mut().into_iter().flatten()
}

fn name_of(item: &Value) -> String {
    item["name"].as_str().unwrap_or_default().to_owned()
}

fn fuzzy(sources: &Sources, view: &mut Value) {
    for section in ["inputs", "outputs"] {
        for var in each(view, section) {
            let Some((place, written)) = sources.keyed(Some(section), &name_of(var)) else {
                continue;
            };
            for term in each(var, "terms") {
                // A term written in the variable's own `terms` map.
                if written["terms"].get(name_of(term)).is_some() {
                    let mut at = place.clone();
                    extend(&mut at, &[json!("terms"), json!(name_of(term))]);
                    term["place"] = at;
                }
            }
            var["place"] = place;
        }
    }
    for base in each(view, "ruleBases") {
        let Some((file, path)) = sources.listed("ruleBases", &name_of(base)) else {
            continue;
        };
        let place = json!({"file": file, "path": path});
        for rule in each(base, "rules") {
            let source = rule["source"].clone();
            let mut at = place.clone();
            if let Some(n) = source.get("rule") {
                extend(&mut at, &[json!("rules"), n.clone()]);
            } else {
                let (t, r) = (source["table"].clone(), source["row"].clone());
                extend(&mut at, &[json!("tables"), t, json!("rows"), r]);
            }
            rule["place"] = at;
        }
        base["place"] = place;
    }
}

fn classify(sources: &Sources, view: &mut Value) {
    for classifier in each(view, "classifiers") {
        let own = sources.listed("classifiers", &name_of(classifier));
        if let Some((file, path)) = &own {
            classifier["place"] = json!({"file": file, "path": path});
        }
        // The rows stand at the classifier itself or at the shared table it names.
        let table = classifier["table"].as_str().map(str::to_owned);
        let shared = table.and_then(|t| sources.keyed(Some("tables"), &t));
        if let Some((place, written)) = &shared {
            classifier["rowsPlace"] = place.clone();
            row_places(classifier, place, written);
        } else if let Some((file, path)) = own {
            let place = json!({"file": file, "path": path});
            let written = sources.at(&place).cloned().unwrap_or(Value::Null);
            row_places(classifier, &place, &written);
        }
    }
}

/// Keys that make a written table a table with settings (else it is the
/// map class → values itself).
const TABLE_KEYS: [&str; 4] = ["entries", "lookup", "numericRanges", "categories"];

/// A place on every row whose values stand in one spot: `class: values` of
/// a map, or `values` of a list item (a `lookup` has one key per value).
fn row_places(classifier: &mut Value, place: &Value, written: &Value) {
    let settings = written.as_object().is_some_and(|w| {
        w.contains_key("name") || w.keys().any(|k| TABLE_KEYS.contains(&k.as_str()))
    });
    let (entries, prefix): (&Value, &[Value]) = if settings {
        (&written["entries"], &[json!("entries")])
    } else {
        (written, &[])
    };
    for (n, row) in each(classifier, "rows").enumerate() {
        let to = row["to"]
            .as_str()
            .map_or_else(|| row["to"].to_string(), str::to_owned);
        let spot = match entries {
            Value::Object(map) if map.contains_key(&to) => vec![json!(to)],
            Value::Array(list) if list.get(n).is_some_and(|item| item["to"] == row["to"]) => {
                vec![json!(n), json!("values")]
            }
            _ => continue,
        };
        let mut at = place.clone();
        extend(&mut at, prefix);
        extend(&mut at, &spot);
        row["place"] = at;
    }
    if settings && written.get("default").is_some() {
        let mut at = place.clone();
        extend(&mut at, &[json!("default")]);
        classifier["defaultPlace"] = at;
    }
}

fn filters(sources: &Sources, view: &mut Value) {
    for filter in each(view, "filters") {
        let source = filter["source"].clone();
        let place = if let Some(k) = source.get("filters") {
            (sources.files.first()).map(|(file, _)| json!({"file": file, "path": ["filters", k]}))
        } else {
            let group = source["group"].as_str().unwrap_or_default();
            sources.keyed(None, group).map(|(mut place, _)| {
                extend(&mut place, &[source["index"].clone()]);
                place
            })
        };
        if let Some(place) = place {
            filter["place"] = place;
        }
    }
}

/// Appends `more` to the path of `place`.
fn extend(place: &mut Value, more: &[Value]) {
    if let Some(path) = place["path"].as_array_mut() {
        path.extend(more.iter().cloned());
    }
}
