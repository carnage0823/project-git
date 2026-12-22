use super::{Plan, Preview, Step, Undo, invalid};
use crate::{Head, Repository, Result};

pub(super) fn plan_create(
    repository: &Repository,
    name: &str,
    start_at: Option<&str>,
) -> Result<Plan> {
    check_name(repository, name)?;
    if repository.resolve_commit(&full_name(name))?.is_some() {
        return Err(invalid(format!("There is already a branch called “{name}”.")));
    }

    let start = match start_at {
        Some(start) => start.to_owned(),
        None => match repository.head()? {
            Head::Branch { name } => name,
            Head::Detached { .. } => "HEAD".to_owned(),
            Head::NoCommitsYet { .. } => {
                return Err(invalid(
                    "This project has no saved changes yet. Commit something first, then create a branch.",
                ));
            }
        },
    };
    // A branch wins over a tag of the same name, matching what the person sees listed.
    let commit = match repository.resolve_commit(&full_name(&start))? {
        Some(commit) => commit,
        None => repository
            .resolve_commit(&start)?
            .ok_or_else(|| invalid(format!("“{start}” could not be found in this project.")))?,
    };
    let origin = if start == "HEAD" {
        format!("the commit that is open now ({})", short(&commit))
    } else {
        format!("“{start}” ({})", short(&commit))
    };

    Ok(Plan {
        preview: Preview {
            title: format!("Create the branch “{name}”"),
            what_happens: vec![
                format!("A new branch called “{name}” will start from {origin}."),
                "You will stay on the branch you are on now.".to_owned(),
                "Your files will not change.".to_owned(),
            ],
            cautions: vec![],
            can_undo: true,
            ..Preview::default()
        },
        steps: vec![Step::git(&["branch", "--no-track", name, &commit])],
        changes_files: false,
        done: format!("Created the branch “{name}”."),
        undo: Some(Undo::CreateBranch { name: name.to_owned(), commit }),
    }
    .ready())
}

pub(super) fn plan_undo_create(repository: &Repository, name: &str, commit: &str) -> Result<Plan> {
    match repository.resolve_commit(&full_name(name))? {
        None => return Err(invalid(format!("The branch “{name}” is already gone."))),
        Some(current) if current != commit => {
            return Err(invalid(format!(
                "“{name}” has changed since it was created, so removing it could lose work."
            )));
        }
        Some(_) => {}
    }
    let open_in = open_in(repository, name)?;
    if !open_in.is_empty() {
        return Err(invalid(format!(
            "“{name}” is open in a working folder. Switch that folder to another branch first."
        ))
        .with_detail(&open_in));
    }

    Ok(Plan {
        preview: Preview {
            title: format!("Remove the new branch “{name}”"),
            what_happens: vec![
                format!("The branch “{name}” will be removed. Nothing has been added to it."),
                "Your files will not change.".to_owned(),
            ],
            cautions: vec![],
            can_undo: false,
            ..Preview::default()
        },
        steps: vec![Step::git(&["branch", "-D", name])],
        changes_files: false,
        done: format!("Removed the branch “{name}”."),
        undo: None,
    }
    .ready())
}

pub(super) fn plan_switch(repository: &Repository, name: &str) -> Result<Plan> {
    check_name(repository, name)?;
    let commit = repository
        .resolve_commit(&full_name(name))?
        .ok_or_else(|| invalid(format!("There is no branch called “{name}” on this computer.")))?;
    let head = repository.head()?;
    if head == (Head::Branch { name: name.to_owned() }) {
        return Err(invalid(format!("You are already on “{name}”.")));
    }
    if repository.unfinished()?.is_some() {
        return Err(invalid(
            "Something is half finished in this project, such as combining branches. Finish or cancel it first.",
        ));
    }
    let open_in = open_in(repository, name)?;
    if !open_in.is_empty() {
        return Err(invalid(format!(
            "“{name}” is already open in another working folder. Look at it there instead."
        ))
        .with_detail(&open_in));
    }
    if repository.changes()?.iter().any(|change| change.tracked) {
        return Err(invalid(
            "You have changes that aren't committed yet. Commit them or set them aside before switching, so nothing gets mixed up.",
        ));
    }
    let undo = match head {
        Head::Branch { name } => Some(Undo::SwitchBranch { previous: name }),
        Head::NoCommitsYet { .. } => None,
        Head::Detached { commit } => {
            leaves_nothing_behind(repository, &commit)?;
            None
        }
    };

    Ok(Plan {
        preview: Preview {
            title: format!("Switch to “{name}”"),
            what_happens: vec![
                format!(
                    "The files in this folder will change to match “{name}” ({}).",
                    short(&commit)
                ),
                "New files that Git isn't tracking stay where they are.".to_owned(),
            ],
            cautions: vec![
                "If an AI tool or another app is working in this folder, let it finish first."
                    .to_owned(),
            ],
            can_undo: undo.is_some(),
            ..Preview::default()
        },
        // Without the last option, Git may replace ignored files without asking.
        steps: vec![Step::git(&["switch", "--no-guess", "--no-overwrite-ignore", name])],
        changes_files: true,
        done: format!("You are now on “{name}”."),
        undo,
    }
    .ready())
}

