//! Runs an AI agent that the person already has, in a terminal inside the window.
//!
//! The agent is the person's own, unchanged program with its own sign-in, exactly as in any other
//! terminal. The app starts only programs it knows, and only passes on what is typed and shown.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::Duration;

use branchboard_core::{Error, ErrorKind, Result};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Program {
    ClaudeCode,
    Codex,
}

impl Program {
    const ALL: [Self; 2] = [Self::ClaudeCode, Self::Codex];

    fn command(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude",
            Self::Codex => "codex",
        }
    }

    fn continuing(self) -> &'static [&'static str] {
        match self {
            Self::ClaudeCode => &["--continue"],
            Self::Codex => &["resume", "--last"],
        }
    }
}

/// How the agent reaches this app. The secret code goes into its environment, because other
/// programs can read the arguments.
pub struct Link {
    pub address: String,
    pub code: String,
}

const CODE: &str = "BRANCHBOARD_CODE";

struct Session {
    folder: PathBuf,
    program: Program,
    screen: Box<dyn MasterPty + Send>,
    /// Written to by a thread of its own, because a busy agent may not read for a while.
    keys: mpsc::Sender<Vec<u8>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
}

/// Every agent that runs inside the window.
#[derive(Default)]
pub struct Terminals {
    sessions: Arc<Mutex<HashMap<u64, Session>>>,
    last: AtomicU64,
}

#[derive(Clone, Copy, Deserialize)]
pub struct Size {
    rows: u16,
    cols: u16,
}

impl From<Size> for PtySize {
    fn from(size: Size) -> Self {
        Self { rows: size.rows.max(2), cols: size.cols.max(2), pixel_width: 0, pixel_height: 0 }
    }
}

impl Terminals {
    /// Starts an agent in a folder. `show` gets everything it prints, and nothing at the end.
    #[allow(clippy::too_many_arguments, reason = "the choices of one click")]
    pub fn start(
        &self,
        folder: &Path,
        program: Program,
        resume: bool,
        question: Option<&str>,
        link: Option<Link>,
        size: Size,
        show: impl Fn(Vec<u8>) + Send + 'static,
    ) -> Result<u64> {
        let (file, path) = locate(program)?;
        let mut command = CommandBuilder::new(file);
        command.env("PATH", &path);
        if resume {
            command.args(program.continuing());
        }
        // Before the other arguments, because some of them take everything that follows.
        if let Some(question) = question.map(as_argument).filter(|text| !text.is_empty()) {
            command.arg(question);
        }
        if let (Program::ClaudeCode, Some(link)) = (program, link) {
            let server = serde_json::json!({
                "type": "http",
                "url": link.address,
                "headers": { "Authorization": format!("Bearer ${{{CODE}}}") },
            });
            let servers = serde_json::json!({ "mcpServers": { "branchboard": server } });
            // Only this one is allowed beforehand: it fills in a text box and nothing else.
            command.args(["--allowedTools", "mcp__branchboard__suggest_commit_message"]);
            command.args(["--mcp-config", &servers.to_string()]);
            command.env(CODE, link.code);
        }
        self.run(folder, program, command, size, show)
    }

