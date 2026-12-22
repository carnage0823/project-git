//! Answers to questions about the past. Never changes anything.

use std::collections::HashSet;
use std::path::PathBuf;

use serde::Serialize;

use crate::overview::{Commit, Unfinished, records};
use crate::{Error, ErrorKind, Repository, Result};

/// How a search for the commit that broke something is going.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Search {
    /// The version in the files now.
    pub trying: Commit,
    /// About how many more versions to try after this one.
    pub steps_left: u32,
    /// The first broken commit, once found.
    pub found: Option<Commit>,
    /// Every version that is left was skipped, so the cause can't be narrowed down.
    pub stuck: bool,
}

/// Lines next to each other that were last changed by the same commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Origin {
    /// Absent for lines that aren't committed yet.
    pub commit: Option<String>,
    pub author: String,
    pub time: i64,
    pub message: String,
    pub first_line: usize,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionMark {
    pub name: String,
    pub commit: String,
    pub time: i64,
    pub message: String,
}

impl Repository {
    pub fn search(&self) -> Result<Option<Search>> {
        if self.unfinished()? != Some(Unfinished::Bisect) {
            return Ok(None);
        }
        let private = PathBuf::from(self.ask(&["rev-parse", "--absolute-git-dir"])?);
        let log = std::fs::read_to_string(private.join("BISECT_LOG")).unwrap_or_default();
        let found = log
            .lines()
            .filter_map(|line| line.strip_prefix("# first bad commit: ["))
            .filter_map(|rest| rest.split(']').next())
            .next_back();
        let one = |name: &str| -> Result<Commit> {
            let commit = self.commit(name)?;
            self.log(&["--max-count=1", &commit])?
                .pop()
                .ok_or_else(|| Error::new(ErrorKind::GitFailed, "That commit is missing."))
        };
        // Someone may have started it elsewhere, with other words than good and bad.
        let left = if self.resolve_commit("refs/bisect/bad")?.is_some() {
            let args = [
                "rev-list",
                "--bisect-vars",
                "refs/bisect/bad",
                "--not",
                "--glob=refs/bisect/good-*",
            ];
            let text = self.ask(&args)?;
            let steps = text.lines().find_map(|line| line.strip_prefix("bisect_steps="));
            steps.and_then(|steps| steps.parse().ok()).unwrap_or(0)
        } else {
            0
        };
        Ok(Some(Search {
            trying: one("HEAD")?,
            steps_left: left,
            found: found.map(one).transpose()?,
            stuck: log.lines().any(|line| line.starts_with("# only skipped commits left")),
        }))
    }

    /// Commits that no branch contains any more, but that Git still has. Newest first.
    pub fn lost_work(&self) -> Result<Vec<Commit>> {
        let known: Vec<String> =
            self.asides()?.into_iter().map(|aside| format!("^{}", aside.id)).collect();
        let mut args = vec!["--max-count=500", "--reflog", "--glob=refs/branchboard/recovery"];
        args.extend(["--not", "--branches", "--remotes", "--tags", "HEAD", "--not"]);
        args.extend(known.iter().take(200).map(String::as_str));
        let commits = self.log(&args)?;
        // Bringing back the newest of a row brings back the rest.
        let older: HashSet<String> =
            commits.iter().flat_map(|commit| commit.parents.iter().cloned()).collect();
        Ok(commits.into_iter().filter(|commit| !older.contains(&commit.id)).take(100).collect())
    }

    /// Who last changed each line of a file, as it is in the folder now.
    pub fn origins(&self, path: &str) -> Result<Vec<Origin>> {
        let text = self
            .ask(&["--literal-pathspecs", "blame", "--porcelain", "--no-textconv", "--", path])
            .map_err(|error| match error.kind {
                ErrorKind::GitFailed => {
                    Error::new(ErrorKind::InvalidInput, "This file has not been committed yet.")
                        .with_detail(error.detail.as_deref().unwrap_or_default())
                }
                _ => error,
            })?;
        let mut known = std::collections::HashMap::<&str, (String, i64, String)>::new();
        let mut origins: Vec<Origin> = Vec::new();
        let (mut commit, mut line) = ("", 0);
        let mut at_start = true;
        for row in text.lines() {
            if at_start {
                let mut fields = row.split(' ');
                commit = fields.next().unwrap_or_default();
                line = fields.nth(1).and_then(|number| number.parse().ok()).unwrap_or(0);
                at_start = false;
            } else if let Some(content) = row.strip_prefix('\t') {
                at_start = true;
                let id = commit.bytes().any(|byte| byte != b'0').then(|| commit.to_owned());
                match origins.last_mut() {
                    Some(last) if last.commit == id => last.lines.push(content.into()),
                    _ => {
                        let (author, time, message) =
                            known.get(commit).cloned().unwrap_or_default();
                        origins.push(Origin {
                            commit: id,
                            author,
                            time,
                            message,
                            first_line: line,
                            lines: vec![content.into()],
                        });
                    }
                }
            } else if let Some((key, value)) = row.split_once(' ') {
                let details = known.entry(commit).or_default();
                match key {
                    "author" => details.0 = value.into(),
                    "committer-time" => details.1 = value.parse().unwrap_or(0),
                    "summary" => details.2 = value.into(),
                    _ => {}
                }
            }
        }
        Ok(origins)
    }

    /// Commits that changed one file, newest first, also under its earlier names.
    pub fn file_history(&self, path: &str) -> Result<Vec<Commit>> {
        if self.resolve_commit("HEAD")?.is_none() {
            return Ok(vec![]);
        }
        self.log_of(&["--max-count=100", "--follow", "HEAD"], Some(path))
    }

    pub fn version_marks(&self) -> Result<Vec<VersionMark>> {
        let format = "--format=%(refname:lstrip=2)%00%(objectname)%00%(*objectname)%00\
                      %(creatordate:unix)%00%(contents:subject)%00";
        let args = ["for-each-ref", "--sort=-creatordate", "--count=200", format, "refs/tags"];
        let text = self.ask(&args)?;
        Ok(records(&text)
            .map(|[name, object, commit, time, message]| VersionMark {
                name: name.trim_start_matches('\n').into(),
                commit: if commit.is_empty() { object } else { commit }.into(),
                time: time.parse().unwrap_or(0),
                message: message.into(),
            })
            .collect())
    }
}
