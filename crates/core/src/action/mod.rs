//! The one path by which anything changes a repository.
//!
//! 1. Someone proposes an [`Action`]: the person, the built-in assistant or an outside agent.
//! 2. [`ActionDesk::propose`] checks it and returns a [`Preview`]. Nothing has changed yet.
//! 3. The person approves. [`ActionDesk::approve`] works the preview out again and stops if it
//!    differs, because an agent may have changed the project in the meantime.
//! 4. If files will change, a snapshot of uncommitted work is made first.
//!
//! Only the desktop shell may call `approve`, in response to a click. The assistant and
//! outside agents must never be given it.

mod aside;
mod branch;
mod clash;
mod commit;
mod files;
mod hide;
mod log;
mod settings;
mod suggestion;
mod sync;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use crate::account::{Accounts, NoAccounts, SETTING, online};
use crate::git::Extra;
use crate::ignore::{Hide, HideFor};
use crate::overview::ChangeKind;
use crate::text_file::TextFile;
use crate::{Error, ErrorKind, Repository, Result};
pub use clash::Keep;
pub use log::Done;
use log::Log;
pub use suggestion::Suggestion;

/// Something that can be asked for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Action {
    CreateBranch {
        name: String,
        /// The branch or commit to start from. The current one if absent.
        start_at: Option<String>,
    },
    SwitchBranch {
        name: String,
    },
    /// Throws away uncommitted changes.
    Discard {
        paths: Vec<String>,
    },
    RestoreSnapshot {
        id: String,
        /// Everything in the snapshot if absent.
        paths: Option<Vec<String>>,
    },
    /// Sets the account and commit author for this project only.
    UseAccount {
        id: Option<String>,
    },
    SetIdentity {
        name: String,
        email: String,
    },
    Connect {
        address: String,
    },
    Commit {
        message: String,
        paths: Vec<String>,
    },
    /// Sends the open branch to the online copy.
    Upload,
    GetUpdates,
    /// Brings another branch, by its full name, into the open one.
    Combine {
        branch: String,
    },
    /// Completes a merge or the like after every clash is decided.
    Finish,
    CancelUnfinished,
    ResolveClash {
        path: String,
        keep: Keep,
    },
    SetAside {
        name: String,
    },
    BringBack {
        id: String,
    },
    DeleteBranch {
        name: String,
    },
    Hide {
        what: Vec<Hide>,
        who: HideFor,
        stop_tracking: bool,
    },
    RemoveHideRule {
        /// Absent for the rules that are only for this copy.
        file: Option<String>,
        line: usize,
        text: String,
    },
}

/// Who asked for an action. Shown to the person who approves it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Requester {
    Person,
    Assistant,
    Agent { name: String },
}

/// What an action will do, in words for someone who does not know Git.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub title: String,
    pub what_happens: Vec<String>,
    pub cautions: Vec<String>,
    pub can_undo: bool,
    /// What will be run, for the "Details" section. Filled in from the steps.
    pub git_commands: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub id: u64,
    pub folder: PathBuf,
    pub requester: Requester,
    pub preview: Preview,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub message: String,
    /// Pass to [`ActionDesk::propose_undo`].
    pub undo_id: Option<u64>,
}

/// What became of a request from an outside agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum Decision {
    Waiting,
    Done {
        message: String,
    },
    Declined,
    Failed {
        message: String,
    },
    /// It never existed, or was long ago.
    Unknown,
}

