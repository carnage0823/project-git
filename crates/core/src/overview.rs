//! Everything the project screen shows, read in one go. Never changes anything.

use std::path::{Path, PathBuf};
use std::thread;

use serde::{Deserialize, Serialize};

use crate::repository::Head;
use crate::{Error, ErrorKind, Repository, Result};

const RECENT_COMMITS: &str = "--max-count=30";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub name: String,
    pub folder: PathBuf,
    pub head: Head,
    pub upload: Upload,
    pub unfinished: Option<Unfinished>,
    /// Only the latest part of the history was downloaded.
    pub shallow: bool,
    pub changes: Vec<FileChange>,
    pub commits: Vec<Commit>,
    pub branches: Vec<Branch>,
    pub working_folders: Vec<WorkingFolder>,
}

/// How a branch compares with its online copy, as of the last time Git checked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Upload {
    /// The project has no online copy at all.
    NoRemote,
    /// The project has an online copy, but this branch is not linked to it.
    NotLinked,
    /// The online branch it was linked to has been deleted.
    Gone { upstream: String },
    Linked {
        upstream: String,
        ahead: u32,
        behind: u32,
    },
}

/// Something that was started and must be finished or cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Unfinished {
    Merge,
    Rebase,
    CherryPick,
    Revert,
    Bisect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    New,
    Edited,
    Deleted,
    Renamed,
    Conflicted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    pub previous_path: Option<String>,
    pub kind: ChangeKind,
    /// False for new files that Git has not been told about.
    pub tracked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub id: String,
    pub parents: Vec<String>,
    pub author: String,
    /// Seconds since 1970.
    pub time: i64,
    pub message: String,
    /// Branches and tags that point here, such as `refs/tags/v1`.
    pub labels: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    pub name: String,
    pub full_name: String,
    pub online: bool,
    pub commit: String,
    pub time: i64,
    pub message: String,
    /// Absent for online branches.
    pub upload: Option<Upload>,
    /// The working folder that has it open.
    pub open_in: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkingFolder {
    pub folder: PathBuf,
    pub branch: Option<String>,
    pub exists: bool,
    /// The one this overview describes.
    pub current: bool,
    /// Absent if it could not be read.
    pub changed_files: Option<usize>,
}

impl Repository {
    pub fn overview(&self) -> Result<Overview> {
        // Independent questions, so ask them at the same time.
        thread::scope(|scope| {
            let changes = scope.spawn(|| self.changes());
            let branches = scope.spawn(|| self.branches());
            let working_folders = scope.spawn(|| self.working_folders());
            let commits = scope.spawn(|| self.commits("HEAD", RECENT_COMMITS));
            let head = self.head()?;
            let branches = join(branches)?;
            let upload = match &head {
                Head::Branch { name } => branches
                    .iter()
                    .find(|branch| !branch.online && branch.name == *name)
                    .and_then(|branch| branch.upload.clone()),
                _ => None,
            };
            Ok(Overview {
                name: self
                    .folder
                    .file_name()
                    .unwrap_or(self.folder.as_os_str())
                    .to_string_lossy()
                    .into(),
                folder: self.folder.clone(),
                upload: match upload {
                    Some(upload) => upload,
                    None if self.has_remote()? => Upload::NotLinked,
                    None => Upload::NoRemote,
                },
                head,
                unfinished: self.unfinished()?,
                shallow: self.ask(&["rev-parse", "--is-shallow-repository"])? == "true",
                changes: join(changes)?,
                commits: join(commits)?,
                branches,
                working_folders: join(working_folders)?,
            })
        })
    }

    /// Recent commits on a branch or commit, newest first. Empty if it has none.
    pub fn recent_commits(&self, name: &str) -> Result<Vec<Commit>> {
        self.commits(name, RECENT_COMMITS)
    }

    fn commits(&self, name: &str, limit: &str) -> Result<Vec<Commit>> {
        match self.resolve_commit(name)? {
            Some(commit) => self.log(&[limit, &commit]),
            None => Ok(vec![]),
        }
    }

