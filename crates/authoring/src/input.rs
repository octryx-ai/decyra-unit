//! Translate stream triggers and shared settings into entrypoints.

use decyra_model::Code;
use serde_json::{Map, Value, json};

use crate::fields::{At, Problems, known_keys, map, number, text};
use crate::source::Src;

const TRIGGERS: [&str; 6] = ["http", "queue", "cron", "feed", "via", "run"];

pub(crate) struct Input {
    /// `http`, `queue`, `cron`, `feed`, `via` or `run`.
    pub trigger: String,
    /// One line for lists and charts, e.g. `POST /score`.
    pub summary: String,
    /// HTTP (`http`, `feed`): method and path of each route, in order.
    pub routes: Vec<(String, String)>,
    /// The entrypoint spec without `pipelineRef`.
    pub spec: Map<String, Value>,
    pub budget_ms: Option<u64>,
    /// Optional target stream for a run or unmatched feed.
    pub feed_else: Option<String>,
    pub src: Src,
}

pub(crate) fn parse(value: &Value, at: &At, p: &mut Problems) -> Option<Input> {
    let input = map(value, at, p)?;
    known_keys(input, &crate::schema::INPUT.names(), at, p);
    let found: Vec<&str> = TRIGGERS
        .into_iter()
        .filter(|t| input.contains_key(*t))
        .collect();
    let [trigger] = found.as_slice() else {
        let message = format!("input: expected exactly one of [{}]", TRIGGERS.join(", "));
        p.push(at.problem(Code::Authoring, message));
        return None;
    };
    let (mut spec, summary, feed_else) =
        trigger_spec(trigger, &input[*trigger], &at.key(trigger), p)?;
    common(input, &mut spec, at, p);
    background(input, trigger, &mut spec, at, p);
    crate::input_names::apply(input, trigger, &mut spec, at, p);
    let runs = text(input, "runs", at, p);
    if runs.is_some() && feed_else.is_some() {
        p.push(
            at.key("runs")
                .problem(Code::Authoring, "a feed runs its `else` stream"),
        );
    }
    let feed_else = feed_else.or(runs);
    Some(Input {
        trigger: (*trigger).to_owned(),
        summary,
        routes: routes(&input[*trigger], &spec),
        spec,
        budget_ms: number(input, "budget_ms", at, p),
        feed_else,
        src: at.src(),
    })
}

type TriggerSpec = (Map<String, Value>, String, Option<String>);

fn trigger_spec(trigger: &str, value: &Value, at: &At, p: &mut Problems) -> Option<TriggerSpec> {
    match (trigger, value) {
        ("http", Value::String(route)) => http(route, Map::new(), at, p),
        ("http", Value::Object(config)) => http_config(config, at, p),
        ("http", Value::Array(items)) => http_list(items, at, p),
        ("cron", Value::String(schedule)) => {
            let spec = Map::from_iter([
                ("type".into(), json!("cron")),
                ("schedule".into(), json!(schedule)),
            ]);
            Some((spec, format!("cron {schedule}"), None))
        }
        ("queue" | "cron", Value::Object(config)) => {
            let default = if trigger == "queue" { "sqs" } else { "cron" };
            let kind = config
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or(default)
                .to_owned();
            let mut spec = config.clone();
            spec.insert("type".into(), json!(kind));
            let summary = match config.get("schedule").and_then(Value::as_str) {
                Some(schedule) if trigger == "cron" => format!("cron {schedule}"),
                _ => format!("{trigger} ({kind})"),
            };
            Some((spec, summary, None))
        }
        ("feed", Value::Object(config)) => feed(config, at, p),
        ("via", Value::String(stream)) => Some((Map::new(), format!("via {stream}"), None)),
        ("run", Value::Bool(true)) => Some((Map::new(), "run by hand".to_owned(), None)),
        _ => {
            p.push(at.problem(Code::Authoring, format!("{trigger}: unexpected form")));
            None
        }
    }
}

/// `{method, path, <further settings>}` of the `http` trigger.
fn http_config(config: &Map<String, Value>, at: &At, p: &mut Problems) -> Option<TriggerSpec> {
    let method = text(config, "method", at, p)?;
    let route = format!("{method} {}", text(config, "path", at, p)?);
    let rest = (config.iter()).filter(|(k, _)| !matches!(k.as_str(), "method" | "path"));
    let rest = rest.map(|(k, v)| (k.clone(), v.clone())).collect();
    http(&route, rest, at, p)
}

/// `"POST /path"` with further settings of the `http` trigger.
fn http(
    route: &str,
    mut spec: Map<String, Value>,
    at: &At,
    p: &mut Problems,
) -> Option<TriggerSpec> {
    let Some((method, path)) = route
        .split_once(' ')
        .filter(|(_, path)| path.starts_with('/'))
    else {
        p.push(at.problem(Code::Authoring, "http: expected `METHOD /path`"));
        return None;
    };
    spec.insert("type".into(), json!("http"));
    spec.insert("method".into(), json!(method));
    spec.insert("path".into(), json!(path));
    Some((spec, route.to_owned(), None))
}