/// An action, or the reverse of one that was carried out here. Reversals can't be asked
/// for directly, so nobody can use one to remove something this app did not make.
#[derive(Debug, Clone)]
enum Operation {
    Requested(Action),
    Undo(log::Entry),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
enum Undo {
    CreateBranch {
        name: String,
        commit: String,
    },
    SwitchBranch {
        previous: String,
    },
    /// Return these files to how they were in the snapshot made before the action.
    Files {
        paths: Vec<String>,
    },
    Settings {
        before: [Option<String>; 3],
    },
    Connect {
        address: String,
    },
    /// `after` is filled in once the action is done, here and below.
    Commit {
        before: Option<String>,
        after: String,
    },
    Combine {
        before: String,
        after: String,
    },
    SetAside {
        id: String,
    },
    Resolve {
        path: String,
    },
    DeleteBranch {
        name: String,
        commit: String,
    },
    Text {
        file: TextFile,
        before: Option<String>,
        after: Option<String>,
        untracked: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    Git {
        arguments: Vec<String>,
        input: Option<String>,
    },
    /// A Git command that may stop with clashes, which is not a failure.
    MayClash(Vec<String>),
    /// A Git command that talks to the online copy as the project's account.
    Online(Vec<String>),
    /// Replace a text file, or delete it if there is no text.
    Write {
        file: TextFile,
        text: Option<String>,
    },
    /// Delete files in the working folder.
    Delete(Vec<String>),
}

impl Step {
    fn git(arguments: &[&str]) -> Self {
        Self::Git { arguments: owned(arguments), input: None }
    }

    /// Passes the paths separately, so that none can be read as an option or a pattern,
    /// and there can be any number of them.
    fn with_paths(arguments: &[&str], paths: &[String]) -> Self {
        let mut all = owned(&["--literal-pathspecs"]);
        all.extend(owned(arguments));
        all.extend(owned(&["--pathspec-from-file=-", "--pathspec-file-nul"]));
        Self::Git { arguments: all, input: Some(paths.iter().map(|p| format!("{p}\0")).collect()) }
    }

    fn describe(&self) -> String {
        match self {
            Self::Git { arguments, input: None } => format!("git {}", arguments.join(" ")),
            Self::Git { arguments, input: Some(input) } => {
                format!(
                    "git {}\n  {}",
                    arguments.join(" "),
                    input.trim_end_matches('\0').replace('\0', "\n  ")
                )
            }
            Self::MayClash(arguments) | Self::Online(arguments) => {
                format!("git {}", arguments.join(" "))
            }
            Self::Write { file, text } => {
                let name = match file {
                    TextFile::Project(path) => path,
                    TextFile::PrivateIgnore => ".git/info/exclude",
                };
                match text {
                    Some(text) => format!("write {name}\n{text}"),
                    None => format!("delete {name}"),
                }
            }
            Self::Delete(paths) => format!("delete\n  {}", paths.join("\n  ")),
        }
    }

