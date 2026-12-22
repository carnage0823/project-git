use super::sync::clean;
use super::{Plan, Preview, Step, Undo, invalid, owned};
use crate::overview::ChangeKind;
use crate::{Repository, Result};

pub(super) fn plan_set_aside(repository: &Repository, name: &str) -> Result<Plan> {
    let changes = repository.changes()?;
    if changes.is_empty() {
        return Err(invalid("There are no changes to set aside."));
    }
    if repository.unfinished()?.is_some()
        || changes.iter().any(|change| change.kind == ChangeKind::Conflicted)
    {
        return Err(invalid(
            "Something is half finished in this project. Finish or cancel it first.",
        ));
    }
    if repository.resolve_commit("HEAD")?.is_none() {
        return Err(invalid("This project has no commits yet. Commit something first."));
    }
    let name = name.trim();
    let message = format!("--message={}", if name.is_empty() { "Set aside" } else { name });
    Ok(Plan {
        preview: Preview {
            title: format!("Set aside {} changed files", changes.len()),
            what_happens: vec![
                "Your changes are put away, and the files go back to the last commit.".into(),
                "You can bring them back at any time, on this branch or another.".into(),
            ],
            cautions: vec![],
            can_undo: true,
            git_commands: vec![],
        },
        done: "Set your changes aside.".into(),
        undo: Some(Undo::SetAside { id: String::new() }),
        steps: vec![Step::git(&["stash", "push", "--include-untracked", "--quiet", &message])],
        changes_files: true,
    }
    .ready())
}

pub(super) fn plan_bring_back(repository: &Repository, id: &str) -> Result<Plan> {
    clean(repository)?;
    let asides = repository.asides()?;
    let position = asides
        .iter()
        .position(|aside| aside.id == id)
        .ok_or_else(|| invalid("Those changes have already been brought back or removed."))?;
    Ok(Plan {
        preview: Preview {
            title: format!("Bring back “{}”", asides[position].name),
            what_happens: vec!["The changes you set aside return to your files.".into()],
            cautions: vec![
                "If the same places have changed since, you will choose what to keep, and the set-aside copy is kept too."
                    .into(),
            ],
            can_undo: false,
            git_commands: vec![],
        },
        done: "Brought your changes back.".into(),
        undo: None,
        steps: vec![Step::MayClash(owned(&[
            "stash",
            "pop",
            "--quiet",
            &format!("stash@{{{position}}}"),
        ]))],
        changes_files: true,
    }
    .ready())
}
