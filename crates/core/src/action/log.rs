//! What was done through this app, so that it can be undone later.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::Undo;

const KEEP: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Entry {
    pub id: u64,
    pub folder: PathBuf,
    pub time: u64,
    pub message: String,
    /// The copy of uncommitted work made just before.
    pub snapshot: Option<String>,
    pub undo: Option<Undo>,
    pub undone: bool,
}

impl Entry {
    pub fn can_undo(&self) -> bool {
        self.undo.is_some() && !self.undone
    }
}

/// One thing that was done, as shown in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Done {
    pub id: u64,
    pub time: u64,
    pub message: String,
    pub undone: bool,
    pub can_undo: bool,
}

#[derive(Debug, Default)]
pub(super) struct Log {
    file: Option<PathBuf>,
    entries: Vec<Entry>,
}

impl Log {
    /// A missing or damaged file means starting afresh: only the undo list is lost.
    pub fn open(file: PathBuf) -> Self {
        let entries = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            file: Some(file),
            entries,
        }
    }

    pub fn find(&self, id: u64) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// Returns the new entry's ID if it can be undone.
    pub fn add(
        &mut self,
        folder: &Path,
        message: &str,
        snapshot: Option<String>,
        undo: Option<Undo>,
    ) -> Option<u64> {
        let id = self.entries.last().map_or(0, |last| last.id) + 1;
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let can_undo = undo.is_some();
        self.entries.push(Entry {
            id,
            folder: folder.into(),
            time,
            message: message.into(),
            snapshot,
            undo,
            undone: false,
        });
        let extra = self.entries.len().saturating_sub(KEEP);
        self.entries.drain(..extra);
        self.save();
        can_undo.then_some(id)
    }

    pub fn mark_undone(&mut self, id: u64) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
            entry.undone = true;
        }
        self.save();
    }

    pub fn list(&self, folder: &Path) -> Vec<Done> {
        let entries = self
            .entries
            .iter()
            .rev()
            .filter(|entry| entry.folder == folder);
        entries
            .map(|entry| Done {
                id: entry.id,
                time: entry.time,
                message: entry.message.clone(),
                undone: entry.undone,
                can_undo: entry.can_undo(),
            })
            .collect()
    }

    /// The action itself has already succeeded, so failing to save must not look like a
    /// failure. Undo still works until the app closes.
    fn save(&self) {
        let Some(file) = &self.file else { return };
        let _ = file.parent().map(fs::create_dir_all);
        if let Ok(bytes) = serde_json::to_vec(&self.entries) {
            // Written beside it first, so that a crash can't leave half a file.
            let partial = file.with_extension("partial");
            let _ = fs::write(&partial, bytes).and_then(|()| fs::rename(&partial, file));
        }
    }
}