    fn run(&self, repository: &Repository, accounts: &dyn Accounts) -> Result<()> {
        match self {
            Self::Git { arguments, input } => {
                let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
                let extra = Extra { input: input.as_deref(), ..Extra::default() };
                repository.git.change_with(&repository.folder, &arguments, &extra)?;
            }
            Self::MayClash(arguments) => {
                let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
                let result = repository.git.change(&repository.folder, &arguments);
                if result.is_err() && clashes(repository)? == 0 {
                    result?;
                }
            }
            Self::Online(arguments) => {
                let access = match repository.setting(SETTING)? {
                    Some(id) => Some(accounts.access(&id)?),
                    None => None,
                };
                let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
                online(&repository.git, &repository.folder, &arguments, access.as_ref())?;
            }
            Self::Write { file, text } => repository.write_text(file, text.as_deref())?,
            Self::Delete(paths) => {
                for path in paths {
                    repository.delete_inside(path)?;
                }
            }
        }
        Ok(())
    }
}

/// A preview, together with what carrying it out involves.
struct Plan {
    preview: Preview,
    done: String,
    undo: Option<Undo>,
    steps: Vec<Step>,
    /// Whether to make a snapshot first.
    changes_files: bool,
}

impl Plan {
    /// Describes the steps in the preview, so that approving covers exactly what will run.
    fn ready(mut self) -> Self {
        self.preview.git_commands = self.steps.iter().map(Step::describe).collect();
        self
    }
}

struct Pending {
    repository: Repository,
    requester: Requester,
    operation: Operation,
    preview: Preview,
}

/// How many requests from agents may wait at once, so that none can flood the person.
const MAX_WAITING: usize = 20;
const MAX_DECIDED: usize = 200;

#[derive(Default)]
struct State {
    last_id: u64,
    pending: BTreeMap<u64, Pending>,
    /// Answers for outside agents, which have to ask for them.
    decided: BTreeMap<u64, Decision>,
    locks: HashMap<PathBuf, Arc<Mutex<()>>>,
    log: Log,
}

impl Pending {
    fn is_from_agent(&self) -> bool {
        matches!(self.requester, Requester::Agent { .. })
    }
}

impl State {
    fn decide(&mut self, id: u64, requester: &Requester, decision: Decision) {
        if matches!(requester, Requester::Agent { .. }) {
            self.decided.insert(id, decision);
            while self.decided.len() > MAX_DECIDED {
                self.decided.pop_first();
            }
        }
    }
}

/// Holds proposals until the person decides, then carries out the approved ones.
pub struct ActionDesk {
    state: Mutex<State>,
    accounts: Arc<dyn Accounts>,
}

impl Default for ActionDesk {
    fn default() -> Self {
        Self { state: Mutex::default(), accounts: Arc::new(NoAccounts) }
    }
}

impl ActionDesk {
    /// Remembers what was done in `file`, so that it can be undone after a restart.
    pub fn with_log(file: PathBuf) -> Self {
        let state = Mutex::new(State { log: Log::open(file), ..State::default() });
        Self { state, ..Self::default() }
    }

    pub fn with_accounts(self, accounts: Arc<dyn Accounts>) -> Self {
        Self { accounts, ..self }
    }

    pub fn propose(
        &self,
        repository: Repository,
        requester: Requester,
        action: Action,
    ) -> Result<Proposal> {
        self.submit(repository, requester, Operation::Requested(action))
    }

    /// Proposes reversing an earlier action. It is previewed and approved like any other.
    pub fn propose_undo(&self, repository: Repository, undo_id: u64) -> Result<Proposal> {
        let entry = lock(&self.state)
            .log
            .find(undo_id)
            .filter(|entry| entry.folder == repository.folder && entry.can_undo())
            .cloned()
            .ok_or_else(|| {
                Error::new(ErrorKind::UnknownProposal, "This can no longer be undone.")
            })?;
        self.submit(repository, Requester::Person, Operation::Undo(entry))
    }

    /// What was done in a working folder, newest first.
    pub fn done(&self, folder: &Path) -> Vec<Done> {
        lock(&self.state).log.list(folder)
    }

    pub fn cancel(&self, id: u64) {
        let mut state = lock(&self.state);
        if let Some(pending) = state.pending.remove(&id) {
            state.decide(id, &pending.requester, Decision::Declined);
        }
    }

    /// Requests from outside agents about this project, oldest first.
    pub fn waiting(&self, repository: &Repository) -> Vec<Proposal> {
        let state = lock(&self.state);
        let ours = state.pending.iter().filter(|(_, pending)| {
            pending.is_from_agent() && pending.repository.shared_data == repository.shared_data
        });
        ours.map(|(&id, pending)| Proposal {
            id,
            folder: pending.repository.folder.clone(),
            requester: pending.requester.clone(),
            preview: pending.preview.clone(),
        })
        .collect()
    }

    /// What became of an outside agent's request.
    pub fn decision(&self, id: u64) -> Decision {
        let state = lock(&self.state);
        match state.pending.get(&id) {
            Some(pending) if pending.is_from_agent() => Decision::Waiting,
            _ => state.decided.get(&id).cloned().unwrap_or(Decision::Unknown),
        }
    }

