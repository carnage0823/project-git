//! GitHub accounts. Details are kept in a file; tokens only ever in the system keychain.

mod api;
mod vault;

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;

use branchboard_core::account::{Access, Account, Accounts};
use branchboard_core::{Error, ErrorKind, Result};
use serde::{Deserialize, Serialize};

pub use api::{GitHub, SignIn, SignInProgress};
pub use vault::{Keychain, MemoryVault, Vault};

/// What the person can change about an account.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Details {
    pub label: String,
    pub name: String,
    pub email: String,
    /// The private key file for projects that use SSH addresses.
    pub ssh_key: Option<PathBuf>,
}

/// Whether an account can see a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanSee {
    pub account: String,
    /// Absent if GitHub could not be asked.
    pub allowed: Option<bool>,
}

pub struct AccountStore {
    file: PathBuf,
    accounts: Mutex<Vec<Account>>,
    vault: Box<dyn Vault>,
    github: GitHub,
}

impl AccountStore {
    pub fn open(file: PathBuf, vault: Box<dyn Vault>, github: GitHub) -> Result<Self> {
        let accounts = match fs::read(&file) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(accounts) => accounts,
                // Signing in again restores everything, so don't let this block the app.
                Err(_) => {
                    fs::rename(&file, file.with_extension("damaged"))
                        .map_err(|error| unreadable(&error))?;
                    vec![]
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => vec![],
            Err(error) => return Err(unreadable(&error)),
        };
        Ok(Self { file, accounts: Mutex::new(accounts), vault, github })
    }

    pub fn github(&self) -> &GitHub {
        &self.github
    }

    pub fn list(&self) -> Vec<Account> {
        self.lock().clone()
    }

    /// Checks a token with GitHub, and keeps the account it belongs to. Signing in again
    /// to a known account replaces its token.
    pub fn add(&self, label: &str, token: &str) -> Result<Account> {
        let token = token.trim();
        let person = self.github.person(token)?;
        let id = person.id.to_string();
        let mut accounts = self.lock();
        self.vault.save(&id, token)?;
        if let Some(known) = accounts.iter().find(|account| account.id == id) {
            return Ok(known.clone());
        }
        let label = label.trim();
        let account = Account {
            label: if label.is_empty() { person.login.clone() } else { label.into() },
            name: person.name.filter(|name| !name.is_empty()).unwrap_or(person.login.clone()),
            // GitHub's private address, so that nobody's real one is published by default.
            email: format!("{id}+{}@users.noreply.github.com", person.login),
            login: person.login,
            ssh_key: None,
            id,
        };
        accounts.push(account.clone());
        self.save(&accounts)?;
        Ok(account)
    }

    pub fn update(&self, id: &str, details: Details) -> Result<()> {
        if [&details.label, &details.name, &details.email].iter().any(|text| text.trim().is_empty())
        {
            return Err(Error::new(ErrorKind::InvalidInput, "Fill in the label, name and email."));
        }
        let mut accounts = self.lock();
        let account =
            accounts.iter_mut().find(|account| account.id == id).ok_or_else(signed_out)?;
        account.label = details.label.trim().into();
        account.name = details.name.trim().into();
        account.email = details.email.trim().into();
        account.ssh_key = details.ssh_key;
        self.save(&accounts)
    }

    /// Signs out on this computer. Projects that used it fall back to the system's logins.
    pub fn remove(&self, id: &str) -> Result<()> {
        let mut accounts = self.lock();
        self.vault.delete(id)?;
        accounts.retain(|account| account.id != id);
        self.save(&accounts)
    }

    /// Asks GitHub which accounts can see the project at `address`, all at once.
    /// Empty if the address is not on GitHub.
    pub fn who_can_see(&self, address: &str) -> Vec<CanSee> {
        let Some(project) = github_project(address) else {
            return vec![];
        };
        let accounts = self.list();
        thread::scope(|scope| {
            let asked: Vec<_> = accounts
                .iter()
                .map(|account| {
                    let ask = || {
                        let token = self.vault.read(&account.id).ok()?;
                        self.github.can_see(&token, &project).ok()
                    };
                    (account.id.clone(), scope.spawn(ask))
                })
                .collect();
            asked
                .into_iter()
                .map(|(account, answer)| CanSee { account, allowed: answer.join().ok().flatten() })
                .collect()
        })
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Account>> {
        self.accounts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn save(&self, accounts: &[Account]) -> Result<()> {
        let write = || {
            if let Some(folder) = self.file.parent() {
                fs::create_dir_all(folder)?;
            }
            let partial = self.file.with_extension("partial");
            fs::write(&partial, serde_json::to_vec_pretty(accounts)?)?;
            fs::rename(partial, &self.file)
        };
        write().map_err(|error| {
            Error::new(ErrorKind::NotWritable, "The list of accounts could not be saved.")
                .with_detail(&error.to_string())
        })
    }
}

impl Accounts for AccountStore {
    fn find(&self, id: &str) -> Option<Account> {
        self.lock().iter().find(|account| account.id == id).cloned()
    }

    fn access(&self, id: &str) -> Result<Access> {
        let account = self.find(id).ok_or_else(signed_out)?;
        Ok(Access { token: self.vault.read(id)?, login: account.login, ssh_key: account.ssh_key })
    }
}

/// `owner/name` from any form of GitHub address.
fn github_project(address: &str) -> Option<String> {
    let path = if let Some(path) = address.strip_prefix("git@github.com:") {
        path
    } else {
        let (scheme, rest) = address.split_once("://")?;
        if !matches!(scheme, "https" | "ssh") {
            return None;
        }
        let (host, path) = rest.split_once('/')?;
        let host = host.rsplit('@').next()?;
        host.eq_ignore_ascii_case("github.com").then_some(path)?
    };
    let path = path.trim_end_matches('/').trim_end_matches(".git");
    let (owner, name) = path.split_once('/')?;
    let plain = |text: &str| {
        !text.is_empty()
            && text != ".."
            && text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    (plain(owner) && plain(name)).then(|| format!("{owner}/{name}"))
}

fn signed_out() -> Error {
    Error::new(ErrorKind::SignedOut, "This account is not signed in on this computer.")
}

fn unreadable(error: &dyn std::error::Error) -> Error {
    Error::new(ErrorKind::NotWritable, "The list of accounts could not be read.")
        .with_detail(&error.to_string())
}

#[cfg(test)]
mod tests;
