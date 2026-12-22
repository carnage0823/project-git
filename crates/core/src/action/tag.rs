//! Tags, shown to people as "version marks".

use super::commit::needs_identity;
use super::history::describe;
use super::{Plan, Preview, Step, Undo, invalid};
use crate::{Repository, Result};

pub(super) fn plan_create(
    repository: &Repository,
    name: &str,
    id: &str,
    message: &str,
) -> Result<Plan> {
    let full = full_name(repository, name)?;
    if repository.resolve_commit(&full)?.is_some() {
        return Err(invalid(format!("There is already a version mark called “{name}”.")));
    }
    let commit = describe(repository, &repository.commit(id)?)?;
    let text = format!("--message={}", message.trim());
    let mut arguments = vec!["tag"];
    if message.trim().is_empty() {
        arguments.push("--no-sign");
    } else {
        needs_identity(repository)?;
        arguments.extend(["--annotate", &text]);
    }
    arguments.extend([name, &commit.id]);
    Ok(Plan {
        preview: Preview {
            title: format!("Mark a version as “{name}”"),
            what_happens: vec![
                format!("“{name}” will always point to “{}”.", commit.message),
                "It stays on this computer until you upload it.".into(),
            ],
            can_undo: true,
            ..Preview::default()
        },
        done: format!("Marked “{name}”."),
        undo: Some(Undo::CreateTag { name: name.into() }),
        steps: vec![Step::git(&arguments)],
        changes_files: false,
    }
    .ready())
}

pub(super) fn plan_delete(repository: &Repository, name: &str) -> Result<Plan> {
    let (full, object) = existing(repository, name)?;
    Ok(Plan {
        preview: Preview {
            title: format!("Remove the version mark “{name}”"),
            what_happens: vec![
                "The commit it points to stays.".into(),
                "A copy that was uploaded stays online.".into(),
            ],
            can_undo: true,
            ..Preview::default()
        },
        done: format!("Removed “{name}”."),
        undo: Some(Undo::DeleteTag { name: name.into(), object: object.clone() }),
        steps: vec![Step::git(&["update-ref", "-d", &full, &object])],
        changes_files: false,
    }
    .ready())
}

pub(super) fn plan_undo_delete(repository: &Repository, name: &str, object: &str) -> Result<Plan> {
    let full = full_name(repository, name)?;
    if repository.resolve_commit(&full)?.is_some() {
        return Err(invalid(format!("There is a new version mark called “{name}”.")));
    }
    Ok(Plan {
        preview: Preview {
            title: format!("Bring back the version mark “{name}”"),
            what_happens: vec!["It points to the same commit as before.".into()],
            ..Preview::default()
        },
        done: format!("Brought back “{name}”."),
        undo: None,
        steps: vec![Step::git(&["update-ref", &full, object])],
        changes_files: false,
    }
    .ready())
}

/// The full name, and the ID of the tag itself.
pub(super) fn existing(repository: &Repository, name: &str) -> Result<(String, String)> {
    let full = full_name(repository, name)?;
    let object = repository.ask(&["for-each-ref", "--format=%(objectname)", &full])?;
    if object.is_empty() || object.contains('\n') {
        return Err(invalid(format!("There is no version mark called “{name}”.")));
    }
    Ok((full, object))
}

fn full_name(repository: &Repository, name: &str) -> Result<String> {
    let full = format!("refs/tags/{name}");
    let output = repository.git.run(&repository.folder, &["check-ref-format", &full])?;
    if name.is_empty() || name.starts_with('-') || !output.status.success() {
        return Err(invalid(format!(
            "“{name}” can't be used as a name. Use letters, numbers, dots and dashes, such as v1.0."
        )));
    }
    Ok(full)
}
