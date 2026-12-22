//! Adds this app to an agent's own settings, so that nobody has to copy anything.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use branchboard_core::{Error, ErrorKind, Result};
use toml_edit::{DocumentMut, InlineTable, Item, Table, value};

use crate::terminal::{Link, Program, locate};

const NAME: &str = "branchboard";
const PATIENCE: Duration = Duration::from_secs(20);

/// Changes the settings of agents. Tests use a pretend one.
pub trait Settings: Send + Sync {
    fn add(&self, program: Program, link: &Link) -> Result<()>;
    /// Does nothing if this app isn't in them.
    fn remove(&self, program: Program) -> Result<()>;
}

pub struct RealSettings;

impl Settings for RealSettings {
    fn add(&self, program: Program, link: &Link) -> Result<()> {
        match program {
            Program::ClaudeCode => {
                // It refuses to replace one, for example with an older code.
                self.remove(program)?;
                let header = format!("Authorization: Bearer {}", link.code);
                let place = ["--scope", "user", "--transport", "http"];
                let (ok, said) = claude(
                    &[&["mcp", "add"], &place[..], &[NAME, &link.address, "--header", &header]]
                        .concat(),
                )?;
                if ok { Ok(()) } else { Err(failed(&said.replace(&link.code, "[code]"))) }
            }
            Program::Codex => change_codex(|text| with_app(text, link)),
        }
    }

    fn remove(&self, program: Program) -> Result<()> {
        match program {
            Program::ClaudeCode => {
                let (ok, said) = claude(&["mcp", "remove", "--scope", "user", NAME])?;
                if ok || said.contains("No MCP server") { Ok(()) } else { Err(failed(&said)) }
            }
            Program::Codex => change_codex(without_app),
        }
    }
}

/// Runs Claude Code's own settings command. Returns whether it worked, and what went wrong.
fn claude(args: &[&str]) -> Result<(bool, String)> {
    let (file, path) = locate(Program::ClaudeCode)?;
    let mut child = Command::new(file)
        .args(args)
        .env("PATH", path)
        // The setting is for every project, so the folder doesn't matter.
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| failed(&error.to_string()))?;
    let end = Instant::now() + PATIENCE;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|error| failed(&error.to_string()))? {
            break status;
        }
        if Instant::now() > end {
            let _ = child.kill();
            let _ = child.wait();
            return Err(failed("It took too long."));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut said = String::new();
    if let Some(mut errors) = child.stderr.take() {
        let _ = errors.read_to_string(&mut said);
    }
    Ok((status.success(), said.trim().into()))
}

fn change_codex(change: impl Fn(&str) -> Result<String>) -> Result<()> {
    let folder = match std::env::var_os("CODEX_HOME") {
        Some(folder) => PathBuf::from(folder),
        None => {
            std::env::home_dir().ok_or_else(|| failed("There is no home folder."))?.join(".codex")
        }
    };
    let problem = |error: std::io::Error| failed(&error.to_string());
    let file = folder.join("config.toml");
    // Some people keep the real file elsewhere and link to it.
    let file = std::fs::canonicalize(&file).unwrap_or(file);
    let before = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(problem(error)),
    };
    let after = change(&before)?;
    if after == before {
        return Ok(());
    }
    std::fs::create_dir_all(&folder).map_err(problem)?;
    // Replaced in one go, so that a failure can't leave half a file.
    let new = file.with_extension("toml.branchboard");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options.open(&new).and_then(|mut to| {
        std::io::Write::write_all(&mut to, after.as_bytes())?;
        to.sync_all()?;
        std::fs::rename(&new, &file)
    });
    written.map_err(|error| {
        let _ = std::fs::remove_file(&new);
        problem(error)
    })
}

fn read_codex(text: &str) -> Result<DocumentMut> {
    text.parse().map_err(|_| failed("Codex's settings file has a mistake in it."))
}

fn with_app(text: &str, link: &Link) -> Result<String> {
    let mut settings = read_codex(text)?;
    let servers = settings.entry("mcp_servers").or_insert_with(|| {
        let mut table = Table::new();
        table.set_implicit(true);
        Item::Table(table)
    });
    let servers = servers
        .as_table_like_mut()
        .ok_or_else(|| failed("Codex's settings file has a mistake in it."))?;
    let mut headers = InlineTable::new();
    headers.insert("Authorization", format!("Bearer {}", link.code).into());
    let mut server = Table::new();
    server.insert("url", value(&link.address));
    server.insert("http_headers", value(headers));
    servers.insert(NAME, Item::Table(server));
    Ok(settings.to_string())
}

fn without_app(text: &str) -> Result<String> {
    let mut settings = read_codex(text)?;
    if let Some(servers) = settings.get_mut("mcp_servers").and_then(Item::as_table_like_mut) {
        servers.remove(NAME);
    }
    Ok(settings.to_string())
}

fn failed(detail: &str) -> Error {
    Error::new(ErrorKind::AiFailed, "This agent's settings could not be changed.")
        .with_detail(detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_everything_else_in_the_settings_of_codex() {
        let link =
            |code: &str| Link { address: "http://127.0.0.1:1/mcp".into(), code: code.into() };
        let own = "# mine\nmodel = \"x\"   # good\n\n[mcp_servers.docs]\nurl = \"https://a.b\"\n";
        let added = with_app(own, &link("one")).unwrap();
        assert!(added.starts_with(own), "{added}");
        assert!(added.contains("[mcp_servers.branchboard]"), "{added}");
        assert!(added.contains("http_headers = { Authorization = \"Bearer one\" }"), "{added}");
        let again = with_app(&added, &link("two")).unwrap();
        assert!(again.contains("Bearer two") && !again.contains("Bearer one"));
        assert_eq!(without_app(&again).unwrap(), own);
        assert_eq!(without_app(own).unwrap(), own);
        assert!(with_app("", &link("one")).unwrap().starts_with("[mcp_servers.branchboard]"));
        assert!(with_app("not = = toml", &link("one")).is_err());
    }
}
