//! Turns the connection for outside AI agents on and off. It is off until the person asks.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use branchboard_agents::{AgentServer, Host};
use branchboard_core::action::{Action, ActionDesk, Decision, Proposal, Requester};
use branchboard_core::{Error, ErrorKind, Repository, Result};
use branchboard_storage::{Vault, read_or_default, write};
use serde::{Deserialize, Serialize};

use crate::connect::{RealSettings, Settings as AgentSettings};
use crate::labels::Labels;
use crate::terminal::{Link, Program};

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

type Offered = Box<dyn Fn(&Path, String) + Send + Sync>;

/// What agents can use. It holds the desk but offers no way to approve.
pub struct Access {
    pub desk: Arc<ActionDesk>,
    pub labels: Arc<Labels>,
    pub on_screen: OnScreen,
    /// Called when an agent asks for something.
    pub asked: Box<dyn Fn() + Send + Sync>,
    /// Called with a folder and a commit message that an agent wrote for it.
    pub offered: Offered,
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

    fn offer_message(&self, folder: &Path, message: String) {
        (self.offered)(folder, message);
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Settings {
    on: bool,
    /// The agents whose settings this app has changed.
    #[serde(default)]
    connected: Vec<Program>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentStatus {
    on: bool,
    /// Why it isn't working, if it should be.
    problem: Option<Error>,
    connected: Vec<Program>,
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
    settings: Box<dyn AgentSettings>,
    port: u16,
    running: Mutex<Running>,
    /// For agents that run inside the window, with a code that is never saved.
    window: Mutex<Option<(AgentServer, String)>>,
}

impl Agents {
    pub fn new(file: PathBuf, vault: Box<dyn Vault>, access: Access) -> Self {
        let running = Mutex::new(Running::Off);
        let settings = Box::new(RealSettings);
        Self {
            file,
            vault,
            access: Arc::new(access),
            settings,
            port: PORT,
            running,
            window: Mutex::default(),
        }
    }

    /// Turns it on again after a restart, if it was on.
    pub fn resume(&self) {
        if read_or_default::<Settings>(&self.file).is_ok_and(|settings| settings.on) {
            self.start(&mut lock(&self.running));
        }
    }

    pub fn status(&self) -> Result<AgentStatus> {
        let connected = read_or_default::<Settings>(&self.file)?.connected;
        Ok(match &*lock(&self.running) {
            Running::Off => AgentStatus { on: false, problem: None, connected },
            Running::On(_) => AgentStatus { on: true, problem: None, connected },
            Running::Failed(error) => {
                AgentStatus { on: true, problem: Some(error.clone()), connected }
            }
        })
    }

    /// Turns it on, and adds this app to the agent's own settings.
    pub fn connect(&self, program: Program) -> Result<()> {
        let mut running = lock(&self.running);
        self.turn_on(&mut running)?;
        self.settings.add(program, &self.code_and_address()?)?;
        let mut settings: Settings = read_or_default(&self.file)?;
        if !settings.connected.contains(&program) {
            settings.connected.push(program);
        }
        write(&self.file, &settings)
    }

    /// Turns it off, and takes this app out of the settings it was added to.
    pub fn turn_off(&self) -> Result<()> {
        let mut running = lock(&self.running);
        *running = Running::Off;
        let mut settings: Settings = read_or_default(&self.file)?;
        settings.on = false;
        write(&self.file, &settings)?;
        let mut result = Ok(());
        // One that fails stays in the list, so that turning it off again tries again.
        settings.connected.retain(|&program| match self.settings.remove(program) {
            Ok(()) => false,
            Err(error) => {
                result = Err(error);
                true
            }
        });
        write(&self.file, &settings)?;
        result
    }

    fn turn_on(&self, running: &mut Running) -> Result<()> {
        if !matches!(running, Running::On(_)) {
            let mut settings: Settings = read_or_default(&self.file)?;
            settings.on = true;
            write(&self.file, &settings)?;
            self.start(running);
        }
        match running {
            Running::Failed(error) => Err(error.clone()),
            _ => Ok(()),
        }
    }

    /// Makes a new secret code. Agents that were set up by hand have to be set up again.
    pub fn renew(&self) -> Result<()> {
        let mut running = lock(&self.running);
        let was_on = !matches!(*running, Running::Off);
        // Stops it first, which frees the port.
        *running = Running::Off;
        self.vault.delete(TOKEN)?;
        if was_on {
            self.start(&mut running);
            for program in read_or_default::<Settings>(&self.file)?.connected {
                self.settings.add(program, &self.code_and_address()?)?;
            }
        }
        Ok(())
    }

    /// What to paste into the agent's settings. Contains the secret code. Turns it on, too.
    pub fn setup(&self, kind: AgentKind) -> Result<String> {
        self.turn_on(&mut lock(&self.running))?;
        let Link { code: token, address } = self.code_and_address()?;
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

    /// For an agent that the person starts inside the window. It has a connection of its own, so
    /// it works whether or not agents outside may connect, and lets nobody else in.
    pub fn window_link(&self) -> Result<Link> {
        let mut window = lock(&self.window);
        let (server, code) = match &mut *window {
            Some(open) => open,
            none => {
                let code = new_code()?;
                let server = AgentServer::start(0, code.clone(), self.access.clone())?;
                none.insert((server, code))
            }
        };
        let address = format!("http://127.0.0.1:{}/mcp", server.port());
        Ok(Link { address, code: code.clone() })
    }

    fn code_and_address(&self) -> Result<Link> {
        let address = format!("http://127.0.0.1:{}/mcp", self.port);
        Ok(Link { address, code: self.token()? })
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
                let token = new_code()?;
                self.vault.save(TOKEN, &token)?;
                Ok(token)
            }
            other => other,
        }
    }
}

fn new_code() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| {
        Error::new(ErrorKind::Keychain, "This computer could not make a secret code.")
            .with_detail(&error.to_string())
    })?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use branchboard_storage::MemoryVault;

