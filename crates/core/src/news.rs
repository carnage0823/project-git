//! What others did: new commits since the person last looked, work that clashes, and what
//! to look at before combining a branch. Never changes anything.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::diff::Combining;
use crate::overview::{Commit, FileChange};
use crate::{Git, Repository, Result};

const MAX_COMMITS: &str = "--max-count=20";
const MAX_BRANCHES: usize = 30;
/// Keeps the command short enough for Windows.
const MAX_KNOWN: usize = 500;
/// Every pair is compared, so this bounds the work.
const MAX_FOLDERS: usize = 8;

/// Local branches by full name, with the commit each is at.
pub type Heads = BTreeMap<String, String>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchNews {
    pub name: String,
    pub open_in: Option<PathBuf>,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum What {
    New {
        commits: Vec<Commit>,
    },
    Moved {
        commits: Vec<Commit>,
        /// Commits that were there before are no longer part of it.
        rewritten: bool,
    },
    Deleted,
}

/// Two working folders whose work doesn't fit together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClashAlert {
    pub one: PathBuf,
    pub other: PathBuf,
    /// True for commits that clash, false if both have uncommitted changes to these files.
    pub committed: bool,
    pub files: Vec<String>,
}

/// Facts to look at before combining a branch into the open one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    /// Where the two went separate ways. Absent if they share no history.
    pub base: Option<String>,
    pub commit: String,
    pub commits: usize,
    pub changes: Vec<FileChange>,
    pub combining: Combining,
    pub worries: Vec<String>,
}

impl Repository {
    /// Git's own folder for this project, which is the same for all its working folders.
    pub fn shared_data(&self) -> &Path {
        &self.shared_data
    }

    pub fn git(&self) -> &Git {
        &self.git
    }

    pub fn heads(&self) -> Result<Heads> {
        let text =
            self.ask(&["for-each-ref", "--format=%(refname) %(objectname)", "refs/heads"])?;
        Ok(text
            .lines()
            .filter_map(|line| line.rsplit_once(' '))
            .map(|(name, commit)| (name.to_owned(), commit.to_owned()))
            .collect())
    }

    /// What changed on local branches since they were at `before`.
    pub fn news_since(&self, before: &Heads) -> Result<Vec<BranchNews>> {
        let mut news = Vec::new();
        for branch in self.branches()?.into_iter().filter(|branch| !branch.online) {
            if news.len() == MAX_BRANCHES {
                break;
            }
            let what = match before.get(&branch.full_name) {
                Some(old) if *old == branch.commit => continue,
                Some(old) => What::Moved {
                    commits: self.commits_without(&branch.commit, [old])?,
                    rewritten: !self.includes(&branch.commit, old)?,
                },
                None => {
                    What::New { commits: self.commits_without(&branch.commit, before.values())? }
                }
            };
            news.push(BranchNews { name: branch.name, open_in: branch.open_in, what });
        }
        let now = self.heads()?;
        let gone = before.keys().filter(|name| !now.contains_key(*name));
        news.extend(gone.take(MAX_BRANCHES).map(|name| BranchNews {
            name: name.trim_start_matches("refs/heads/").into(),
            open_in: None,
            what: What::Deleted,
        }));
        Ok(news)
    }

    fn commits_without<'a>(
        &self,
        commit: &str,
        known: impl IntoIterator<Item = &'a String>,
    ) -> Result<Vec<Commit>> {
        // Saved IDs may have been cleaned up by Git since, or come from a damaged file.
        let known: Vec<_> = known
            .into_iter()
            .filter(|id| id.len() >= 40 && id.bytes().all(|b| b.is_ascii_hexdigit()))
            .take(MAX_KNOWN)
            .map(|id| format!("^{id}"))
            .collect();
        let mut args = vec![MAX_COMMITS, "--ignore-missing", commit];
        args.extend(known.iter().map(String::as_str));
        self.log(&args)
    }

    /// Whether `old` is part of the history of `new`.
    pub(crate) fn includes(&self, new: &str, old: &str) -> Result<bool> {
        let Some(old) = self.resolve_commit(old)? else { return Ok(false) };
        let output = self.git.run(&self.folder, &["merge-base", "--is-ancestor", &old, new])?;
        Ok(output.status.success())
    }

    /// Work in different working folders that will be hard to combine.
    pub fn clash_alerts(&self) -> Result<Vec<ClashAlert>> {
        let mut places = Vec::new();
        let folders = self.working_folders()?;
        for item in folders.into_iter().filter(|item| item.exists).take(MAX_FOLDERS) {
            let place = Self { folder: item.folder, ..self.clone() };
            // One unreadable folder must not hide what is known about the others.
            let Ok(changes) = place.changes() else { continue };
            let paths: Vec<_> = changes.into_iter().map(|change| change.path).collect();
            places.push((place.resolve_commit("HEAD")?, paths, place.folder));
        }
        let mut alerts = Vec::new();
        for (index, (commit, paths, folder)) in places.iter().enumerate() {
            for (other_commit, other_paths, other) in &places[index + 1..] {
                let mut add = |committed, files: Vec<String>| {
                    if !files.is_empty() {
                        let (one, other) = (folder.clone(), other.clone());
                        alerts.push(ClashAlert { one, other, committed, files });
                    }
                };
                add(false, paths.iter().filter(|p| other_paths.contains(p)).cloned().collect());
                if let (Some(ours), Some(theirs)) = (commit, other_commit)
                    && ours != theirs
                    && let Combining::Clashes { files } = self.try_combining(ours, theirs)?
                {
                    add(true, files);
                }
            }
        }
        Ok(alerts)
    }

    pub fn review(&self, branch: &str) -> Result<Review> {
        let compared = self.compare("HEAD", branch)?;
        let theirs = compared.theirs;
        let without_ours = format!("^{}", compared.ours.commit);
        let range = [theirs.commit.as_str(), &without_ours];
        let commits = self.ask(&["rev-list", "--count", range[0], range[1]])?;
        Ok(Review {
            worries: self.worries_about_commits(&range)?,
            base: compared.base,
            commits: commits.trim().parse().unwrap_or(theirs.commits.len()),
            commit: theirs.commit,
            changes: theirs.changes,
            combining: compared.combining,
        })
    }
}
