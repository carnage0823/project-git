//! Chooses the least that is needed to answer a question about a project.

use std::fmt::Write;

use branchboard_core::check::redact_secrets;
use branchboard_core::diff::{DiffSource, FileDiff};
use branchboard_core::files::FilePreview;
use branchboard_core::overview::{ChangeKind, FileChange, Overview};
use branchboard_core::snapshot::is_private;
use branchboard_core::{Repository, Result};
use serde::{Deserialize, Serialize};

const MAX_PART: usize = 20_000;
const MAX_ALL: usize = 120_000;
const MAX_LISTED: usize = 50;

/// What a question is about.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum About {
    /// Only names and messages: no file contents.
    Project,
    /// Uncommitted changes in these files.
    Changes {
        paths: Vec<String>,
    },
    Commit {
        id: String,
    },
    Clash {
        path: String,
    },
    Files {
        paths: Vec<String>,
    },
    /// How a branch differs from the open one.
    Branch {
        name: String,
    },
}

/// One piece of what will be sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub name: String,
    pub text: String,
    /// How many likely secrets were replaced.
    pub hidden: usize,
    pub shortened: bool,
}

#[derive(Default)]
pub(crate) struct Context {
    pub parts: Vec<Part>,
    /// Files that were not included, because they usually hold secrets or there was no room.
    pub left_out: Vec<String>,
}

pub(crate) fn gather(repository: &Repository, about: &About) -> Result<Context> {
    let mut context = Context::default();
    context.add("Project summary", &summary(&repository.overview()?));
    match about {
        About::Project => {}
        About::Changes { paths } => {
            let changes = repository.changes()?;
            let chosen = changes.iter().filter(|change| paths.contains(&change.path));
            context.add_changes(repository, &DiffSource::Uncommitted, chosen)?;
        }
        About::Commit { id } => {
            let details = repository.commit_details(id)?;
            context.add("Commit message", &details.message);
            let source = DiffSource::Commit { id: id.clone() };
            context.add_changes(repository, &source, &details.changes)?;
        }
        About::Clash { path } => {
            if !context.refuses(path)
                && let Some(text) = repository.read_clash(path)?.current
            {
                context.add(path, &text);
            }
        }
        About::Files { paths } => {
            for path in paths {
                if context.refuses(path) {
                    continue;
                }
                match repository.preview_file(path)? {
                    FilePreview::Text { text } => context.add(path, &text),
                    _ => context.left_out.push(path.clone()),
                }
            }
        }
        About::Branch { name } => {
            let comparison = repository.compare("HEAD", name)?;
            let theirs = &comparison.theirs;
            let messages: Vec<_> =
                theirs.commits.iter().map(|commit| first_line(&commit.message)).collect();
            context.add("Commits only on that branch", &messages.join("\n"));
            if let Some(base) = comparison.base {
                let source = DiffSource::Between { old: base, new: theirs.commit.clone() };
                context.add_changes(repository, &source, &theirs.changes)?;
            }
        }
    }
    Ok(context)
}

impl Context {
    fn add(&mut self, name: &str, text: &str) {
        let used: usize = self.parts.iter().map(|part| part.text.len()).sum();
        let room = MAX_PART.min(MAX_ALL.saturating_sub(used));
        if room == 0 {
            self.left_out.push(name.into());
            return;
        }
        // Hide secrets before shortening, or a key could be cut in half and not recognised.
        let (text, hidden) = redact_secrets(text);
        let short = &text[..text.floor_char_boundary(room)];
        self.parts.push(Part {
            name: name.into(),
            shortened: short.len() < text.len(),
            text: short.into(),
            hidden,
        });
    }

    fn add_changes<'a>(
        &mut self,
        repository: &Repository,
        source: &DiffSource,
        changes: impl IntoIterator<Item = &'a FileChange>,
    ) -> Result<()> {
        for change in changes {
            let private_before = change.previous_path.as_deref().is_some_and(is_private);
            if private_before || self.refuses(&change.path) {
                if private_before {
                    self.left_out.push(change.path.clone());
                }
                continue;
            }
            match repository.file_diff(source, change)? {
                FileDiff::Text { parts, .. } => {
                    let mut text = format!("({})\n", kind(change.kind));
                    for line in parts.iter().flat_map(|part| &part.lines) {
                        let mark = match (line.old, line.new) {
                            (None, _) => '+',
                            (_, None) => '-',
                            _ => ' ',
                        };
                        let _ = writeln!(text, "{mark}{}", line.text);
                    }
                    self.add(&change.path, &text);
                }
                FileDiff::Binary => self.left_out.push(change.path.clone()),
            }
        }
        Ok(())
    }

    fn refuses(&mut self, path: &str) -> bool {
        let private = is_private(path);
        if private {
            self.left_out.push(path.into());
        }
        private
    }
}

/// Names and messages only. Leaves out who wrote what and where the project is on this
/// computer, because those can contain people's names.
fn summary(project: &Overview) -> String {
    let mut text = format!("Open branch: {}\nUpload state: {:?}\n", project.head, project.upload);
    if let Some(unfinished) = project.unfinished {
        let _ = writeln!(text, "Half finished: {unfinished:?}");
    }
    let mut list = |title: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            let more = lines.len().saturating_sub(MAX_LISTED);
            let _ = writeln!(text, "\n{title}:");
            for line in lines.iter().take(MAX_LISTED) {
                let _ = writeln!(text, "- {line}");
            }
            if more > 0 {
                let _ = writeln!(text, "- and {more} more");
            }
        }
    };
    let changes = project.changes.iter();
    list(
        "Uncommitted files",
        changes.map(|change| format!("{} ({})", change.path, kind(change.kind))).collect(),
    );
    let commits = project.commits.iter();
    list("Recent commits", commits.map(|commit| first_line(&commit.message).into()).collect());
    let branches = project.branches.iter().filter(|branch| !branch.online);
    list(
        "Branches on this computer",
        branches
            .map(|branch| {
                let open = if branch.open_in.is_some() { ", open in a working folder" } else { "" };
                format!("{}: {}{open}", branch.name, first_line(&branch.message))
            })
            .collect(),
    );
    text
}

fn kind(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::New => "new",
        ChangeKind::Edited => "edited",
        ChangeKind::Deleted => "deleted",
        ChangeKind::Renamed => "renamed",
        ChangeKind::Conflicted => "changed on both sides",
    }
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or_default()
}