    /// Runs `git log`. Any names in `args` must already have been checked.
    pub(crate) fn log(&self, args: &[&str]) -> Result<Vec<Commit>> {
        let format = "--format=%H%x00%P%x00%an%x00%ct%x00%s%x00%D";
        let mut command = vec![
            "log",
            "-z",
            "--no-show-signature",
            "--decorate=full",
            format,
        ];
        command.extend(args);
        command.push("--");
        records(&self.ask(&command)?)
            .map(|[id, parents, author, time, message, labels]| {
                Ok(Commit {
                    id: id.into(),
                    parents: parents.split_whitespace().map(Into::into).collect(),
                    author: author.into(),
                    time: number(time)?,
                    message: message.into(),
                    labels: labels
                        .split(", ")
                        .map(|label| {
                            label
                                .trim_start_matches("HEAD -> ")
                                .trim_start_matches("tag: ")
                        })
                        .filter(|label| label.starts_with("refs/") && !label.ends_with("/HEAD"))
                        .map(Into::into)
                        .collect(),
                })
            })
            .collect()
    }

    pub fn changes(&self) -> Result<Vec<FileChange>> {
        parse_status(&self.ask(&["status", "--porcelain=v2", "-z", "--untracked-files=all"])?)
    }

    pub fn branches(&self) -> Result<Vec<Branch>> {
        let has_remote = self.has_remote()?;
        let format = "--format=%(refname)%00%(objectname)%00%(committerdate:unix)%00%(subject)%00\
                      %(upstream:short)%00%(upstream:track,nobracket)%00%(worktreepath)%00%(symref)%00";
        let text = self.ask(&[
            "for-each-ref",
            "--sort=-committerdate",
            format,
            "refs/heads",
            "refs/remotes",
        ])?;
        let mut branches = Vec::new();
        for [
            name,
            commit,
            time,
            message,
            upstream,
            track,
            open_in,
            points_to,
        ] in records(&text)
        {
            let full_name = name.trim_start_matches('\n');
            // `origin/HEAD` only says which online branch is the main one.
            if !points_to.is_empty() {
                continue;
            }
            let local = full_name.strip_prefix("refs/heads/");
            let Some(name) = local.or_else(|| full_name.strip_prefix("refs/remotes/")) else {
                continue;
            };
            branches.push(Branch {
                name: name.into(),
                full_name: full_name.into(),
                online: local.is_none(),
                commit: commit.into(),
                // Absent if the branch points at something other than a commit.
                time: time.parse().unwrap_or(0),
                message: message.into(),
                upload: local
                    .map(|_| upload(has_remote, upstream, track))
                    .transpose()?,
                open_in: (!open_in.is_empty()).then(|| open_in.into()),
            });
        }
        Ok(branches)
    }

    pub fn working_folders(&self) -> Result<Vec<WorkingFolder>> {
        let text = self.ask(&["worktree", "list", "--porcelain", "-z"])?;
        let here = self.folder.canonicalize().ok();
        let mut folders = Vec::new();
        for entry in text.split("\0\0") {
            let mut folder = None;
            let mut branch = None;
            let mut bare = false;
            for line in entry.split('\0') {
                if let Some(path) = line.strip_prefix("worktree ") {
                    folder = Some(PathBuf::from(path));
                } else if let Some(name) = line.strip_prefix("branch ") {
                    branch = Some(name.strip_prefix("refs/heads/").unwrap_or(name).to_owned());
                } else if line == "bare" {
                    bare = true;
                }
            }
            if let (Some(folder), false) = (folder, bare) {
                folders.push(WorkingFolder {
                    exists: folder.is_dir(),
                    current: here.is_some() && folder.canonicalize().ok() == here,
                    changed_files: None,
                    folder,
                    branch,
                });
            }
        }
        thread::scope(|scope| {
            for item in folders.iter_mut().filter(|item| item.exists) {
                scope.spawn(|| item.changed_files = self.count_changes(&item.folder));
            }
        });
        Ok(folders)
    }

    fn count_changes(&self, folder: &Path) -> Option<usize> {
        let text = self
            .git
            .read(
                folder,
                &["status", "--porcelain=v2", "-z", "--untracked-files=all"],
            )
            .ok()?;
        parse_status(&text).ok().map(|changes| changes.len())
    }

