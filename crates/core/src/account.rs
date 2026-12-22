//! Which online account a project uses. Signing in itself happens elsewhere.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::git::{Extra, Output};
use crate::{Error, ErrorKind, Git, Repository, Result};

/// The project setting that remembers its account.
pub(crate) const SETTING: &str = "branchboard.account";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    /// The person's own name for it, such as "Work".
    pub label: String,
    pub login: String,
    /// Recorded in commits, together with the email.
    pub name: String,
    pub email: String,
    pub ssh_key: Option<PathBuf>,
}

/// What Git needs to act as an account.
pub struct Access {
    pub token: String,
    pub login: String,
    pub ssh_key: Option<PathBuf>,
}

/// The accounts that are signed in.
pub trait Accounts: Send + Sync {
    fn find(&self, id: &str) -> Option<Account>;
    fn access(&self, id: &str) -> Result<Access>;
    /// Makes an empty online project. Fails without changing anything if the name is taken.
    fn make_project(&self, id: &str, name: &str, private: bool) -> Result<()>;
}

/// For when there are none.
pub struct NoAccounts;

impl Accounts for NoAccounts {
    fn find(&self, _: &str) -> Option<Account> {
        None
    }

    fn access(&self, _: &str) -> Result<Access> {
        Err(Error::new(ErrorKind::SignedOut, "This account is not signed in on this computer."))
    }

    fn make_project(&self, id: &str, _: &str, _: bool) -> Result<()> {
        self.access(id).map(|_| ())
    }
}

/// Who a project's commits will be from, and which account it uses online.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub name: Option<String>,
    pub email: Option<String>,
    /// Nobody set these: Git made up what is missing from the names of the user and the computer.
    pub guessed: bool,
    /// The chosen account's ID, even if it is no longer signed in.
    pub account: Option<String>,
    /// The project's online address, without any password in it.
    pub address: Option<String>,
}

/// Answers Git's question with the account in the environment. Git runs this itself, and
/// the token never appears in a command, where other programs could see it.
const HELPER: &str = "credential.https://github.com.helper=!f() { test \"$1\" = get && \
     printf 'username=%s\\npassword=%s\\n' \"$BRANCHBOARD_LOGIN\" \"$BRANCHBOARD_TOKEN\"; }; f";

impl Repository {
    pub fn identity(&self) -> Result<Identity> {
        let (mut name, mut email) = (self.setting("user.name")?, self.setting("user.email")?);
        let guessed = name.is_none() || email.is_none();
        if guessed {
            // Fails if Git can't or may not guess. Then there is nobody.
            let output = self.git.run(&self.folder, &["var", "GIT_AUTHOR_IDENT"])?;
            let made_up = output.stdout.split_once(" <").filter(|_| output.status.success());
            (name, email) = made_up
                .and_then(|(name, rest)| Some((name, rest.split_once('>')?.0)))
                .map(|(name, email)| (name.to_owned(), email.to_owned()))
                .unzip();
        }
        Ok(Identity {
            name,
            email,
            guessed,
            account: self.setting(SETTING)?,
            address: self.address()?.map(|address| crate::error::redact_credentials(&address)),
        })
    }

    pub(crate) fn setting(&self, name: &str) -> Result<Option<String>> {
        let output = self.git.run(&self.folder, &["config", "--get", name])?;
        let value = output.stdout.trim_end_matches(['\r', '\n']);
        Ok((output.status.success() && !value.is_empty()).then(|| value.to_owned()))
    }

    /// Where the project's online copy is: `origin` if there are several.
    pub(crate) fn address(&self) -> Result<Option<String>> {
        match self.remote()? {
            Some(remote) => self.setting(&format!("remote.{remote}.url")),
            None => Ok(None),
        }
    }

    pub(crate) fn remote(&self) -> Result<Option<String>> {
        let remotes = self.ask(&["remote"])?;
        let preferred = remotes.lines().find(|name| *name == "origin");
        Ok(preferred.or_else(|| remotes.lines().next()).map(Into::into))
    }

    /// Asks the online copy what is new. Changes no files and no branches of the person's.
    pub fn check_online(&self, accounts: &dyn Accounts) -> Result<()> {
        let access = match self.setting(SETTING)? {
            Some(id) => Some(accounts.access(&id)?),
            None => None,
        };
        let args = ["fetch", "--all", "--prune", "--quiet", "--no-recurse-submodules"];
        online(&self.git, &self.folder, &args, access.as_ref()).map(|_| ())
    }
}

/// Copies an online project into a new folder and returns that folder.
pub fn clone(
    git: &Git,
    address: &str,
    parent: &std::path::Path,
    access: Option<&Access>,
) -> Result<PathBuf> {
    let address = address.trim();
    check_address(address)?;
    let name = address.trim_end_matches('/').trim_end_matches(".git");
    let name = name.rsplit(['/', ':']).next().unwrap_or_default();
    // Characters that are special in a path on any system.
    if name.is_empty()
        || name.starts_with(['.', '-'])
        || name.contains(['\\', '?', '*', '"', '<', '>', '|'])
    {
        return Err(Error::new(ErrorKind::InvalidInput, "That address doesn't name a project."));
    }
    let folder = parent.join(name);
    if folder.exists() {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            format!("There is already something called “{name}” in that folder."),
        ));
    }
    let args = ["clone", "--quiet", "--", address, name];
    online(git, parent, &args, access)?;
    Ok(folder)
}