    /// Carries out a proposal. Call this only when the person has just approved it.
    pub fn approve(&self, id: u64) -> Result<Outcome> {
        let (pending, folder_lock) = {
            let mut state = lock(&self.state);
            // Taking it out means that one approval can never run twice.
            let pending = state.pending.remove(&id).ok_or_else(|| {
                Error::new(
                    ErrorKind::UnknownProposal,
                    "This request is no longer waiting for approval.",
                )
            })?;
            let folder_lock =
                state.locks.entry(pending.repository.shared_data.clone()).or_default().clone();
            (pending, folder_lock)
        };
        let requester = pending.requester.clone();
        let result = {
            let _one_at_a_time = lock(&folder_lock);
            self.carry_out(pending)
        };
        let decision = match &result {
            Ok(outcome) => Decision::Done { message: outcome.message.clone() },
            Err(error) => Decision::Failed { message: error.message.clone() },
        };
        lock(&self.state).decide(id, &requester, decision);
        result
    }

    fn carry_out(&self, pending: Pending) -> Result<Outcome> {
        let Pending { repository, operation, preview, .. } = pending;

        let changed = |error: Option<Error>| {
            let changed = Error::new(
                ErrorKind::ChangedSincePreview,
                "The project changed after this preview was made, so nothing was done. Please check it again.",
            );
            match error {
                Some(error) => changed.with_detail(&error.message),
                None => changed,
            }
        };
        let plan = self.plan(&repository, &operation).map_err(|e| changed(Some(e)))?;
        if plan.preview != preview {
            return Err(changed(None));
        }

        let snapshot = if plan.changes_files {
            repository.take_snapshot(&format!("Before: {}", preview.title))?.map(|made| made.id)
        } else {
            None
        };
        for step in &plan.steps {
            step.run(&repository, &*self.accounts)?;
        }

        let (message, undo) = match clashes(&repository)? {
            0 => (plan.done, plan.undo.map(|undo| undo.complete(&repository)).transpose()?),
            // Cancelling is offered instead of undoing until this is finished.
            _ if plan.steps.iter().any(|step| matches!(step, Step::MayClash(_))) => {
                ("Some files changed on both sides and need your decision.".into(), None)
            }
            _ => (plan.done, plan.undo),
        };

        let mut state = lock(&self.state);
        if let Operation::Undo(entry) = &operation {
            state.log.mark_undone(entry.id);
        }
        let undo_id = state.log.add(&repository.folder, &message, snapshot, undo);
        Ok(Outcome { message, undo_id })
    }

    fn submit(
        &self,
        repository: Repository,
        requester: Requester,
        operation: Operation,
    ) -> Result<Proposal> {
        let preview = self.plan(&repository, &operation)?.preview;
        let folder = repository.folder.clone();
        let mut state = lock(&self.state);
        if matches!(requester, Requester::Agent { .. })
            && state.pending.values().filter(|pending| pending.is_from_agent()).count()
                >= MAX_WAITING
        {
            return Err(invalid("Too many requests are already waiting for the person."));
        }
        state.last_id += 1;
        let id = state.last_id;
        let pending = Pending {
            repository,
            requester: requester.clone(),
            operation,
            preview: preview.clone(),
        };
        state.pending.insert(id, pending);
        Ok(Proposal { id, folder, requester, preview })
    }