    fn run(
        &self,
        folder: &Path,
        program: Program,
        mut command: CommandBuilder,
        size: Size,
        show: impl Fn(Vec<u8>) + Send + 'static,
    ) -> Result<u64> {
        // Left over if the window was loaded again.
        self.stop_where(|session| session.folder == folder && session.program == program);
        command.cwd(folder);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        // Set if this app was itself started by an agent.
        for name in ["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_SSE_PORT"] {
            command.env_remove(name);
        }

        let pair = native_pty_system().openpty(size.into()).map_err(|error| failed(&error))?;
        let mut reader = pair.master.try_clone_reader().map_err(|error| failed(&error))?;
        let mut writer = pair.master.take_writer().map_err(|error| failed(&error))?;
        let mut child = pair.slave.spawn_command(command).map_err(|error| failed(&error))?;
        // Reading only ends once nobody holds this side any more.
        drop(pair.slave);

        let (keys, typed) = mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            for bytes in typed {
                if writer.write_all(&bytes).and_then(|()| writer.flush()).is_err() {
                    break;
                }
            }
        });
        let id = self.last.fetch_add(1, Ordering::Relaxed) + 1;
        let session = Session {
            folder: folder.into(),
            program,
            screen: pair.master,
            keys,
            killer: child.clone_killer(),
        };
        self.lock().insert(id, session);

        let reading = std::thread::spawn(move || {
            let mut buffer = vec![0; 64 * 1024];
            while let Ok(count @ 1..) = reader.read(&mut buffer) {
                show(buffer[..count].to_vec());
            }
            show
        });
        let sessions = self.sessions.clone();
        std::thread::spawn(move || {
            let _ = child.wait();
            // On Windows, reading ends only after this closes the screen.
            lock(&sessions).remove(&id);
            if let Ok(show) = reading.join() {
                show(Vec::new());
            }
        });
        Ok(id)
    }

    /// Passes on what the person typed.
    pub fn type_text(&self, id: u64, text: String) -> Result<()> {
        let sessions = self.lock();
        let session = sessions.get(&id).ok_or_else(ended)?;
        session.keys.send(text.into_bytes()).map_err(|_| ended())
    }

    pub fn resize(&self, id: u64, size: Size) -> Result<()> {
        // It may have ended just now, which the window is about to hear.
        let Some(session) = self.lock().get(&id).map(|s| s.screen.resize(size.into())) else {
            return Ok(());
        };
        session.map_err(|error| failed(&error))
    }

    pub fn stop(&self, id: u64) {
        if let Some(session) = self.lock().get_mut(&id) {
            let _ = session.killer.kill();
        }
    }

    pub fn stop_all(&self) {
        self.stop_where(|_| true);
    }

    fn stop_where(&self, which: impl Fn(&Session) -> bool) {
        for session in self.lock().values_mut().filter(|session| which(session)) {
            let _ = session.killer.kill();
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<u64, Session>> {
        lock(&self.sessions)
    }
}

/// File names in a question must not turn into options, or into commands on Windows, where some
/// agents are started by a script.
fn as_argument(question: &str) -> String {
    let special = |c: char| c.is_control() || (cfg!(windows) && "\"%&|<>^!()".contains(c));
    let text: String = question.chars().map(|c| if special(c) { ' ' } else { c }).collect();
    text.trim_start_matches(|c: char| c == '-' || c.is_whitespace()).trim_end().into()
}

/// The agents that are installed on this computer.
pub fn installed() -> Vec<Program> {
    let path = search_path();
    Program::ALL.into_iter().filter(|program| find(program.command(), &path).is_some()).collect()
}

/// Where a program is, and the folders it may need to find others.
pub fn locate(program: Program) -> Result<(PathBuf, OsString)> {
    let path = search_path();
    let file = find(program.command(), &path).ok_or_else(|| {
        Error::new(ErrorKind::FolderUnavailable, "This agent is not installed here.")
    })?;
    Ok((file, path))
}

fn find(name: &str, path: &OsString) -> Option<PathBuf> {
    let endings: &[&str] = if cfg!(windows) { &[".exe", ".cmd"] } else { &[""] };
    std::env::split_paths(path)
        .filter(|folder| folder.is_absolute())
        .flat_map(|folder| endings.iter().map(move |ending| folder.join(format!("{name}{ending}"))))
        .find(|file| file.is_file())
}

/// Where programs are. An app opened from the Dock doesn't get the folders that the person's
/// terminal knows, so this asks their shell, and adds the usual places in case it doesn't answer.
fn search_path() -> OsString {
    let mut folders: Vec<PathBuf> = Vec::new();
    #[cfg(unix)]
    folders.extend(shell_path().iter().flat_map(std::env::split_paths));
    if let Some(path) = std::env::var_os("PATH") {
        folders.extend(std::env::split_paths(&path));
    }
    if let Some(home) = std::env::home_dir() {
        folders.push(home.join(".local/bin"));
    }
    #[cfg(unix)]
    folders.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    let mut seen = std::collections::HashSet::new();
    folders.retain(|folder| seen.insert(folder.clone()));
    std::env::join_paths(folders).unwrap_or_default()
}

#[cfg(unix)]
fn shell_path() -> Option<OsString> {
    use std::process::{Command, Stdio};
    let shell = std::env::var_os("SHELL").filter(|shell| Path::new(shell).is_absolute())?;
    // Start-up files may print things too, hence the marks. `env` works in every shell.
    let mut child = Command::new(shell)
        .args(["-l", "-i", "-c", "echo __PATH__; /usr/bin/env; echo __END__"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut output = child.stdout.take()?;
    let (done, answer) = mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = output.read_to_end(&mut text);
        let _ = done.send(text);
    });
    let text = answer.recv_timeout(Duration::from_secs(5));
    let _ = child.kill();
    let _ = child.wait();
    let text = String::from_utf8(text.ok()?).ok()?;
    let listed = text.split_once("__PATH__")?.1.split_once("__END__")?.0;
    listed.lines().find_map(|line| line.strip_prefix("PATH=")).map(Into::into)
}

fn failed(error: &dyn std::fmt::Display) -> Error {
    Error::new(ErrorKind::AiFailed, "The agent could not be started.")
        .with_detail(&error.to_string())
}

fn ended() -> Error {
    Error::new(ErrorKind::AiFailed, "The agent has ended. Start it again.")
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    const SIZE: Size = Size { rows: 24, cols: 71 };

    fn shell(script: &str) -> CommandBuilder {
        let mut command = CommandBuilder::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    /// Collects what is shown until `until` appears, or until the end if it is empty.
    fn wait(shown: &mpsc::Receiver<Vec<u8>>, until: &str) -> String {
        let mut text = String::new();
        loop {
            let bytes = shown.recv_timeout(Duration::from_secs(10)).expect(&text);
            if bytes.is_empty() {
                return text;
            }
            text += &String::from_utf8_lossy(&bytes);
            if !until.is_empty() && text.contains(until) {
                return text;
            }
        }
    }

    #[test]
    fn an_agent_gets_a_real_terminal_in_the_project() {
        let temp = tempfile::tempdir().unwrap();
        let terminals = Terminals::default();
        let (show, shown) = mpsc::channel();
        let script = "test -t 0 && stty size && pwd && read line && echo \"got $line\"; stty size";
        let show = move |bytes| show.send(bytes).unwrap();
        let id = terminals.run(temp.path(), Program::Codex, shell(script), SIZE, show).unwrap();
        let start = wait(&shown, temp.path().file_name().unwrap().to_str().unwrap());
        assert!(start.contains("24 71"), "{start}");
        terminals.resize(id, Size { rows: 30, cols: 90 }).unwrap();
        terminals.type_text(id, "hello\r".into()).unwrap();
        let rest = wait(&shown, "");
        assert!(rest.contains("got hello") && rest.contains("30 90"), "{rest}");
        assert!(terminals.type_text(id, "x".into()).is_err());
        terminals.resize(id, SIZE).unwrap();
    }

    #[test]
    fn stops_and_never_runs_twice_in_one_folder() {
        let temp = tempfile::tempdir().unwrap();
        let terminals = Terminals::default();
        let start = |program| {
            let (show, shown) = mpsc::channel();
            let show = move |bytes| drop(show.send(bytes));
            let command = shell("echo ready; exec sleep 60");
            let id = terminals.run(temp.path(), program, command, SIZE, show).unwrap();
            wait(&shown, "ready");
            (id, shown)
        };
        let (_, first) = start(Program::Codex);
        let (other, other_shown) = start(Program::ClaudeCode);
        let (_, second) = start(Program::Codex);
        wait(&first, "");
        // The other agent was left alone.
        terminals.type_text(other, "x".into()).unwrap();
        terminals.stop(other);
        wait(&other_shown, "");
        terminals.stop_all();
        wait(&second, "");
        assert!(terminals.lock().is_empty());
    }

    #[test]
    fn a_question_is_never_an_option() {
        assert_eq!(as_argument("--version\u{1b}[201~ a\nb "), "version [201~ a b");
        assert_eq!(as_argument("Explain this. (a-b.ts)"), "Explain this. (a-b.ts)");
    }

    #[test]
    fn looks_where_the_persons_shell_looks() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("claude"), "").unwrap();
        let path = std::env::join_paths([Path::new("relative"), temp.path()]).unwrap();
        assert_eq!(find("claude", &path), Some(temp.path().join("claude")));
        assert_eq!(find("codex", &path), None);
        assert!(find("sh", &search_path()).is_some());
    }
}
