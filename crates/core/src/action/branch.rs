use super::{Plan, Preview, Undo};
use crate::{Error, ErrorKind, Head, Repository, Result};

pub(super) fn plan_create(
    repository: &Repository,
    name: &str,
    start_at: Option<&str>,
) -> Result<Plan> {
    check_name(repository, name)?;
    if repository.resolve_commit(&full_name(name))?.is_some() {
        return Err(invalid(format!(
            "There is already a branch called “{name}”."
        )));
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
            git_arguments: arguments(&["branch", "--no-track", name, &commit]),
        },
        done: format!("Created the branch “{name}”."),
        undo: Some(Undo::CreateBranch {
            name: name.to_owned(),
            commit,
        }),
    })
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
    let open_in = repository.git.read(
        &repository.folder,
        &["for-each-ref", "--format=%(worktreepath)", &full_name(name)],
    )?;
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
            git_arguments: arguments(&["branch", "-D", name]),
        },
        done: format!("Removed the branch “{name}”."),
        undo: None,
    })
}

fn check_name(repository: &Repository, name: &str) -> Result<()> {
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

fn full_name(branch: &str) -> String {
    format!("refs/heads/{branch}")
}

fn short(commit: &str) -> &str {
    &commit[..commit.len().min(7)]
}

fn arguments(list: &[&str]) -> Vec<String> {
    list.iter().map(|&argument| argument.to_owned()).collect()
}

fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::InvalidInput, message)
}
