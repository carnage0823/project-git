use serde::Deserialize;

use super::{Plan, Preview, Step, Undo, invalid};
use crate::check::has_clash_marks;
use crate::text_file::TextFile;
use crate::{Repository, Result};

/// What to keep in a file that both sides changed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Keep {
    Ours,
    Theirs,
    Text { text: String },
}

pub(super) fn plan_resolve(repository: &Repository, path: &str, keep: &Keep) -> Result<Plan> {
    let clash = repository.read_clash(path)?;
    let paths = [path.to_owned()];
    let whole = |side: &str, name: &str, exists: bool| {
        if exists {
            let steps = vec![
                Step::with_paths(&["checkout", side], &paths),
                Step::with_paths(&["add"], &paths),
            ];
            (format!("“{path}” becomes the version from {name}."), steps)
        } else {
            // `rm` also works on a file that clashes, and removes it from the folder.
            (
                format!("“{path}” is deleted, as in {name}."),
                vec![Step::with_paths(&["rm", "--quiet"], &paths)],
            )
        }
    };
    let (what, steps) = match keep {
        Keep::Ours => whole("--ours", &clash.ours_name, clash.ours.is_some()),
        Keep::Theirs => whole("--theirs", &clash.theirs_name, clash.theirs.is_some()),
        Keep::Text { .. } if clash.binary => {
            return Err(invalid("This isn't a text file. Choose one of the two versions."));
        }
        Keep::Text { text } if has_clash_marks(text) => {
            return Err(invalid("Some places still need a decision."));
        }
        Keep::Text { text } => (
            format!("“{path}” becomes the text you put together."),
            vec![
                Step::Write { file: TextFile::Project(path.into()), text: Some(text.clone()) },
                Step::with_paths(&["add"], &paths),
            ],
        ),
    };
    Ok(Plan {
        preview: Preview {
            title: format!("Save your decision for “{path}”"),
            what_happens: vec![
                what,
                "The other files that clash still wait for a decision.".into(),
            ],
            cautions: vec![],
            can_undo: true,
            git_commands: vec![],
        },
        done: format!("Saved your decision for “{path}”."),
        undo: Some(Undo::Resolve { path: path.into() }),
        steps,
        changes_files: true,
    }
    .ready())
}

pub(super) fn plan_undo_resolve(repository: &Repository, path: &str) -> Result<Plan> {
    if repository.unfinished()?.is_none() {
        return Err(invalid("This has been finished since, so the decision can't be reopened."));
    }
    Ok(Plan {
        preview: Preview {
            title: format!("Decide again for “{path}”"),
            what_happens: vec![format!("“{path}” goes back to showing both versions.")],
            cautions: vec!["Edits you made to it since are replaced.".into()],
            can_undo: false,
            git_commands: vec![],
        },
        done: format!("“{path}” needs a decision again."),
        undo: None,
        steps: vec![Step::Git {
            arguments: super::owned(&["--literal-pathspecs", "checkout", "--merge", "--", path]),
            input: None,
        }],
        changes_files: true,
    }
    .ready())
}
