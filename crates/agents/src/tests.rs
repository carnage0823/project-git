use std::path::Path;
use std::sync::{Arc, Mutex};

use branchboard_core::action::{Action, ActionDesk, Decision, Proposal, Requester};
use branchboard_core::{Git, Repository, Result};
use branchboard_testkit::TestRepo;
use serde_json::{Value, json};

use crate::{AgentServer, Host};

struct App {
    desk: ActionDesk,
    project: Option<Repository>,
    offered: Mutex<Vec<String>>,
}

impl Host for App {
    fn project(&self) -> Option<Repository> {
        self.project.clone()
    }
    fn label(&self, _: &Path) -> Option<String> {
        Some("Claude".into())
    }
    fn propose(&self, project: Repository, name: String, action: Action) -> Result<Proposal> {
        self.desk.propose(project, Requester::Agent { name }, action)
    }
    fn decision(&self, id: u64) -> Decision {
        self.desk.decision(id)
    }
    fn offer_message(&self, _: &Path, message: String) {
        self.offered.lock().unwrap().push(message);
    }
}

struct Fixture {
    app: Arc<App>,
    server: AgentServer,
}

fn start(repo: Option<&TestRepo>) -> Fixture {
    let git = Git::locate().unwrap();
    let project = repo.map(|repo| Repository::open(git, repo.folder()).unwrap());
    let app = Arc::new(App { desk: ActionDesk::default(), project, offered: Mutex::default() });
    let server = AgentServer::start(0, "right".into(), app.clone()).unwrap();
    Fixture { app, server }
}

impl Fixture {
    fn send(&self, headers: &[(&str, &str)], body: &str) -> (u16, Option<String>, Value) {
        let agent: ureq::Agent =
            ureq::Agent::config_builder().http_status_as_error(false).build().into();
        let mut request = agent.post(format!("http://127.0.0.1:{}/mcp", self.server.port()));
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let mut answer = request.send(body).unwrap();
        let session = answer.headers().get("mcp-session-id");
        let session = session.map(|value| value.to_str().unwrap().to_owned());
        let text = answer.body_mut().read_to_string().unwrap();
        let body = serde_json::from_str(&text).unwrap_or(Value::Null);
        (answer.status().as_u16(), session, body)
    }

    /// Sends a request in the newest form.
    fn ask(&self, method: &str, mut params: Value) -> (u16, Value) {
        params["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientInfo": { "name": "Robo\u{202e}<b>", "version": "1" },
            "io.modelcontextprotocol/clientCapabilities": {},
        });
        let name = params["name"].as_str().unwrap_or("none").to_owned();
        let headers = [
            ("Authorization", "Bearer right"),
            ("Content-Type", "application/json"),
            ("MCP-Protocol-Version", "2026-07-28"),
            ("Mcp-Method", method),
            ("Mcp-Name", &name),
        ];
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let (status, _, body) = self.send(&headers, &body.to_string());
        (status, body)
    }

    /// Whether it worked, and what it said.
    fn call(&self, name: &str, arguments: Value) -> (bool, String) {
        let (status, body) =
            self.ask("tools/call", json!({ "name": name, "arguments": arguments }));
        assert_eq!(status, 200, "{body}");
        let result = &body["result"];
        let text = result["content"][0]["text"].as_str().unwrap().to_owned();
        (result["isError"] == false, text)
    }
}

const GOOD: [(&str, &str); 2] =
    [("Authorization", "Bearer right"), ("Content-Type", "application/json")];
const PING: &str = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;

#[test]
fn turns_away_strangers_and_web_pages() {
    let app = start(None);
    assert_eq!(app.send(&GOOD, PING).0, 200);
    let json = GOOD[1];
    assert_eq!(app.send(&[json], PING).0, 401);
    assert_eq!(app.send(&[json, ("Authorization", "Bearer wrong")], PING).0, 401);
    assert_eq!(app.send(&[json, ("Authorization", "Bearer ")], PING).0, 401);
    assert_eq!(app.send(&[GOOD[0], json, ("Origin", "https://evil.example")], PING).0, 403);
    assert_eq!(app.send(&[GOOD[0], json, ("Host", "evil.example")], PING).0, 403);
    assert_eq!(app.send(&[GOOD[0], ("Content-Type", "text/plain")], PING).0, 415);
    let address = format!("http://127.0.0.1:{}/mcp", app.server.port());
    let get = ureq::get(&address).header("Authorization", "Bearer right").call();
    assert!(matches!(get, Err(ureq::Error::StatusCode(405))));
}