/// Keep the first route as the default and reject duplicates.
fn http_list(items: &[Value], at: &At, p: &mut Problems) -> Option<TriggerSpec> {
    let routes: Option<Vec<&str>> = items.iter().map(Value::as_str).collect();
    let Some(routes) = routes.filter(|r| !r.is_empty()) else {
        let message = "http: expected `METHOD /path` or a list of them";
        p.push(at.problem(Code::Authoring, message));
        return None;
    };
    let mut first = None;
    for (i, route) in routes.iter().enumerate() {
        if routes[..i].contains(route) {
            p.push(at.problem(Code::Authoring, format!("http: '{route}' listed twice")));
        }
        first = first.or(http(route, Map::new(), at, p));
    }
    first.map(|(spec, _, _)| (spec, routes.join(", "), None))
}

/// Method and path of each route of an `http` or `feed` input.
fn routes(trigger: &Value, spec: &Map<String, Value>) -> Vec<(String, String)> {
    if spec.get("type") != Some(&json!("http")) {
        return Vec::new();
    }
    let split = |route: &str| {
        route
            .split_once(' ')
            .map(|(m, p)| (m.to_owned(), p.to_owned()))
    };
    if let Value::Array(items) = trigger {
        return items
            .iter()
            .filter_map(Value::as_str)
            .filter_map(split)
            .collect();
    }
    let field = |key: &str| spec.get(key).and_then(Value::as_str).map(str::to_owned);
    field("method").zip(field("path")).into_iter().collect()
}

/// Configure workers for processing after the HTTP response.
fn background(
    input: &Map<String, Value>,
    trigger: &str,
    spec: &mut Map<String, Value>,
    at: &At,
    p: &mut Problems,
) {
    let Some(value) = input.get("background") else {
        return;
    };
    let at = at.key("background");
    if !matches!(trigger, "http" | "feed") {
        let message = "background: only on an `http` or `feed` input";
        p.push(at.problem(Code::Authoring, message));
    }
    if let Some(pool) = map(value, &at, p) {
        known_keys(pool, &crate::schema::BACKGROUND.names(), &at, p);
        spec.insert("background".into(), value.clone());
    }
}

/// `feed: {http: "POST /x", by: kind, streams: {value: stream}, else: stream}`.
fn feed(config: &Map<String, Value>, at: &At, p: &mut Problems) -> Option<TriggerSpec> {
    known_keys(config, &crate::schema::FEED.names(), at, p);
    let route = text(config, "http", at, p)?;
    let (mut spec, summary, _) = http(&route, Map::new(), at, p)?;
    let (Some(by), Some(otherwise)) = (text(config, "by", at, p), text(config, "else", at, p))
    else {
        p.push(at.problem(Code::Authoring, "feed: expected `by` and `else`"));
        return None;
    };
    let streams = config.get("streams").cloned().unwrap_or_else(|| json!({}));
    spec.insert("routeBy".into(), json!({"field": by, "pipelines": streams}));
    Some((spec, format!("{summary} (feed)"), Some(otherwise)))
}

const ENTRYPOINT_KEYS: [(&str, &str); 6] = [
    ("schema", "inputSchema"),
    ("tenant_field", "tenantField"),
    ("status", "respondStatus"),
    ("empty_body", "emptyBody"),
    ("server_timing", "serverTiming"),
    ("tenant_streams", "tenantPipelines"),
];

/// The keys every trigger takes, in the entrypoint's own names.
fn common(input: &Map<String, Value>, spec: &mut Map<String, Value>, at: &At, p: &mut Problems) {
    if let Some(contract) = input.get("contract") {
        match contract {
            Value::String(stream) => spec.insert("inputRef".into(), json!(stream)),
            other => spec.insert("input".into(), other.clone()),
        };
    }
    if let Some(fallback) = input.get("fallback") {
        match fallback {
            Value::String(stream) => spec.insert("fallbackRef".into(), json!(stream)),
            other => spec.insert(
                "fallbackResponse".into(),
                fallback_response(other, &at.key("fallback"), p),
            ),
        };
    }
    for (key, name) in ENTRYPOINT_KEYS {
        if let Some(value) = input.get(key) {
            spec.insert(name.into(), value.clone());
        }
    }
    if let Some(route) = input.get("route").and_then(|r| map(r, &at.key("route"), p)) {
        let field = route.get("by").cloned().unwrap_or(Value::Null);
        let streams = route.get("streams").cloned().unwrap_or_else(|| json!({}));
        spec.insert(
            "routeBy".into(),
            json!({"field": field, "pipelines": streams}),
        );
    }
}

/// `{status, body | script, on_invalid_input}`: `script: <file>` becomes
/// `script: {file}`.
fn fallback_response(value: &Value, at: &At, p: &mut Problems) -> Value {
    let Some(fallback) = map(value, at, p) else {
        return Value::Null;
    };
    known_keys(fallback, &crate::schema::FALLBACK.names(), at, p);
    let mut out = fallback.clone();
    if let Some(on) = out.remove("on_invalid_input") {
        out.insert("onInvalidInput".into(), on);
    }
    if let Some(file) = text(fallback, "script", at, p) {
        if fallback.contains_key("body") {
            let message = "fallback: give `body` or `script`, not both";
            p.push(at.key("script").problem(Code::Authoring, message));
        }
        out.insert("script".into(), json!({"file": file}));
    }
    Value::Object(out)
}
