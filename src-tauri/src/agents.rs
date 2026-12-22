//! Turns the connection for outside AI agents on and off. It is off until the person asks.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use branchboard_agents::{AgentServer, Host};
use branchboard_core::action::{Action, ActionDesk, Decision, Proposal, Requester};
use branchboard_core::{Error, ErrorKind, Repository, Result};
use branchboard_storage::{Vault, read_or_default, write};
use serde::{Deserialize, Serialize};

use crate::labels::Labels;
use crate::terminal::Link;

/// Always the same, so that agents keep working after a restart.
const PORT: u16 = 47_615;
const TOKEN: &str = "token";

/// The project on screen, which is the only one that agents can reach.
#[derive(Default, Clone)]
pub struct OnScreen(Arc<Mutex<Option<Repository>>>);

impl OnScreen {
    pub fn set(&self, project: Option<Repository>) {
        *lock(&self.0) = project;
    }
}

/// What agents can use. It holds the desk but offers no way to approve.
pub struct Access {
    pub desk: Arc<ActionDesk>,
    pub labels: Arc<Labels>,
    pub on_screen: OnScreen,
    /// Called when an agent asks for something.
    pub asked: Box<dyn Fn() + Send + Sync>,
}

impl Host for Access {
    fn project(&self) -> Option<Repository> {
        lock(&self.on_screen.0).clone()
    }

    fn label(&self, folder: &Path) -> Option<String> {
        self.labels.list().remove(folder)
    }

    fn propose(&self, repository: Repository, name: String, action: Action) -> Result<Proposal> {
        let proposal = self.desk.propose(repository, Requester::Agent { name }, action)?;
        (self.asked)();
        Ok(proposal)
    }

    fn decision(&self, id: u64) -> Decision {
        self.desk.decision(id)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Settings {
    on: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentStatus {
    on: bool,
    /// Why it isn't working, if it should be.
    problem: Option<Error>,
}

/// An agent program whose settings the app knows how to write.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentKind {
    ClaudeCode,
    Codex,
    Other,
}

enum Running {
    Off,
    On(#[allow(dead_code, reason = "it stops when dropped")] AgentServer),
    Failed(Error),
}

pub struct Agents {
    file: PathBuf,
    vault: Box<dyn Vault>,
    access: Arc<Access>,
    port: u16,
    running: Mutex<Running>,
}

impl Agents {
    pub fn new(file: PathBuf, vault: Box<dyn Vault>, access: Access) -> Self {
        let running = Mutex::new(Running::Off);
        Self { file, vault, access: Arc::new(access), port: PORT, running }
    }

    /// Turns it on again after a restart, if it was on.
    pub fn resume(&self) {
        if read_or_default::<Settings>(&self.file).is_ok_and(|settings| settings.on) {
            self.start(&mut lock(&self.running));
        }
    }

    pub fn status(&self) -> AgentStatus {
        match &*lock(&self.running) {
            Running::Off => AgentStatus { on: false, problem: None },
            Running::On(_) => AgentStatus { on: true, problem: None },
            Running::Failed(error) => AgentStatus { on: true, problem: Some(error.clone()) },
        }
    }

    pub fn turn(&self, on: bool) -> Result<()> {
        let mut running = lock(&self.running);
        // Stops the previous one first, which frees the port.
        *running = Running::Off;
        write(&self.file, &Settings { on })?;
        if on {
            self.start(&mut running);
        }
        Ok(())
    }

    /// Makes a new secret code, so that every agent has to be set up again.
    pub fn renew(&self) -> Result<()> {
        let mut running = lock(&self.running);
        let was_on = !matches!(*running, Running::Off);
        *running = Running::Off;
        self.vault.delete(TOKEN)?;
        if was_on {
            self.start(&mut running);
        }
        Ok(())
    }

    /// What to paste into the agent's settings. Contains the secret code.
    pub fn setup(&self, kind: AgentKind) -> Result<String> {
        let (token, address) = (self.token()?, self.address());
        Ok(match kind {
            AgentKind::ClaudeCode => format!(
                "claude mcp add --transport http branchboard --scope user {address} \
                 --header \"Authorization: Bearer {token}\""
            ),
            AgentKind::Codex => format!(
                "[mcp_servers.branchboard]\nurl = \"{address}\"\n\
                 http_headers = {{ \"Authorization\" = \"Bearer {token}\" }}\n"
            ),
            AgentKind::Other => {
                let server = serde_json::json!({
                    "type": "http",
                    "url": address,
                    "headers": { "Authorization": format!("Bearer {token}") },
                });
                format!("{:#}", serde_json::json!({ "mcpServers": { "branchboard": server } }))
            }
        })
    }

    /// For an agent that runs inside the window. Nothing if the connection is off.
    pub fn link(&self) -> Result<Option<Link>> {
        if !matches!(*lock(&self.running), Running::On(_)) {
            return Ok(None);
        }
        Ok(Some(Link { address: self.address(), code: self.token()? }))
    }

    fn address(&self) -> String {
        format!("http://127.0.0.1:{}/mcp", self.port)
    }

    fn start(&self, running: &mut Running) {
        let started = self
            .token()
            .and_then(|token| AgentServer::start(self.port, token, self.access.clone()));
        *running = match started {
            Ok(server) => Running::On(server),
            Err(error) => Running::Failed(error),
        };
    }

    fn token(&self) -> Result<String> {
        match self.vault.read(TOKEN) {
            Err(error) if error.kind == ErrorKind::SignedOut => {
                let mut bytes = [0u8; 32];
                getrandom::fill(&mut bytes).map_err(|error| {
                    Error::new(ErrorKind::Keychain, "This computer could not make a secret code.")
                        .with_detail(&error.to_string())
                })?;
                let token: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
                self.vault.save(TOKEN, &token)?;
                Ok(token)
            }
            other => other,
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use branchboard_storage::MemoryVault;

    use super::*;

    #[test]
    fn is_off_until_asked_and_remembers_the_choice() {
        let temp = tempfile::tempdir().unwrap();
        let make = || {
            let access = Access {
                desk: Arc::default(),
                labels: Arc::new(Labels::open(temp.path().join("labels.json"))),
                on_screen: OnScreen::default(),
                asked: Box::new(|| {}),
            };
            let file = temp.path().join("agents.json");
            Agents { port: 0, ..Agents::new(file, Box::new(MemoryVault::default()), access) }
        };
        let agents = make();
        agents.resume();
        assert!(!agents.status().on);
        assert!(agents.link().unwrap().is_none());
        agents.turn(true).unwrap();
        let status = agents.status();
        assert!(status.on && status.problem.is_none());
        assert_eq!(agents.link().unwrap().unwrap().code.len(), 64);

        let code = agents.setup(AgentKind::ClaudeCode).unwrap();
        assert_eq!(agents.setup(AgentKind::ClaudeCode).unwrap(), code);
        agents.renew().unwrap();
        assert_ne!(agents.setup(AgentKind::ClaudeCode).unwrap(), code);
        assert!(agents.status().on);
        let saved = std::fs::read_to_string(temp.path().join("agents.json")).unwrap();
        assert!(!saved.contains("token"));

        drop(agents);
        let agents = make();
        agents.resume();
        assert!(agents.status().on);
        agents.turn(false).unwrap();
        assert!(!agents.status().on);
    }
}
