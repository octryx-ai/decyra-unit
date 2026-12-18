//! Validate HTTP listener settings.

use serde_json::{Map, Value};

use crate::fields::{At, Problems, known_keys, map};

/// A `server.yaml` name and its bundle name.
type Renamed = (&'static str, &'static str);

/// Each section with its keys.
const SECTIONS: [(&str, &str, &[Renamed]); 2] = [
    (
        "tls",
        "tls",
        &[
            ("cert", "cert"),
            ("key", "key"),
            ("client_ca", "clientCa"),
            ("client_auth", "clientAuth"),
        ],
    ),
    (
        "keep_alive",
        "keepAlive",
        &[("enabled", "enabled"), ("idle_s", "idleSeconds")],
    ),
];

/// The `Listener` spec of an `http:` block.
pub(crate) fn spec(value: &Value, at: &At, p: &mut Problems) -> Option<Value> {
    let http = map(value, at, p)?;
    known_keys(http, &crate::schema::HTTP.names(), at, p);
    let mut spec = Map::new();
    for (key, renamed, keys) in SECTIONS {
        let Some(section) = http.get(key) else {
            continue;
        };
        let at = at.key(key);
        let Some(section) = map(section, &at, p) else {
            continue;
        };
        let names = match key {
            "tls" => crate::schema::TLS.names(),
            _ => crate::schema::KEEP_ALIVE.names(),
        };
        known_keys(section, &names, &at, p);
        let body = (keys.iter())
            .filter_map(|(name, to)| Some(((*to).to_owned(), section.get(*name)?.clone())))
            .collect();
        spec.insert(renamed.to_owned(), Value::Object(body));
    }
    let scalars = [
        ("http2", "http2"),
        ("max_parallel", "maxParallel"),
        ("port", "port"),
        ("admin_port", "adminPort"),
    ];
    for (key, renamed) in scalars {
        if let Some(value) = http.get(key) {
            spec.insert(renamed.to_owned(), value.clone());
        }
    }
    Some(Value::Object(spec))
}
