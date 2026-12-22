//! Notices when files change, so the screen stays correct while agents work.

use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::{Error, ErrorKind, Result};

/// Wait for a pause this long, so that a burst of changes causes one refresh.
const QUIET: Duration = Duration::from_millis(300);
/// Refresh at least this often during constant activity.
const LONGEST_WAIT: Duration = Duration::from_secs(2);

/// Watches until it is dropped.
pub struct ProjectWatcher {
    _watcher: RecommendedWatcher,
}

impl ProjectWatcher {
    pub fn start(folders: &[PathBuf], on_change: impl Fn() + Send + 'static) -> Result<Self> {
        let (sender, changes) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
            // After an error something may have been missed, so refresh to be safe.
            if event.map_or(true, |event| matters(&event)) {
                // Nobody is listening once the watcher is being dropped.
                let _ = sender.send(());
            }
        })
        .map_err(failed)?;
        for folder in folders {
            watcher
                .watch(folder, RecursiveMode::Recursive)
                .map_err(failed)?;
        }
        thread::spawn(move || {
            while changes.recv().is_ok() {
                let latest = Instant::now() + LONGEST_WAIT;
                while Instant::now() < latest {
                    match changes.recv_timeout(QUIET) {
                        Ok(()) => {}
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
                on_change();
            }
        });
        Ok(Self { _watcher: watcher })
    }
}

fn matters(event: &Event) -> bool {
    !matches!(event.kind, EventKind::Access(_))
        && (event.paths.is_empty()
            || event.paths.iter().any(|path| {
                let temporary = path
                    .extension()
                    .is_some_and(|extension| extension == "lock");
                let mut parts = path.components().map(|part| part.as_os_str());
                // Git's own storage. Anything visible also changes a file elsewhere.
                let storage = parts.any(|part| part == ".git")
                    && parts.next().is_some_and(|part| part == "objects");
                !temporary && !storage
            }))
}

fn failed(error: notify::Error) -> Error {
    Error::new(
        ErrorKind::WatchFailed,
        "Live updates aren't available for this project. Use Refresh instead.",
    )
    .with_detail(&error.to_string())
}