/// Only addresses that lead to another computer. Git has other kinds that run programs.
pub(crate) fn check_address(address: &str) -> Result<()> {
    let short_form = address.split_once(':').is_some_and(|(host, path)| {
        host.contains('@') && !host.contains('/') && !path.starts_with("//")
    });
    let known = ["https://", "ssh://"].iter().any(|start| address.starts_with(start)) || short_form;
    if known
        && !address.starts_with('-')
        && !address.contains(|c: char| c.is_whitespace() || c.is_control())
    {
        Ok(())
    } else {
        Err(Error::new(
            ErrorKind::InvalidInput,
            "Use the project's web address, such as https://github.com/owner/project.",
        ))
    }
}

/// Runs a command that talks to the online copy.
pub(crate) fn online(
    git: &Git,
    folder: &std::path::Path,
    args: &[&str],
    access: Option<&Access>,
) -> Result<Output> {
    let mut all = Vec::new();
    let mut variables = Vec::new();
    let ssh;
    if let Some(access) = access {
        // The empty value makes Git forget the system's saved logins for this command, so
        // that it can't quietly use a different account.
        all.extend(["-c", "credential.helper=", "-c", HELPER]);
        variables.push(("BRANCHBOARD_LOGIN", access.login.as_str()));
        variables.push(("BRANCHBOARD_TOKEN", access.token.as_str()));
        if let Some(key) = &access.ssh_key {
            let key = key.display().to_string().replace('\\', "/").replace('\'', r"'\''");
            ssh = format!("ssh -i '{key}' -o IdentitiesOnly=yes -o BatchMode=yes");
            variables.push(("GIT_SSH_COMMAND", &ssh));
        }
    }
    all.extend(args);
    let extra = Extra { variables: &variables, ..Extra::default() };
    let output = git.patient().run_with(folder, &all, &extra)?;
    if output.status.success() { Ok(output) } else { Err(explain(&output.stderr)) }
}

fn explain(stderr: &str) -> Error {
    let says = |words: &[&str]| words.iter().any(|word| stderr.contains(word));
    let (kind, message) = if stderr.contains("refusing to allow") && stderr.contains("workflow") {
        (
            ErrorKind::NoAccess,
            "This project has automation files (.github/workflows), and this account's token may not upload those. On GitHub, give the token the “workflow” permission, then upload again.",
        )
    } else if says(&["non-fast-forward", "fetch first", "[rejected]"]) {
        (
            ErrorKind::OnlineIsNewer,
            "The online copy has newer commits. Get updates first, then upload.",
        )
    } else if says(&[
        "Repository not found",
        "not found",
        "Authentication failed",
        "could not read Username",
        "Permission denied",
        "403",
        "terminal prompts disabled",
    ]) {
        (
            ErrorKind::NoAccess,
            "This account can't see the project, or it doesn't exist. Private projects need the right account.",
        )
    } else if says(&[
        "Could not resolve host",
        "Couldn't connect",
        "Failed to connect",
        "timed out",
        "unable to access",
    ]) {
        (
            ErrorKind::Offline,
            "The online copy could not be reached. Check your internet connection.",
        )
    } else {
        (ErrorKind::GitFailed, "The online copy did not accept this.")
    };
    Error::new(kind, message).with_detail(stderr)
}

#[cfg(test)]
mod tests {
    use super::{Access, check_address, explain, online};
    use crate::Git;

    #[test]
    fn explains_a_token_that_may_not_upload_automation() {
        let said = "! [remote rejected] main -> main (refusing to allow a Personal Access Token to create or update workflow `.github/workflows/check.yml` without `workflow` scope)";
        assert!(explain(said).message.contains("“workflow” permission"));
    }

    #[test]
    fn accepts_only_addresses_of_other_computers() {
        for address in ["https://github.com/a/b", "ssh://git@host/a", "git@github.com:a/b.git"] {
            assert!(check_address(address).is_ok(), "{address}");
        }
        for address in [
            "ext::sh -c 'touch x'",
            "file:///etc",
            "/etc",
            "--upload-pack=x",
            "-oProxyCommand=x@y:z",
            "http://github.com/a/b",
            "a@b::c d",
            "",
        ] {
            assert!(check_address(address).is_err(), "{address}");
        }
    }

    /// Has Git ask for a login the way it does before an upload.
    #[test]
    fn gives_git_the_login_for_github_only() {
        let git = Git::locate().unwrap();
        let access = Access { token: "t0ken".into(), login: "asha".into(), ssh_key: None };
        let ask = |host: &str| {
            let alias = format!(
                "alias.ask=!printf 'protocol=https\\nhost={host}\\n\\n' | GIT_ASKPASS= git credential fill"
            );
            online(&git, &std::env::temp_dir(), &["-c", &alias, "ask"], Some(&access))
        };
        let answer = ask("github.com").unwrap().stdout;
        assert!(answer.contains("username=asha\npassword=t0ken"), "{answer}");
        for host in ["example.com", "github.com.evil.example"] {
            assert!(ask(host).is_err(), "{host}");
        }
    }
}