    /// Works out what an operation would do right now. Must not change anything.
    fn plan(&self, repository: &Repository, operation: &Operation) -> Result<Plan> {
        match operation {
            Operation::Requested(action) => match action {
                Action::CreateBranch { name, start_at } => {
                    branch::plan_create(repository, name, start_at.as_deref())
                }
                Action::SwitchBranch { name } => branch::plan_switch(repository, name),
                Action::Discard { paths } => files::plan_discard(repository, paths),
                Action::RestoreSnapshot { id, paths } => {
                    files::plan_restore(repository, id, paths.as_deref())
                }
                Action::UseAccount { id } => {
                    settings::plan_use_account(repository, &*self.accounts, id.as_deref())
                }
                Action::SetIdentity { name, email } => {
                    settings::plan_set_identity(repository, name, email)
                }
                Action::Connect { address } => settings::plan_connect(repository, address),
                Action::Commit { message, paths } => {
                    commit::plan_commit(repository, message, paths)
                }
                Action::Upload => sync::plan_upload(repository, &*self.accounts),
                Action::GetUpdates => sync::plan_get_updates(repository),
                Action::Combine { branch } => sync::plan_combine(repository, branch),
                Action::Finish => sync::plan_finish(repository),
                Action::CancelUnfinished => sync::plan_cancel_unfinished(repository),
                Action::ResolveClash { path, keep } => clash::plan_resolve(repository, path, keep),
                Action::SetAside { name } => aside::plan_set_aside(repository, name),
                Action::BringBack { id } => aside::plan_bring_back(repository, id),
                Action::DeleteBranch { name } => branch::plan_delete(repository, name),
                Action::Hide { what, who, stop_tracking } => {
                    hide::plan_hide(repository, what, *who, *stop_tracking)
                }
                Action::RemoveHideRule { file, line, text } => {
                    hide::plan_remove_rule(repository, file.as_deref(), *line, text)
                }
            },
            Operation::Undo(entry) => match &entry.undo {
                Some(Undo::CreateBranch { name, commit }) => {
                    branch::plan_undo_create(repository, name, commit)
                }
                Some(Undo::SwitchBranch { previous }) => branch::plan_switch(repository, previous),
                Some(Undo::Files { paths }) => {
                    files::plan_undo_files(repository, entry.snapshot.as_deref(), paths)
                }
                Some(Undo::Settings { before }) => settings::plan_undo(repository, before),
                Some(Undo::Connect { address }) => settings::plan_disconnect(repository, address),
                Some(Undo::Commit { before, after }) => {
                    commit::plan_undo_commit(repository, before.as_deref(), after)
                }
                Some(Undo::Combine { before, after }) => {
                    sync::plan_undo_combine(repository, before, after)
                }
                Some(Undo::SetAside { id }) => aside::plan_bring_back(repository, id),
                Some(Undo::Resolve { path }) => clash::plan_undo_resolve(repository, path),
                Some(Undo::DeleteBranch { name, commit }) => {
                    branch::plan_create(repository, name, Some(commit))
                }
                Some(Undo::Text { file, before, after, untracked }) => hide::plan_undo_text(
                    repository,
                    file,
                    before.as_deref(),
                    after.as_deref(),
                    untracked,
                ),
                None => Err(invalid("This can't be undone.")),
            },
        }
    }
}

impl Undo {
    /// Adds what is only known after the action.
    fn complete(self, repository: &Repository) -> Result<Self> {
        Ok(match self {
            Self::Commit { before, .. } => {
                Self::Commit { before, after: repository.commit("HEAD")? }
            }
            Self::Combine { before, .. } => {
                Self::Combine { before, after: repository.commit("HEAD")? }
            }
            Self::SetAside { .. } => Self::SetAside { id: repository.commit("refs/stash")? },
            other => other,
        })
    }
}

/// How many files are waiting for a decision.
fn clashes(repository: &Repository) -> Result<usize> {
    let changes = repository.changes()?;
    Ok(changes.iter().filter(|change| change.kind == ChangeKind::Conflicted).count())
}

fn owned(list: &[&str]) -> Vec<String> {
    list.iter().map(|&item| item.to_owned()).collect()
}

/// A few names in full, and the number of the rest.
fn listed(paths: &[String]) -> String {
    const SHOWN: usize = 8;
    let names: Vec<_> = paths.iter().take(SHOWN).map(|path| format!("“{path}”")).collect();
    match paths.len().saturating_sub(SHOWN) {
        0 => names.join(", "),
        more => format!("{} and {more} more", names.join(", ")),
    }
}

fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::InvalidInput, message)
}

/// Every update to these values is a single step, so they stay usable after a panic.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