    use super::*;

    /// Remembers the code that each agent was given.
    #[derive(Default, Clone)]
    struct Pretend(Arc<Mutex<Vec<(Program, String)>>>, Arc<Mutex<bool>>);

    impl AgentSettings for Pretend {
        fn add(&self, program: Program, link: &Link) -> Result<()> {
            self.remove(program)?;
            lock(&self.0).push((program, link.code.clone()));
            Ok(())
        }

        fn remove(&self, program: Program) -> Result<()> {
            if *lock(&self.1) {
                return Err(Error::new(ErrorKind::AiFailed, "No."));
            }
            lock(&self.0).retain(|(other, _)| *other != program);
            Ok(())
        }
    }

    fn agents(folder: &Path, settings: &Pretend) -> Agents {
        let access = Access {
            desk: Arc::default(),
            labels: Arc::new(Labels::open(folder.join("labels.json"))),
            on_screen: OnScreen::default(),
            asked: Box::new(|| {}),
            offered: Box::new(|_, _| {}),
        };
        let real =
            Agents::new(folder.join("agents.json"), Box::new(MemoryVault::default()), access);
        Agents { port: 0, settings: Box::new(settings.clone()), ..real }
    }

    #[test]
    fn one_click_connects_and_one_click_undoes_it() {
        let temp = tempfile::tempdir().unwrap();
        let settings = Pretend::default();
        let first = agents(temp.path(), &settings);
        first.resume();
        assert!(!first.status().unwrap().on);
        // An agent inside the window gets in without turning anything on.
        let inside = first.window_link().unwrap();
        assert_eq!(first.window_link().unwrap().address, inside.address);
        assert!(!first.status().unwrap().on);

        first.connect(Program::ClaudeCode).unwrap();
        first.connect(Program::ClaudeCode).unwrap();
        let status = first.status().unwrap();
        assert!(status.on && status.problem.is_none());
        assert_eq!(status.connected, [Program::ClaudeCode]);
        let code = first.token().unwrap();
        assert_ne!(code, inside.code);
        assert_eq!(*lock(&settings.0), [(Program::ClaudeCode, code.clone())]);

        // A new code reaches the connected agent by itself.
        first.renew().unwrap();
        let new = first.token().unwrap();
        assert_ne!(new, code);
        assert_eq!(*lock(&settings.0), [(Program::ClaudeCode, new.clone())]);
        let saved = std::fs::read_to_string(temp.path().join("agents.json")).unwrap();
        assert!(!saved.contains(&new));

        drop(first);
        let second = agents(temp.path(), &settings);
        second.resume();
        assert!(second.status().unwrap().on);
        *lock(&settings.1) = true;
        assert!(second.turn_off().is_err());
        let status = second.status().unwrap();
        assert!(!status.on && status.connected.len() == 1);
        *lock(&settings.1) = false;
        second.turn_off().unwrap();
        assert!(second.status().unwrap().connected.is_empty() && lock(&settings.0).is_empty());
    }

    #[test]
    fn copying_the_setup_turns_it_on() {
        let temp = tempfile::tempdir().unwrap();
        let agents = agents(temp.path(), &Pretend::default());
        let setup = agents.setup(AgentKind::Other).unwrap();
        assert!(setup.contains(&agents.token().unwrap()));
        assert!(agents.status().unwrap().on);
    }
}