    pub(crate) fn has_remote(&self) -> Result<bool> {
        Ok(!self.ask(&["remote"])?.is_empty())
    }

    pub(crate) fn unfinished(&self) -> Result<Option<Unfinished>> {
        let private = PathBuf::from(self.ask(&["rev-parse", "--absolute-git-dir"])?);
        Ok([
            ("rebase-merge", Unfinished::Rebase),
            ("rebase-apply", Unfinished::Rebase),
            ("MERGE_HEAD", Unfinished::Merge),
            ("CHERRY_PICK_HEAD", Unfinished::CherryPick),
            ("REVERT_HEAD", Unfinished::Revert),
            ("BISECT_LOG", Unfinished::Bisect),
        ]
        .into_iter()
        .find_map(|(file, state)| private.join(file).exists().then_some(state)))
    }

    pub(crate) fn ask(&self, args: &[&str]) -> Result<String> {
        self.git.read(&self.folder, args)
    }
}

fn join<T>(task: thread::ScopedJoinHandle<'_, Result<T>>) -> Result<T> {
    task.join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// Splits NUL-separated text into groups of `N` fields.
pub(crate) fn records<const N: usize>(text: &str) -> impl Iterator<Item = [&str; N]> {
    let mut fields = text.split('\0');
    std::iter::from_fn(move || {
        let mut record = [""; N];
        for field in &mut record {
            *field = fields.next()?;
        }
        Some(record)
    })
}

fn upload(has_remote: bool, upstream: &str, track: &str) -> Result<Upload> {
    if upstream.is_empty() {
        return Ok(if has_remote {
            Upload::NotLinked
        } else {
            Upload::NoRemote
        });
    }
    let upstream = upstream.to_owned();
    if track == "gone" {
        return Ok(Upload::Gone { upstream });
    }
    let (mut ahead, mut behind) = (0, 0);
    for part in track.split(", ") {
        if let Some(count) = part.strip_prefix("ahead ") {
            ahead = number(count)?;
        } else if let Some(count) = part.strip_prefix("behind ") {
            behind = number(count)?;
        }
    }
    Ok(Upload::Linked {
        upstream,
        ahead,
        behind,
    })
}

/// Reads `git status --porcelain=v2 -z`.
fn parse_status(text: &str) -> Result<Vec<FileChange>> {
    let mut changes = Vec::new();
    let mut entries = text.split_terminator('\0');
    while let Some(entry) = entries.next() {
        let (marker, rest) = entry.split_once(' ').ok_or_else(|| unexpected(entry))?;
        // The number of fields before the path, which may itself contain spaces.
        let fields = match marker {
            "1" => 7,
            "2" => 8,
            "u" => 9,
            "?" => 0,
            _ => continue,
        };
        let path = rest
            .splitn(fields + 1, ' ')
            .nth(fields)
            .ok_or_else(|| unexpected(entry))?;
        // The two status letters. New files have none: their path comes straight away.
        let letters = if fields > 0 {
            rest.as_bytes().get(..2).unwrap_or_default()
        } else {
            &[]
        };
        let has = |letter: u8| letters.contains(&letter);
        let kind = match marker {
            "?" => ChangeKind::New,
            "u" => ChangeKind::Conflicted,
            _ if has(b'D') => ChangeKind::Deleted,
            "2" if has(b'R') => ChangeKind::Renamed,
            "2" => ChangeKind::New,
            _ if has(b'A') => ChangeKind::New,
            _ => ChangeKind::Edited,
        };
        let previous = if marker == "2" { entries.next() } else { None };
        changes.push(FileChange {
            path: path.into(),
            previous_path: previous
                .filter(|_| kind == ChangeKind::Renamed)
                .map(Into::into),
            kind,
            tracked: marker != "?",
        });
    }
    changes.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(changes)
}

fn number<T: std::str::FromStr>(text: &str) -> Result<T> {
    text.trim().parse().map_err(|_| unexpected(text))
}

fn unexpected(text: &str) -> Error {
    Error::new(
        ErrorKind::GitFailed,
        "Git answered in a way this app doesn't understand.",
    )
    .with_detail(text)
}
