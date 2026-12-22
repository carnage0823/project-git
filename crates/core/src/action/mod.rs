//! The one path by which anything changes a repository.
//!
//! 1. Someone proposes an [`Action`]: the person, the built-in assistant or an outside agent.
//! 2. [`ActionDesk::propose`] checks it and returns a [`Preview`]. Nothing has changed yet.
//! 3. The person approves. [`ActionDesk::approve`] works the preview out again and stops if it
//!    differs, because an agent may have changed the project in the meantime.
//!
//! Only the desktop shell may call `approve`, in response to a click. The assistant and
//! outside agents must never be given it.

mod branch;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use crate::{Error, ErrorKind, Repository, Result};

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
    /// The exact Git arguments, for the "Details" section.
    pub git_arguments: Vec<String>,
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

/// An action, or the reverse of one that was carried out here. Reversals can't be asked
/// for directly, so nobody can use one to remove something this app did not make.
#[derive(Debug, Clone)]
enum Operation {
    Requested(Action),
    Undo(Undo),
}

#[derive(Debug, Clone)]
enum Undo {
    CreateBranch { name: String, commit: String },
    SwitchBranch { previous: String },
}

/// A preview, together with what carrying it out involves.
struct Plan {
    preview: Preview,
    done: String,
    undo: Option<Undo>,
}

struct Pending {
    repository: Repository,
    operation: Operation,
    preview: Preview,
}

#[derive(Default)]
struct State {
    last_id: u64,
    pending: HashMap<u64, Pending>,
    undoable: HashMap<u64, (Repository, Undo)>,
    locks: HashMap<PathBuf, Arc<Mutex<()>>>,
}

impl State {
    fn next_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }
}

/// Holds proposals until the person decides, then carries out the approved ones.
#[derive(Default)]
pub struct ActionDesk {
    state: Mutex<State>,
}

impl ActionDesk {
    pub fn propose(
        &self,
        repository: Repository,
        requester: Requester,
        action: Action,
    ) -> Result<Proposal> {
        self.submit(repository, requester, Operation::Requested(action))
    }

    /// Proposes reversing an earlier action. It is previewed and approved like any other.
    pub fn propose_undo(&self, undo_id: u64) -> Result<Proposal> {
        let (repository, undo) = lock(&self.state)
            .undoable
            .get(&undo_id)
            .cloned()
            .ok_or_else(|| {
                Error::new(ErrorKind::UnknownProposal, "This can no longer be undone.")
            })?;
        self.submit(repository, Requester::Person, Operation::Undo(undo))
    }

    pub fn cancel(&self, id: u64) {
        lock(&self.state).pending.remove(&id);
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
            let folder_lock = state
                .locks
                .entry(pending.repository.shared_data.clone())
                .or_default()
                .clone();
            (pending, folder_lock)
        };
        let _one_at_a_time = lock(&folder_lock);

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
        let plan = plan(&pending.repository, &pending.operation).map_err(|e| changed(Some(e)))?;
        if plan.preview != pending.preview {
            return Err(changed(None));
        }

        let arguments: Vec<&str> = plan
            .preview
            .git_arguments
            .iter()
            .map(String::as_str)
            .collect();
        pending
            .repository
            .git
            .change(&pending.repository.folder, &arguments)?;

        let undo_id = plan.undo.map(|undo| {
            let mut state = lock(&self.state);
            let id = state.next_id();
            state.undoable.insert(id, (pending.repository, undo));
            id
        });
        Ok(Outcome {
            message: plan.done,
            undo_id,
        })
    }

    fn submit(
        &self,
        repository: Repository,
        requester: Requester,
        operation: Operation,
    ) -> Result<Proposal> {
        let preview = plan(&repository, &operation)?.preview;
        let folder = repository.folder.clone();
        let mut state = lock(&self.state);
        let id = state.next_id();
        state.pending.insert(
            id,
            Pending {
                repository,
                operation,
                preview: preview.clone(),
            },
        );
        Ok(Proposal {
            id,
            folder,
            requester,
            preview,
        })
    }
}

/// Works out what an operation would do right now. Must not change anything.
fn plan(repository: &Repository, operation: &Operation) -> Result<Plan> {
    match operation {
        Operation::Requested(Action::CreateBranch { name, start_at }) => {
            branch::plan_create(repository, name, start_at.as_deref())
        }
        Operation::Requested(Action::SwitchBranch { name })
        | Operation::Undo(Undo::SwitchBranch { previous: name }) => {
            branch::plan_switch(repository, name)
        }
        Operation::Undo(Undo::CreateBranch { name, commit }) => {
            branch::plan_undo_create(repository, name, commit)
        }
    }
}

/// Every update to these values is a single step, so they stay usable after a panic.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
