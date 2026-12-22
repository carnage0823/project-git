use std::io::{Cursor, Read};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use branchboard_core::{Error, ErrorKind, Result};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::Host;
use crate::protocol::{self, Answer, Headers};

const MAX_BODY: u64 = 4 * 1024 * 1024;
/// So that one slow question doesn't hold up the rest.
const WORKERS: usize = 4;

/// Runs until it is dropped. Only programs on this computer can reach it.
pub struct AgentServer {
    server: Arc<Server>,
    workers: Vec<JoinHandle<()>>,
    port: u16,
}

impl AgentServer {
    /// `port` 0 takes any free one. Every request must carry `token`.
    pub fn start(port: u16, token: String, host: Arc<dyn Host>) -> Result<Self> {
        let server = Server::http(("127.0.0.1", port)).map_err(|error| {
            Error::new(
                ErrorKind::InvalidInput,
                "The connection for agents could not be opened. Another program may be using it.",
            )
            .with_detail(&error.to_string())
        })?;
        let port = server.server_addr().to_ip().map_or(port, |address| address.port());
        let server = Arc::new(server);
        let token: Arc<str> = token.into();
        let workers = (0..WORKERS)
            .map(|_| {
                let (server, token, host) = (server.clone(), token.clone(), host.clone());
                thread::spawn(move || {
                    while let Ok(request) = server.recv() {
                        handle(request, port, &token, &*host);
                    }
                })
            })
            .collect();
        Ok(Self { server, workers, port })
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for AgentServer {
    fn drop(&mut self) {
        for _ in &self.workers {
            self.server.unblock();
        }
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

fn handle(mut request: Request, port: u16, token: &str, host: &dyn Host) {
    let answer = match refusal(&request, port, token) {
        Some(status) => Answer::empty(status),
        None => {
            let mut body = Vec::new();
            let read = request.as_reader().take(MAX_BODY + 1).read_to_end(&mut body);
            if read.is_err() {
                Answer::empty(400)
            } else if body.len() as u64 > MAX_BODY {
                Answer::empty(413)
            } else {
                let find = |name: &'static str| header(&request, name).map(str::to_owned);
                let headers = Headers {
                    version: find("MCP-Protocol-Version"),
                    method: find("Mcp-Method"),
                    name: find("Mcp-Name"),
                    session: find("Mcp-Session-Id"),
                };
                protocol::answer(&headers, &body, host)
            }
        }
    };

    let mut headers = Vec::new();
    let mut add = |name: &str, value: &str| {
        headers.extend(Header::from_bytes(name.as_bytes(), value.as_bytes()));
    };
    let body = answer.body.map(|body| body.to_string()).unwrap_or_default();
    if !body.is_empty() {
        add("Content-Type", "application/json");
    }
    match answer.status {
        401 => add("WWW-Authenticate", "Bearer"),
        405 => add("Allow", "POST"),
        _ => {}
    }
    if let Some(session) = answer.session {
        add("Mcp-Session-Id", &session);
    }
    let length = body.len();
    let body = Cursor::new(body.into_bytes());
    // The other side may have gone away, which is no concern of ours.
    let _ = request.respond(Response::new(answer.status.into(), headers, body, Some(length), None));
}

/// Checks who is asking, before anything they sent is read.
fn refusal(request: &Request, port: u16, token: &str) -> Option<u16> {
    // Web pages can reach local addresses. They always send an origin, and one that
    // disguises its address as this computer still sends its own host name.
    let host = header(request, "Host").unwrap_or_default();
    let ours = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    if header(request, "Origin").is_some() || !ours.iter().any(|name| name == host) {
        return Some(403);
    }
    let sent = header(request, "Authorization").unwrap_or_default();
    let sent = match sent.split_once(' ') {
        Some((kind, value)) if kind.eq_ignore_ascii_case("bearer") => value.trim(),
        _ => "",
    };
    if !same(sent.as_bytes(), token.as_bytes()) {
        return Some(401);
    }
    if request.url() != "/mcp" {
        return Some(404);
    }
    if *request.method() != Method::Post {
        return Some(405);
    }
    let kind = header(request, "Content-Type").unwrap_or_default();
    let kind = kind.split(';').next().unwrap_or_default().trim();
    (!kind.eq_ignore_ascii_case("application/json")).then_some(415)
}

/// Takes equally long wherever the first difference is, so that timing reveals nothing.
fn same(one: &[u8], other: &[u8]) -> bool {
    !other.is_empty()
        && one.len() == other.len()
        && one.iter().zip(other).fold(0, |sum, (a, b)| sum | (a ^ b)) == 0
}

fn header<'a>(request: &'a Request, name: &'static str) -> Option<&'a str> {
    request.headers().iter().find(|item| item.field.equiv(name)).map(|item| item.value.as_str())
}
