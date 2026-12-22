//! What changed between two versions, and how two branches relate.

use serde::{Deserialize, Serialize};

use crate::files::is_binary;
use crate::overview::{ChangeKind, Commit, FileChange};
use crate::{Error, ErrorKind, Repository, Result};

const MAX_LINES: usize = 4000;
const MAX_NEW_FILE: u64 = 2 * 1024 * 1024;
const MAX_COMMITS: &str = "--max-count=200";

/// Which two versions to look at.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum DiffSource {
    /// The last commit, against the files as they are now.
    Uncommitted,
    /// What one commit changed. For a merge, compared with its first parent.
    Commit {
        id: String,
    },
    Between {
        old: String,
        new: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FileDiff {
    Text {
        parts: Vec<DiffPart>,
        /// There was more than fits on screen.
        shortened: bool,
    },
    Binary,
}

/// A run of lines around a change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffPart {
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    /// Line number before the change. Absent for added lines.
    pub old: Option<u32>,
    /// Line number after the change. Absent for removed lines.
    pub new: Option<u32>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    /// The last commit both sides share. Absent if they have nothing in common.
    pub base: Option<String>,
    pub ours: Side,
    pub theirs: Side,
    pub combining: Combining,
}

/// What one side did since the two went separate ways.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Side {
    pub commit: String,
    pub commits: Vec<Commit>,
    pub changes: Vec<FileChange>,
}

