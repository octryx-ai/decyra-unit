//! The service's answers and statuses, on the example unit: through the
//! router (token, limits, paths) and the request handler.

use std::path::Path;

use serde_json::{Value, json};
use tiny_http::{Header, Method, Request, TestRequest};

use super::{Settings, handle::State, respond, route};

const TOKEN: &str = "a-token-for-the-tests";

fn examples() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples")
}

fn state(max_body: usize) -> State {
    State::new(Settings {
        root: Some(examples()),
        token: TOKEN.to_owned(),
        max_body,
    })
}

/// A `POST /workbench` with `token` and `body`, through the router.
fn post(state: &State, token: Option<&str>, body: &Value) -> (u16, Value) {
    // The test request keeps its body for the program's life.
    let text: &'static str = Box::leak(body.to_string().into_boxed_str());
    let mut request = TestRequest::new()
        .with_method(Method::Post)
        .with_path("/workbench")
        .with_body(text);
    if let Some(token) = token {
        let value = format!("Bearer {token}");
        request = request.with_header(Header::from_bytes("Authorization", value).unwrap());
    }
    let mut request: Request = request.into();
    route(state, &mut request)
}

fn ask(body: &Value) -> (u16, Value) {
    post(&state(1 << 20), Some(TOKEN), body)
}

/// The example unit's files as a request sends them.
fn files() -> Value {
    fn walk(base: &Path, dir: &Path, out: &mut serde_json::Map<String, Value>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                let rel = path
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                out.insert(rel, json!(std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let root = examples().join("shop-risk");
    let mut out = serde_json::Map::new();
    walk(&root, &root, &mut out);
    Value::Object(out)
}

#[test]
fn nothing_is_answered_without_the_token() {
    let body = json!({"command": "describe", "unit": {"folder": "shop-risk"}});
    assert_eq!(post(&state(1 << 20), None, &body).0, 401);
    assert_eq!(
        post(&state(1 << 20), Some("another-token-of-a-guest"), &body).0,
        401
    );
    // The token as a prefix of a longer one is no token either.
    let longer = format!("{TOKEN}x");
    assert_eq!(post(&state(1 << 20), Some(&longer), &body).0, 401);
    assert_eq!(ask(&body).0, 200);
}

#[test]
fn health_needs_no_token_and_names_the_core() {
    let mut request: Request = TestRequest::new().with_path("/health").into();
    let (status, health) = route(&state(1 << 20), &mut request);
    assert_eq!(status, 200);
    assert_eq!(health["status"], json!("ok"));
    assert_eq!(health["version"], json!(env!("CARGO_PKG_VERSION")));
    assert!(health["catalogue"].is_string(), "{health}");
}

#[test]
fn a_named_folder_answers_and_the_id_comes_back() {
    let (status, answer) =
        ask(&json!({"id": "r1", "command": "run", "unit": {"folder": "shop-risk"}}));
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["id"], json!("r1"));
    assert_eq!(answer["results"].as_array().unwrap().len(), 2);
    // A folder outside the root, or without a unit, is not found.
    for name in ["../examples/shop-risk/..", "nothing-here", "/etc"] {
        let (status, _) = ask(&json!({"command": "describe", "unit": {"folder": name}}));
        assert_eq!(status, 404, "{name}");
    }
}

#[test]
fn a_unit_sent_as_files_answers_like_its_folder() {
    let sent = ask(&json!({"command": "run", "unit": {"files": files()}}));
    let named = ask(&json!({"command": "run", "unit": {"folder": "shop-risk"}}));
    assert_eq!(sent.0, 200, "{}", sent.1);
    assert_eq!(sent.1["results"], named.1["results"]);
    // A file path that leaves the unit is refused before anything is written.
    let (status, answer) =
        ask(&json!({"command": "run", "unit": {"files": {"../x.yaml": "a: 1"}}}));
    assert_eq!(status, 400, "{answer}");
}

#[test]
fn an_overlay_is_laid_over_and_said() {
    let file = "sequence/02-rules/model.yaml";
    let text = std::fs::read_to_string(examples().join("shop-risk").join(file)).unwrap();
    let wider = text.replace("big:  {ramp: [100, 500]}", "big:  {ramp: [200, 600]}");
    let (status, answer) = ask(&json!({"command": "model", "step": "02-rules",
        "unit": {"folder": "shop-risk"}, "overlay": {file: wider}}));
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["overlay"], json!(true));
    assert_eq!(
        answer["model"]["inputs"][0]["terms"][0]["params"],
        json!([200.0, 600.0])
    );
}

#[test]
fn a_unit_that_does_not_load_is_422_but_check_answers() {
    let mut broken = files();
    broken["sequence/03-score/step.yaml"] = json!("- score: SUM(\n");
    let (status, answer) = ask(&json!({"command": "describe", "unit": {"files": broken.clone()}}));
    assert_eq!(status, 422, "{answer}");
    assert_eq!(
        answer["problems"][0]["file"],
        json!("sequence/03-score/step.yaml")
    );
    let (status, answer) = ask(&json!({"command": "check", "unit": {"files": broken}}));
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["problems"].as_array().unwrap().len(), 1);
}

#[test]
fn malformed_requests_and_limits_have_their_status() {
    assert_eq!(
        ask(&json!({"command": "explode", "unit": {"folder": "shop-risk"}})).0,
        400
    );
    assert_eq!(ask(&json!({"command": "describe"})).0, 400);
    assert_eq!(
        ask(&json!({"command": "run", "case": "no such case", "unit": {"folder": "shop-risk"}})).0,
        400
    );
    // `reload` is a stdio command: the service loads what a request names.
    assert_eq!(
        ask(&json!({"command": "reload", "unit": {"folder": "shop-risk"}})).0,
        400
    );
    let small = state(64);
    let body = json!({"command": "describe", "unit": {"files": files()}});
    assert_eq!(post(&small, Some(TOKEN), &body).0, 413);
    let mut other: Request = TestRequest::new().with_path("/elsewhere").into();
    assert_eq!(route(&small, &mut other).0, 404);
}

#[test]
fn a_client_that_offers_http2_gets_its_answer() {
    use std::io::{Read, Write};
    // Java's HTTP client offers an upgrade to HTTP/2 on every plain request and
    // keeps the connection open after the body: the answer must not wait for
    // the connection to close.
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let address = server.server_addr().to_ip().unwrap();
    let state = state(1 << 20);
    let worker = std::thread::spawn(move || respond(&state, server.recv().unwrap()));
    let body = json!({"command": "version", "unit": {}}).to_string();
    let mut client = std::net::TcpStream::connect(address).unwrap();
    client
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    write!(
        client,
        "POST /workbench HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {TOKEN}\r\n\
         Connection: Upgrade, HTTP2-Settings\r\nUpgrade: h2c\r\nHTTP2-Settings: AAMAAABkAAQBAAAAAAIAAAAA\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut answer = [0u8; 15];
    client.read_exact(&mut answer).unwrap();
    assert_eq!(&answer, b"HTTP/1.1 200 OK");
    worker.join().unwrap();
}