pub(super) fn plan_delete(repository: &Repository, name: &str) -> Result<Plan> {
    check_name(repository, name)?;
    let commit = repository
        .resolve_commit(&full_name(name))?
        .ok_or_else(|| invalid(format!("There is no branch called “{name}” on this computer.")))?;
    let open_in = open_in(repository, name)?;
    if !open_in.is_empty() {
        return Err(invalid(format!(
            "“{name}” is open in a working folder. Switch that folder to another branch first."
        ))
        .with_detail(&open_in));
    }
    let except = format!("--exclude={name}");
    let args =
        ["rev-list", "--count", &commit, "--not", &except, "--branches", "--remotes", "--tags"];
    let only_here = repository.ask(&args)?;
    let mut cautions = Vec::new();
    if only_here != "0" {
        cautions.push(format!(
            "Commits that exist nowhere else: {only_here}. You can undo this under Safety, but Git clears unused commits after some weeks."
        ));
    }
    Ok(Plan {
        preview: Preview {
            title: format!("Delete the branch “{name}”"),
            what_happens: vec![
                format!("The branch “{name}” is removed from this computer."),
                "Your files and any online copy stay as they are.".into(),
            ],
            cautions,
            can_undo: true,
            ..Preview::default()
        },
        done: format!("Deleted the branch “{name}”."),
        undo: Some(Undo::DeleteBranch { name: name.into(), commit }),
        steps: vec![Step::git(&["branch", "-D", name])],
        changes_files: false,
    }
    .ready())
}

pub(super) fn plan_rename(repository: &Repository, name: &str, to: &str) -> Result<Plan> {
    check_name(repository, name)?;
    check_name(repository, to)?;
    if repository.resolve_commit(&full_name(name))?.is_none() {
        return Err(invalid(format!("There is no branch called “{name}” on this computer.")));
    }
    if repository.resolve_commit(&full_name(to))?.is_some() {
        return Err(invalid(format!("There is already a branch called “{to}”.")));
    }
    Ok(Plan {
        preview: Preview {
            title: format!("Rename “{name}” to “{to}”"),
            what_happens: vec![
                "Its commits and your files stay as they are.".into(),
                "An online copy keeps its old name, and stays linked.".into(),
            ],
            can_undo: true,
            ..Preview::default()
        },
        done: format!("Renamed “{name}” to “{to}”."),
        undo: Some(Undo::RenameBranch { from: name.into(), to: to.into() }),
        steps: vec![Step::git(&["branch", "-m", name, to])],
        changes_files: false,
    }
    .ready())
}

/// Refuses to leave commits that no branch would lead to.
pub(super) fn leaves_nothing_behind(repository: &Repository, commit: &str) -> Result<()> {
    let args = ["rev-list", "--count", commit, "--not", "--branches", "--remotes", "--tags"];
    if repository.ask(&args)? != "0" {
        return Err(invalid(
            "There are commits here that aren't on any branch and would be hard to find again. Create a branch first to keep them.",
        ));
    }
    Ok(())
}

/// The working folder that has a branch open, or an empty text.
pub(super) fn open_in(repository: &Repository, name: &str) -> Result<String> {
    repository.ask(&["for-each-ref", "--format=%(worktreepath)", &full_name(name)])
}

pub(super) fn check_name(repository: &Repository, name: &str) -> Result<()> {
    if name.trim().is_empty() {
        return Err(invalid("Give the branch a name."));
    }
    // Git accepts these two in places, but they would be read as something else.
    let misleading = name.starts_with('-') || name == "HEAD";
    let accepted = !misleading
        && repository
            .git
            .run(&repository.folder, &["check-ref-format", &full_name(name)])?
            .status
            .success();
    if accepted {
        Ok(())
    } else {
        Err(invalid(format!(
            "“{name}” can't be used as a branch name. Use letters, numbers, dashes and slashes, without spaces."
        )))
    }
}

pub(super) fn full_name(branch: &str) -> String {
    format!("refs/heads/{branch}")
}

pub(super) fn short(commit: &str) -> &str {
    &commit[..commit.len().min(7)]
}
