//! Remembers where every branch was when the person last looked at a project.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use branchboard_core::news::{BranchNews, Heads};
use branchboard_core::{Repository, Result};
use branchboard_storage::{read_or_default, write};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Look {
    time: u64,
    heads: Heads,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct News {
    /// When the person last looked, in seconds since 1970.
    since: u64,
    branches: Vec<BranchNews>,
}

pub struct Seen {
    file: PathBuf,
    looks: Mutex<BTreeMap<PathBuf, Look>>,
}

impl Seen {
    /// If the file can't be read, everything counts as seen for the first time.
    pub fn open(file: PathBuf) -> Self {
        let looks = Mutex::new(read_or_default(&file).unwrap_or_default());
        Self { file, looks }
    }

    /// What happened since the last look. `None` if this is the first, or nothing did.
    pub fn news(&self, project: &Repository) -> Result<Option<News>> {
        let looks = self.looks.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(look) = looks.get(project.shared_data()).cloned() else { return Ok(None) };
        drop(looks);
        let branches = project.news_since(&look.heads)?;
        Ok((!branches.is_empty()).then_some(News { since: look.time, branches }))
    }

    pub fn mark(&self, project: &Repository) -> Result<()> {
        let heads = project.heads()?;
        let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let mut looks = self.looks.lock().unwrap_or_else(PoisonError::into_inner);
        let key = project.shared_data().to_owned();
        looks.insert(key, Look { time, heads });
        write(&self.file, &*looks)
    }
}

#[cfg(test)]
mod tests {
    use branchboard_core::Git;
    use branchboard_testkit::TestRepo;

    use super::*;

    #[test]
    fn tells_only_what_is_new_even_after_a_restart() {
        let (repo, temp) = (TestRepo::with_commit(), tempfile::tempdir().unwrap());
        let project = Repository::open(Git::locate().unwrap(), repo.folder()).unwrap();
        let file = temp.path().join("seen.json");
        let seen = Seen::open(file.clone());
        assert!(seen.news(&project).unwrap().is_none());
        seen.mark(&project).unwrap();
        assert!(seen.news(&project).unwrap().is_none());
        repo.commit_file("a.txt", "1", "Meanwhile");
        let seen = Seen::open(file);
        assert_eq!(seen.news(&project).unwrap().unwrap().branches.len(), 1);
        seen.mark(&project).unwrap();
        assert!(seen.news(&project).unwrap().is_none());
    }
}