#[test]
fn follows_the_current_protocol() {
    let app = start(None);
    let (status, body) = app.ask("server/discover", json!({}));
    assert_eq!((status, &body["result"]["resultType"]), (200, &json!("complete")));
    assert_eq!(body["result"]["supportedVersions"], json!(["2026-07-28"]));
    let (_, body) = app.ask("tools/list", json!({}));
    assert_eq!(body["result"]["tools"].as_array().unwrap().len(), 5);
    assert_eq!(app.ask("tools/call", json!({ "name": "approve" })).1["error"]["code"], -32602);
    let (status, body) = app.ask("resources/list", json!({}));
    assert_eq!((status, &body["error"]["code"]), (404, &json!(-32601)));

    let notice = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    assert_eq!(app.send(&GOOD, notice).0, 202);
    assert_eq!(app.send(&GOOD, "{").2["error"]["code"], -32700);
    assert_eq!(app.send(&GOOD, "[]").2["error"]["code"], -32600);

    let modern = |version: &str| {
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": { "_meta": {
            "io.modelcontextprotocol/protocolVersion": version } } })
        .to_string()
    };
    let (status, _, body) = app.send(&GOOD, &modern("2026-07-28"));
    assert_eq!((status, &body["error"]["code"]), (400, &json!(-32020)));
    let (status, _, body) = app.send(&GOOD, &modern("2030-01-01"));
    assert_eq!((status, &body["error"]["code"]), (400, &json!(-32022)));
    assert_eq!(body["error"]["data"]["requested"], "2030-01-01");
}

#[test]
fn serves_older_agents_and_keeps_their_name() {
    let repo = TestRepo::with_commit();
    let app = start(Some(&repo));
    let hello = json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {},
        "clientInfo": { "name": "old-robot", "version": "1" } } });
    let (_, session, body) = app.send(&GOOD, &hello.to_string());
    assert_eq!(body["result"]["protocolVersion"], "2025-06-18");
    let session = session.unwrap();
    let headers =
        [GOOD[0], GOOD[1], ("Mcp-Session-Id", &*session), ("MCP-Protocol-Version", "2025-06-18")];
    let ask = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
        "name": "propose_action", "arguments": { "kind": "createBranch", "branch": "idea" } } });
    let (_, _, body) = app.send(&headers, &ask.to_string());
    assert_eq!(body["result"]["isError"], false);
    assert!(body["result"].get("resultType").is_none());
    let waiting = app.app.desk.waiting(app.app.project.as_ref().unwrap());
    assert_eq!(waiting[0].requester, Requester::Agent { name: "old-robot".into() });
}

#[test]
fn an_agent_asks_and_only_the_person_decides() {
    let repo = TestRepo::with_commit();
    repo.write("secret-plan.txt", "contents stay here");
    let app = start(Some(&repo));
    let (worked, status) = app.call("project_status", json!({}));
    assert!(worked && status.contains("secret-plan.txt") && status.contains("Claude"));
    assert!(!status.contains("contents stay here"));

    let (worked, text) =
        app.call("propose_action", json!({ "kind": "createBranch", "branch": "idea" }));
    assert!(worked, "{text}");
    let id = serde_json::from_str::<Value>(&text).unwrap()["id"].as_u64().unwrap();
    assert!(app.call("proposal_result", json!({ "id": id })).1.contains("waiting"));
    assert_eq!(repo.git(&["branch", "--list", "idea"]), "");

    let waiting = app.app.desk.waiting(app.app.project.as_ref().unwrap());
    // Characters that could disguise the name are gone.
    assert_eq!(waiting[0].requester, Requester::Agent { name: "Robob".into() });
    app.app.desk.approve(id).unwrap();
    assert!(app.call("proposal_result", json!({ "id": id })).1.contains("done"));

    for wrong in [
        json!({ "kind": "discard", "paths": ["secret-plan.txt"] }),
        json!({ "kind": "createBranch", "branch": "x", "approve": true }),
        json!({ "kind": "switchBranch", "branch": "missing" }),
    ] {
        assert!(!app.call("propose_action", wrong).0);
    }
}

#[test]
fn reaches_only_the_project_on_screen() {
    let (repo, other) = TestRepo::with_worktree();
    let stranger = TestRepo::with_commit();
    let app = start(Some(&repo));
    assert!(app.call("project_status", json!({ "folder": other })).0);
    assert!(!app.call("project_status", json!({ "folder": stranger.folder() })).0);
    assert!(!app.call("project_status", json!({ "folder": 5 })).0);
    assert!(app.call("check_clashes", json!({})).0);
    assert!(!start(None).call("project_status", json!({})).0);
}

#[test]
fn an_agent_offers_a_message_but_commits_nothing() {
    let repo = TestRepo::with_commit();
    repo.write("new.txt", "x");
    let app = start(Some(&repo));
    let before = repo.git(&["rev-parse", "HEAD"]);
    let given = json!({ "message": " Add a page\n\nWith\u{1b}[31m text. " });
    assert!(app.call("suggest_commit_message", given).0);
    assert_eq!(*app.app.offered.lock().unwrap(), ["Add a page\n\nWith[31m text."]);
    assert!(!app.call("suggest_commit_message", json!({ "message": " " })).0);
    let elsewhere = json!({ "message": "x", "folder": "/" });
    assert!(!app.call("suggest_commit_message", elsewhere).0);
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
    assert!(app.app.desk.waiting(app.app.project.as_ref().unwrap()).is_empty());
}
