//! Hidden copies of uncommitted work.
//!
//! A snapshot is an ordinary Git commit that no branch contains, kept by a private name
//! under `refs/branchboard/`. Making one never touches the files, the index or any branch.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::git::Extra;
use crate::{Error, Repository, Result};

const PREFIX: &str = "refs/branchboard/snapshots/";
const KEEP: usize = 60;
const KEEP_FOR: Duration = Duration::from_secs(14 * 24 * 60 * 60);
const MAX_NEW_FILE: u64 = 50 * 1024 * 1024;

/// Names that usually hold passwords or keys. Copies of those must not pile up.
const PRIVATE_NAMES: [&str; 12] = [
    ".env",
    ".env.*",
    "*.pem",
    "*.key",
    "*.p12",
    "*.pfx",
    "*.keystore",
    "*.jks",
    "id_rsa",
    "id_ed25519",
    ".netrc",
    "credentials.json",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub id: String,
    pub time: i64,
    /// Why it was made, in plain language.
    pub reason: String,
    pub branch: String,
    #[serde(skip)]
    name: String,
    #[serde(skip)]
    folder: PathBuf,
    #[serde(skip)]
    tree: String,
}

impl Repository {
    /// Keeps a copy of all uncommitted work, except files [`Self::is_kept`] rules out.
    /// Returns `None` if there is nothing to keep.
    pub fn take_snapshot(&self, reason: &str) -> Result<Option<Snapshot>> {
        let changes = self.changes()?;
        if changes.is_empty() {
            return Ok(None);
        }
        let temporary = tempfile::tempdir().map_err(crate::error::unwritable)?;
        let index = temporary.path().join("index");
        let real_index = PathBuf::from(self.ask(&[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "index",
        ])?);
        // Starting from the real index saves Git from reading every file again.
        if real_index.exists() {
            std::fs::copy(&real_index, &index).map_err(crate::error::unwritable)?;
        }
        let paths: String = changes
            .iter()
            .flat_map(|change| [Some(&change.path), change.previous_path.as_ref()])
            .flatten()
            .filter(|path| self.is_kept(path))
            .map(|path| format!("{path}\0"))
            .collect();
        let run = |args: &[&str], input: &str| {
            let extra = Extra {
                index: Some(&index),
                input: Some(input),
                ..Extra::default()
            };
            self.git.read_with(&self.folder, args, &extra)
        };
        // `--remove` also records files that are gone.
        run(
            &["update-index", "--add", "--remove", "-z", "--stdin"],
            &paths,
        )?;
        // Paths still in conflict can't be stored, and are private or too large. Leave them out.
        let clashing = run(&["diff", "--name-only", "--diff-filter=U", "-z"], "")?;
        run(
            &["update-index", "--force-remove", "-z", "--stdin"],
            &clashing,
        )?;
        let tree = run(&["write-tree"], "")?;

        let previous = self.snapshots()?;
        if let Some(latest) = previous.first().filter(|latest| latest.tree == tree) {
            return Ok(Some(latest.clone()));
        }
        let head = self.resolve_commit("HEAD")?;
        let branch = self.head()?.to_string();
        let message = format!("{reason}\n\n{branch}\n{}", self.folder.display());
        let mut args = vec!["commit-tree", &tree, "-F", "-"];
        if let Some(head) = &head {
            args.extend(["-p", head]);
        }
        let id = run(&args, &message)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        // The start of the ID keeps two made in the same millisecond apart.
        let name = format!("{PREFIX}{:013}-{}", now.as_millis(), &id[..12]);
        self.git.change(&self.folder, &["update-ref", &name, &id])?;
        self.forget_old_snapshots(&previous, now)?;
        Ok(Some(Snapshot {
            id,
            time: now.as_secs() as i64,
            reason: reason.into(),
            branch,
            name,
            folder: self.folder.clone(),
            tree,
        }))
    }

    /// Snapshots of this working folder, newest first.
    pub fn snapshots(&self) -> Result<Vec<Snapshot>> {
        let format = "--format=%(refname)%00%(objectname)%00%(tree)%00%(creatordate:unix)%00\
                      %(contents:subject)%00%(contents:body)%00";
        let text = self.ask(&["for-each-ref", "--sort=-refname", format, PREFIX])?;
        Ok(crate::overview::records(&text)
            .filter_map(|[name, id, tree, time, reason, body]| {
                let (branch, folder) = body.trim_end_matches('\n').split_once('\n')?;
                Some(Snapshot {
                    id: id.into(),
                    time: time.parse().ok()?,
                    reason: reason.into(),
                    branch: branch.into(),
                    name: name.trim_start_matches('\n').into(),
                    folder: folder.into(),
                    tree: tree.into(),
                })
            })
            .filter(|snapshot| snapshot.folder == self.folder)
            .collect())
    }

    /// Whether snapshots include this file. Likely secrets and very large files are left out.
    pub(crate) fn is_kept(&self, path: &str) -> bool {
        let size = std::fs::symlink_metadata(self.folder.join(path)).map_or(0, |file| file.len());
        !is_private(path) && size <= MAX_NEW_FILE
    }

    fn forget_old_snapshots(&self, previous: &[Snapshot], now: Duration) -> Result<()> {
        let oldest = now.saturating_sub(KEEP_FOR).as_secs() as i64;
        for (index, snapshot) in previous.iter().enumerate() {
            if index + 1 >= KEEP || snapshot.time < oldest {
                self.git.change(
                    &self.folder,
                    &["update-ref", "-d", &snapshot.name, &snapshot.id],
                )?;
            }
        }
        Ok(())
    }
}

/// Makes snapshots of several working folders at regular times, until it is dropped.
pub struct SnapshotKeeper {
    /// Dropping this wakes the thread, which then ends.
    _stop: Sender<()>,
}

impl SnapshotKeeper {
    pub fn start(
        folders: Vec<Repository>,
        every: Duration,
        on_failure: impl Fn(Error) + Send + 'static,
    ) -> Self {
        let (stop, stopped) = mpsc::channel();
        thread::spawn(move || {
            loop {
                for folder in &folders {
                    if let Err(error) = folder.take_snapshot("Automatic copy") {
                        on_failure(error);
                    }
                }
                if stopped.recv_timeout(every) != Err(RecvTimeoutError::Timeout) {
                    return;
                }
            }
        });
        Self { _stop: stop }
    }
}

/// Whether a file's name suggests that it holds passwords or keys.
pub(crate) fn is_private(path: &str) -> bool {
    let name = Path::new(path)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let example = [".example", ".sample", ".template"]
        .iter()
        .any(|end| name.ends_with(end));
    !example
        && PRIVATE_NAMES
            .iter()
            .any(|pattern| match pattern.split_once('*') {
                Some((start, end)) => name.starts_with(start) && name.ends_with(end),
                None => name == *pattern,
            })
}

#[cfg(test)]
mod tests {
    use super::is_private;

    #[test]
    fn recognises_files_that_usually_hold_secrets() {
        for path in [".env", "api/.env.local", "certs/Server.PEM", "id_rsa"] {
            assert!(is_private(path), "{path}");
        }
        for path in [
            ".env.example",
            "environment.ts",
            "keyboard.js",
            "id_rsa.pub",
            "monkey.txt",
        ] {
            assert!(!is_private(path), "{path}");
        }
    }
}