/// The result of a trial merge, which touches no files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Combining {
    Clean,
    Clashes { files: Vec<String> },
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HistoryQuery {
    /// A branch or commit. Every branch if absent.
    pub start: Option<String>,
    /// Only commits whose message contains this.
    pub text: String,
    pub skip: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDetails {
    pub message: String,
    pub changes: Vec<FileChange>,
}

impl Repository {
    pub fn file_diff(&self, source: &DiffSource, change: &FileChange) -> Result<FileDiff> {
        let (old, new) = match source {
            DiffSource::Uncommitted if !change.tracked => return self.new_file(&change.path),
            DiffSource::Uncommitted => (self.last_commit_or_nothing()?, None),
            DiffSource::Commit { id } => {
                let (old, new) = self.around(id)?;
                (old, Some(new))
            }
            DiffSource::Between { old, new } => (self.commit(old)?, Some(self.commit(new)?)),
        };
        let mut args = vec!["--literal-pathspecs", "diff"];
        // A repository may name programs for showing changes; never run them.
        args.extend([
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--find-renames",
            "-U3",
            &old,
        ]);
        args.extend(new.as_deref());
        args.push("--");
        args.extend(change.previous_path.as_deref());
        args.push(&change.path);
        parse_diff(&self.ask(&args)?)
    }

    pub fn commit_details(&self, id: &str) -> Result<CommitDetails> {
        let (old, new) = self.around(id)?;
        Ok(CommitDetails {
            message: self.ask(&[
                "log",
                "--max-count=1",
                "--no-show-signature",
                "--format=%B",
                &new,
                "--",
            ])?,
            changes: self.changes_between(&old, &new)?,
        })
    }

    pub fn compare(&self, ours: &str, theirs: &str) -> Result<Comparison> {
        let (ours, theirs) = (self.commit(ours)?, self.commit(theirs)?);
        let found = self
            .git
            .run(&self.folder, &["merge-base", &ours, &theirs])?;
        let base = found
            .status
            .success()
            .then(|| found.stdout.trim_end().to_owned());
        let start = match &base {
            Some(base) => base.clone(),
            None => self.empty_tree()?,
        };
        let side = |commit: &str, other: &str| -> Result<Side> {
            Ok(Side {
                commit: commit.into(),
                commits: self.log(&[MAX_COMMITS, commit, &format!("^{other}")])?,
                changes: self.changes_between(&start, commit)?,
            })
        };
        Ok(Comparison {
            ours: side(&ours, &theirs)?,
            theirs: side(&theirs, &ours)?,
            combining: if base.is_some() {
                self.try_combining(&ours, &theirs)?
            } else {
                Combining::Unknown
            },
            base,
        })
    }

    pub fn history(&self, query: &HistoryQuery) -> Result<Vec<Commit>> {
        let skip = format!("--skip={}", query.skip);
        let grep = format!("--grep={}", query.text);
        let mut args = vec!["--max-count=100", "--topo-order", &skip];
        if !query.text.is_empty() {
            args.extend(["--fixed-strings", "--regexp-ignore-case", &grep]);
        }
        let start;
        match &query.start {
            Some(name) => {
                start = self.commit(name)?;
                args.push(&start);
            }
            None if self.ask(&["for-each-ref", "--count=1"])?.is_empty() => return Ok(vec![]),
            None => args.extend(["--branches", "--remotes", "--tags"]),
        }
        self.log(&args)
    }

    pub(crate) fn try_combining(&self, ours: &str, theirs: &str) -> Result<Combining> {
        let args = [
            "merge-tree",
            "--write-tree",
            "--name-only",
            "--no-messages",
            "-z",
            ours,
            theirs,
        ];
        let output = self.git.run(&self.folder, &args)?;
        Ok(match output.status.code() {
            Some(0) => Combining::Clean,
            // The first item is the trial result; the rest are the files that clash.
            Some(1) => Combining::Clashes {
                files: output
                    .stdout
                    .split_terminator('\0')
                    .skip(1)
                    .map(Into::into)
                    .collect(),
            },
            _ => Combining::Unknown,
        })
    }

    fn changes_between(&self, old: &str, new: &str) -> Result<Vec<FileChange>> {
        let args = [
            "diff",
            "--no-ext-diff",
            "--name-status",
            "--find-renames",
            "-z",
            old,
            new,
            "--",
        ];
        let text = self.ask(&args)?;
        let mut parts = text.split_terminator('\0');
        let mut changes = Vec::new();
        while let Some(status) = parts.next() {
            let mut path = || {
                parts
                    .next()
                    .map(str::to_owned)
                    .ok_or_else(|| confusing(status))
            };
            let first = path()?;
            let (kind, previous_path, path) = match status.as_bytes().first() {
                Some(b'A') => (ChangeKind::New, None, first),
                Some(b'D') => (ChangeKind::Deleted, None, first),
                Some(b'R') => (ChangeKind::Renamed, Some(first), path()?),
                _ => (ChangeKind::Edited, None, first),
            };
            changes.push(FileChange {
                path,
                previous_path,
                kind,
                tracked: true,
            });
        }
        Ok(changes)
    }

    /// A commit, and what came before it.
    fn around(&self, id: &str) -> Result<(String, String)> {
        let new = self.commit(id)?;
        let old = match self.resolve_commit(&format!("{new}^"))? {
            Some(parent) => parent,
            None => self.empty_tree()?,
        };
        Ok((old, new))
    }

    pub(crate) fn last_commit_or_nothing(&self) -> Result<String> {
        match self.resolve_commit("HEAD")? {
            Some(commit) => Ok(commit),
            None => self.empty_tree(),
        }
    }

    /// Stands in for "before the first commit". Standard input is always empty here.
    fn empty_tree(&self) -> Result<String> {
        self.ask(&["hash-object", "-t", "tree", "--stdin"])
    }

    pub(crate) fn commit(&self, name: &str) -> Result<String> {
        self.resolve_commit(name)?.ok_or_else(|| {
            Error::new(
                ErrorKind::InvalidInput,
                format!("“{name}” could not be found in this project."),
            )
        })
    }

    fn new_file(&self, path: &str) -> Result<FileDiff> {
        // A link is described by where it leads, and never followed.
        let bytes = match std::fs::read_link(self.folder.join(path)) {
            Ok(target) => target.to_string_lossy().into_owned().into_bytes(),
            Err(_) => self.read_inside(path, MAX_NEW_FILE)?,
        };
        if is_binary(&bytes) {
            return Ok(FileDiff::Binary);
        }
        let text = String::from_utf8_lossy(&bytes);
        let lines: Vec<_> = (1..)
            .zip(text.lines())
            .take(MAX_LINES)
            .map(|(number, line)| DiffLine {
                old: None,
                new: Some(number),
                text: line.into(),
            })
            .collect();
        let shortened = text.lines().nth(MAX_LINES).is_some() || bytes.len() as u64 == MAX_NEW_FILE;
        let parts = if lines.is_empty() {
            vec![]
        } else {
            vec![DiffPart { lines }]
        };
        Ok(FileDiff::Text { parts, shortened })
    }
}

/// Reads a unified diff of one file.
fn parse_diff(text: &str) -> Result<FileDiff> {
    let mut parts: Vec<DiffPart> = Vec::new();
    let (mut old, mut new) = (0, 0);
    let mut in_header = true;
    // Not `lines()`, which would also remove a carriage return that belongs to the file.
    for (count, line) in text.split('\n').enumerate() {
        if count >= MAX_LINES {
            return Ok(FileDiff::Text {
                parts,
                shortened: true,
            });
        }
        if line.starts_with("diff --git ") {
            in_header = true;
        } else if let Some(position) = line.strip_prefix("@@ -") {
            in_header = false;
            (old, new) = starts(position).ok_or_else(|| confusing(line))?;
            parts.push(DiffPart { lines: vec![] });
        } else if in_header {
            if line.starts_with("Binary files ") {
                return Ok(FileDiff::Binary);
            }
        } else if let (Some(part), Some(marker)) = (parts.last_mut(), line.chars().next()) {
            let is_old = marker == ' ' || marker == '-';
            let is_new = marker == ' ' || marker == '+';
            // Anything else is a remark such as "No newline at end of file".
            if is_old || is_new {
                part.lines.push(DiffLine {
                    old: is_old.then_some(old),
                    new: is_new.then_some(new),
                    text: line[1..].into(),
                });
                old += u32::from(is_old);
                new += u32::from(is_new);
            }
        }
    }
    Ok(FileDiff::Text {
        parts,
        shortened: false,
    })
}

/// Reads the line numbers from `12,5 +14,6 @@ ...`.
fn starts(position: &str) -> Option<(u32, u32)> {
    let mut sides = position.split(' ');
    let first = |side: &str| side.split(',').next()?.parse().ok();
    Some((
        first(sides.next()?)?,
        first(sides.next()?.strip_prefix('+')?)?,
    ))
}

fn confusing(text: &str) -> Error {
    Error::new(
        ErrorKind::GitFailed,
        "Git answered in a way this app doesn't understand.",
    )
    .with_detail(text)
}
