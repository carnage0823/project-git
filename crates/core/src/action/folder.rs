//! Working folders, so that several people or agents can work side by side.

use std::path::Path;

use super::branch::check_name;
use super::{Plan, Preview, Step, Undo, invalid};
use crate::{Repository, Result};

/// Opens a branch in a folder of its own, beside the project.
pub(super) fn plan_add(repository: &Repository, branch: &str, create: bool) -> Result<Plan> {
    check_name(repository, branch)?;
    let commit = repository.resolve_commit(&format!("refs/heads/{branch}"))?;
    match (&commit, create) {
        (Some(_), true) => {
            return Err(invalid(format!("There is already a branch called “{branch}”.")));
        }
        (None, false) => {
            return Err(invalid(format!("There is no branch called “{branch}”.")));
        }
        _ => {}
    }
    let folders = repository.working_folders()?;
    if folders.iter().any(|item| item.branch.as_deref() == Some(branch)) {
        return Err(invalid(format!("“{branch}” is already open in a working folder.")));
    }
    let main = folders.first().map_or(&repository.folder, |item| &item.folder);
    let name = main.file_name().unwrap_or_default().to_string_lossy();
    let folder = main.with_file_name(format!("{name}-{}", branch.replace(['/', '\\', ':'], "-")));
    if folder.symlink_metadata().is_ok() {
        return Err(invalid("The folder for it already exists. Use another branch name.")
            .with_detail(&folder.display().to_string()));
    }
    let start = repository.commit("HEAD")?;
    let path = text(&folder)?;
    let mut arguments = vec!["worktree", "add", "--quiet"];
    if create {
        arguments.extend(["--no-track", "-b", branch, path, &start]);
    } else {
        arguments.extend([path, branch]);
    }
    Ok(Plan {
        preview: Preview {
            title: format!("Open “{branch}” in its own folder"),
            what_happens: vec![
                format!("A new folder is made: {path}."),
                if create {
                    format!("“{branch}” is a new branch that starts from what is committed here.")
                } else {
                    "It holds the files of that branch.".into()
                },
                "This folder stays as it is. Both share the same history.".into(),
            ],
            cautions: vec![
                "Files that Git ignores, such as .env or installed packages, are not copied."
                    .into(),
            ],
            can_undo: true,
            ..Preview::default()
        },
        done: format!("Opened “{branch}” in its own folder."),
        undo: Some(Undo::AddFolder { folder: folder.clone() }),
        steps: vec![Step::git(&arguments)],
        changes_files: false,
    }
    .ready())
}

pub(super) fn plan_remove(repository: &Repository, folder: &Path) -> Result<Plan> {
    let folders = repository.working_folders()?;
    let position = folders
        .iter()
        .position(|item| item.folder == folder)
        .ok_or_else(|| invalid("That is not a working folder of this project."))?;
    let item = &folders[position];
    if position == 0 {
        return Err(invalid("This is the project's main folder, so it can't be removed."));
    }
    if item.current {
        return Err(invalid("Open another working folder first, then remove this one."));
    }
    if item.exists && item.changed_files != Some(0) {
        return Err(invalid(
            "There are changes in it that aren't committed. Commit, set aside or discard them first.",
        ));
    }
    let path = text(folder)?;
    let mut cautions = Vec::new();
    if item.exists {
        let place = Repository { folder: folder.into(), ..repository.clone() };
        if place.unfinished()?.is_some() {
            return Err(invalid("Something is half finished in that folder."));
        }
        if item.branch.is_none() {
            super::branch::leaves_nothing_behind(&place, &place.commit("HEAD")?)?;
        }
        let args = ["ls-files", "--others", "--ignored", "--exclude-standard", "--directory", "-z"];
        let ignored: Vec<String> =
            place.ask(&args)?.split_terminator('\0').map(Into::into).collect();
        if !ignored.is_empty() {
            cautions.push(format!(
                "Files that Git ignores are deleted with it, and can't be brought back: {}.",
                super::listed(&ignored)
            ));
        }
    }
    Ok(Plan {
        preview: Preview {
            title: "Remove a working folder".into(),
            what_happens: vec![
                format!("This folder is deleted: {path}."),
                match &item.branch {
                    Some(branch) => format!("The branch “{branch}” and its commits stay."),
                    None => "Its commits stay.".into(),
                },
            ],
            // Files that can't be brought back deserve a second look.
            danger: !cautions.is_empty(),
            cautions,
            ..Preview::default()
        },
        done: "Removed the working folder.".into(),
        undo: None,
        steps: vec![Step::git(&["worktree", "remove", path])],
        changes_files: false,
    }
    .ready())
}

fn text(folder: &Path) -> Result<&str> {
    folder.to_str().ok_or_else(|| invalid("The app can't use a folder with this name."))
}
