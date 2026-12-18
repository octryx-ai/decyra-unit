//! `serve --workbench`: the workbench commands over HTTP, for a host that
//! cannot start the binary beside the unit (a web application's backend).
//!
//! `POST /workbench` with `Authorization: Bearer <token>` and a JSON body
//! `{"id", "command", …options, "unit": {"files": {path: text}} |
//! {"folder": name}, "overlay"?: {path: text}}` gives the command's answer
//! with `id` echoed. `GET /health` gives `{status, version, catalogue}`
//! without a token. Status: 200 answered (also with problems), 400
//! malformed, unknown command or an error of the command, 401 no or a wrong
//! token, 404 unknown folder or path, 413 body over the limit, 422 the unit
//! does not load (the problems are the answer). A token is always needed:
//! the service does not start without one.

use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};
use tiny_http::{Header, Method, Request, Response, Server};

mod cache;
mod handle;
#[cfg(test)]
mod tests;

/// The largest request body (8 MiB) unless `--max-body` says otherwise.
const MAX_BODY: usize = 8 * 1024 * 1024;
/// Requests answered at the same time.
const WORKERS: usize = 4;

/// What the service runs with.
pub(super) struct Settings {
    /// Folders a request may name with `unit: {folder}` live here.
    pub root: Option<PathBuf>,
    token: String,
    max_body: usize,
}

/// `serve --workbench [--listen <addr>] [--root <dir>] [--token-file <file>]
/// [--max-body <bytes>]`; the token comes from the file or from
/// `DECYRA_UNIT_TOKEN`. Runs until the process is stopped.
pub(super) fn serve(args: &[String]) -> (Value, i32) {
    let (listen, settings) = match settings(args) {
        Ok(read) => read,
        Err(why) => return usage(&why),
    };
    let server = match Server::http(&listen) {
        Ok(server) => Arc::new(server),
        Err(e) => {
            return (
                json!({"error": format!("cannot listen on {listen}: {e}")}),
                1,
            );
        }
    };
    let state = Arc::new(handle::State::new(settings));
    eprintln!("decyra-unit workbench service on http://{listen}");
    let workers: Vec<_> = (0..WORKERS)
        .map(|_| {
            let (server, state) = (Arc::clone(&server), Arc::clone(&state));
            std::thread::spawn(move || {
                while let Ok(request) = server.recv() {
                    respond(&state, request);
                }
            })
        })
        .collect();
    for worker in workers {
        let _ = worker.join();
    }
    (Value::Null, 0)
}

/// The address to listen on and the settings, from the arguments.
fn settings(args: &[String]) -> Result<(String, Settings), String> {
    let mut listen = "127.0.0.1:8147".to_owned();
    let (mut root, mut token_file, mut max_body) = (None, None, MAX_BODY);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        match (flag.as_str(), it.next()) {
            ("--listen", Some(v)) => listen.clone_from(v),
            ("--root", Some(v)) => root = Some(PathBuf::from(v)),
            ("--token-file", Some(v)) => token_file = Some(PathBuf::from(v)),
            ("--max-body", Some(v)) => max_body = v.parse().unwrap_or(MAX_BODY),
            _ => return Err(format!("unknown or incomplete option '{flag}'")),
        }
    }
    let token = match token_file {
        Some(file) => std::fs::read_to_string(&file).unwrap_or_default(),
        None => std::env::var("DECYRA_UNIT_TOKEN").unwrap_or_default(),
    };
    let token = token.trim().to_owned();
    if token.len() < 16 {
        return Err(
            "a token of at least 16 characters is needed (--token-file or DECYRA_UNIT_TOKEN)"
                .into(),
        );
    }
    Ok((
        listen,
        Settings {
            root,
            token,
            max_body,
        },
    ))
}

fn usage(why: &str) -> (Value, i32) {
    let usage = "decyra-unit serve --workbench [--listen <addr>] [--root <dir>] [--token-file <file>] [--max-body <bytes>]";
    (json!({"error": format!("{why}; usage: {usage}")}), 2)
}

/// Answers one request; a failure to send is the caller's (it went away).
fn respond(state: &handle::State, mut request: Request) {
    let (status, answer) = route(state, &mut request);
    let json = Header::from_bytes("Content-Type", "application/json").ok();
    let mut response = Response::from_string(answer.to_string()).with_status_code(status);
    if let Some(header) = json {
        response = response.with_header(header);
    }
    let _ = request.respond(response);
}

fn route(state: &handle::State, request: &mut Request) -> (u16, Value) {
    let path = request
        .url()
        .split('?')
        .next()
        .unwrap_or_default()
        .to_owned();
    match (request.method(), path.as_str()) {
        (Method::Get, "/health") => (200, handle::State::health()),
        (Method::Post, "/workbench") => {
            if !authorized(request, &state.settings.token) {
                return (401, json!({"error": "a valid bearer token is needed"}));
            }
            let limit = state.settings.max_body;
            if request.body_length().is_some_and(|n| n > limit) {
                return (
                    413,
                    json!({"error": format!("the request is larger than {limit} bytes")}),
                );
            }
            match body(request, limit) {
                Ok(body) if body.len() > limit => (
                    413,
                    json!({"error": format!("the request is larger than {limit} bytes")}),
                ),
                Ok(body) => state.answer(&body),
                Err(why) => (400, json!({"error": why})),
            }
        }
        _ => (404, json!({"error": "POST /workbench or GET /health"})),
    }
}

/// The request's body, read to its declared length (at most one byte over
/// `limit`). A client that offers a protocol upgrade (Java's HTTP client
/// offers HTTP/2 on every plain request) keeps its connection open after the
/// body, so the body ends at its length, not at the end of the stream; the
/// offer itself is not taken, the answer is plain HTTP/1.1.
fn body(request: &mut Request, limit: usize) -> Result<Vec<u8>, String> {
    let upgrade = (request.headers().iter()).any(|h| {
        h.field.equiv("Connection") && h.value.as_str().to_ascii_lowercase().contains("upgrade")
    });
    let most = match request.body_length() {
        Some(length) => length.min(limit + 1),
        None if upgrade => return Err("the request needs a Content-Length".into()),
        None => limit + 1,
    };
    let mut body = Vec::new();
    (request.as_reader().take(most as u64))
        .read_to_end(&mut body)
        .map_err(|e| format!("the request could not be read: {e}"))?;
    Ok(body)
}

/// `Authorization: Bearer <token>` with the service's token, compared
/// without stopping at the first different character.
fn authorized(request: &Request, token: &str) -> bool {
    let given = (request.headers().iter())
        .find(|h| h.field.equiv("Authorization"))
        .and_then(|h| h.value.as_str().strip_prefix("Bearer "))
        .unwrap_or_default();
    let (a, b) = (given.as_bytes(), token.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}
