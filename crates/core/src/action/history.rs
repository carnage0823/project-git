//! Guided ways to change what is already committed.
//!
//! Whatever stops being part of a branch is kept under a private name first, so that it
//! can be found again under "Recover lost work".

use super::branch::{leaves_nothing_behind, short};
use super::commit::{needs_identity, still_there};
use super::files::chosen;
use super::sync::{clean, commits};
use super::{Plan, Preview, Step, Undo, invalid, listed, owned};
use crate::diff::Combining;
use crate::overview::{ChangeKind, Commit};
use crate::{Head, Repository, Result};

pub(super) const RECOVERY: &str = "refs/branchboard/recovery/";

/// Keeps a commit from being cleaned up, even when no branch contains it.
pub(super) fn keep(commit: &str) -> Step {
    Step::git(&["update-ref", &format!("{RECOVERY}{commit}"), commit])
}

pub(super) fn plan_reverse(repository: &Repository, id: &str) -> Result<Plan> {
    let (name, before) = ready(repository)?;
    let commit = single(repository, id)?;
    if !repository.includes(&before, &commit.id)? {
        return Err(invalid(format!("This commit isn't part of “{name}”.")));
    }
    if let Some(parent) = commit.parents.first() {
        nothing_in_the_way(repository, &commit.id, parent)?;
    }
    Ok(Plan {
        preview: Preview {
            title: format!("Reverse “{}”", commit.message),
            what_happens: vec![
                "A new commit takes back what this one changed.".into(),
                "The history stays complete, so this is safe even after uploading.".into(),
            ],
            cautions: vec![CLASH.into()],
            can_undo: true,
            ..Preview::default()
        },
        done: format!("Reversed “{}”.", commit.message),
        undo: Some(Undo::Rewind { before, after: String::new() }),
        steps: vec![Step::MayClash(owned(&["revert", "--no-edit", &commit.id]))],
        changes_files: true,
    }
    .ready())
}

const CLASH: &str =
    "If the same places have changed since, you will choose what to keep, and can cancel.";

pub(super) fn plan_copy(repository: &Repository, id: &str) -> Result<Plan> {
    let (name, before) = ready(repository)?;
    let commit = single(repository, id)?;
    if repository.includes(&before, &commit.id)? {
        return Err(invalid(format!("This commit is already part of “{name}”.")));
    }
    if let Some(parent) = commit.parents.first() {
        nothing_in_the_way(repository, parent, &commit.id)?;
    }
    Ok(Plan {
        preview: Preview {
            title: format!("Copy “{}” to “{name}”", commit.message),
            what_happens: vec![
                format!("What this commit changed is added to “{name}” as a new commit."),
                "The original stays where it is.".into(),
            ],
            cautions: vec![CLASH.into()],
            can_undo: true,
            ..Preview::default()
        },
        done: format!("Copied “{}”.", commit.message),
        undo: Some(Undo::Rewind { before, after: String::new() }),
        steps: vec![Step::MayClash(owned(&["cherry-pick", &commit.id]))],
        changes_files: true,
    }
    .ready())
}

pub(super) fn plan_change_message(repository: &Repository, message: &str) -> Result<Plan> {
    let message = message.trim();
    if message.is_empty() {
        return Err(invalid("Describe the commit first."));
    }
    let before = repository.commit("HEAD")?;
    still_there(repository, &before)?;
    needs_identity(repository)?;
    let old = describe(repository, &before)?;
    Ok(Plan {
        preview: Preview {
            title: "Change the message of the last commit".into(),
            what_happens: vec![
                format!("“{}” becomes “{}”.", old.message, message.lines().next().unwrap_or("")),
                "Your files will not change.".into(),
            ],
            can_undo: true,
            ..Preview::default()
        },
        done: "Changed the message.".into(),
        undo: Some(Undo::Commit { before: Some(before.clone()), after: String::new() }),
        steps: vec![
            keep(&before),
            Step::git(&[
                "commit",
                "--amend",
                "--only",
                "--quiet",
                "--cleanup=whitespace",
                &format!("--message={message}"),
            ]),
        ],
        changes_files: false,
    }
    .ready())
}

pub(super) fn plan_add_to_last(repository: &Repository, paths: &[String]) -> Result<Plan> {
    let before = repository.commit("HEAD")?;
    still_there(repository, &before)?;
    needs_identity(repository)?;
    let last = single(repository, &before)?;
    let changes = chosen(repository, paths)?;
    if changes.iter().any(|change| change.kind == ChangeKind::Conflicted) {
        return Err(invalid("Decide what to keep in the files that clash first."));
    }
    let names: Vec<String> = changes.iter().map(|change| change.path.clone()).collect();
    let text: Vec<&str> = names.iter().map(String::as_str).collect();
    let new: Vec<String> =
        changes.iter().filter(|change| !change.tracked).map(|change| change.path.clone()).collect();
    let mut all = names.clone();
    all.extend(changes.iter().filter_map(|change| change.previous_path.clone()));
    let mut steps = vec![keep(&before)];
    if !new.is_empty() {
        steps.push(Step::with_paths(&["add"], &new));
    }
    steps.push(Step::with_paths(&["commit", "--amend", "--no-edit", "--quiet", "--only"], &all));
    Ok(Plan {
        preview: Preview {
            title: format!("Add to the last commit, “{}”", last.message),
            what_happens: vec![
                format!("These become part of that commit: {}.", listed(&names)),
                "Its message stays the same.".into(),
            ],
            cautions: repository.worries_about_files(&text),
            can_undo: true,
            ..Preview::default()
        },
        done: "Added to the last commit.".into(),
        undo: Some(Undo::Commit { before: Some(before), after: String::new() }),
        steps,
        changes_files: false,
    }
    .ready())
}

/// Turns the newest commits, from `first` on, into one.
pub(super) fn plan_join(repository: &Repository, first: &str, message: &str) -> Result<Plan> {
    let message = message.trim();
    if message.is_empty() {
        return Err(invalid("Describe the joined commit first."));
    }
    let before = repository.commit("HEAD")?;
    still_there(repository, &before)?;
    needs_identity(repository)?;
    let first = single(repository, first)?;
    if first.id == before || !repository.includes(&before, &first.id)? {
        return Err(invalid("Choose at least two commits, up to the newest one."));
    }
    let base = first.parents.first().cloned();
    let range = [Some(before.clone()), base.as_ref().map(|base| format!("^{base}"))];
    let range: Vec<&str> = range.iter().flatten().map(String::as_str).collect();
    let count = |more: &[&str]| -> Result<String> {
        repository.ask(&[&["rev-list", "--count"], &range[..], more].concat())
    };
    if count(&["--merges"])? != "0" {
        return Err(invalid("Commits that combined two branches can't be joined."));
    }
    let all = count(&[])?;
    if count(&["--not", "--remotes"])? != all {
        return Err(invalid(
            "Some of these are already uploaded, so joining them would cause trouble for others.",
        ));
    }
    let joined = repository.log(&range)?;
    let names: Vec<String> = joined.into_iter().map(|commit| commit.message).collect();
    Ok(Plan {
        preview: Preview {
            title: format!("Join {} into one", commits(&all)),
            what_happens: vec![
                format!("These become one commit: {}.", listed(&names)),
                "Your files and uncommitted changes stay exactly as they are.".into(),
            ],
            can_undo: true,
            ..Preview::default()
        },
        done: format!("Joined {}.", commits(&all)),
        undo: Some(Undo::Rewind { before: before.clone(), after: String::new() }),
        steps: vec![keep(&before), Step::Join { head: before, base, message: message.into() }],
        changes_files: false,
    }
    .ready())
}

/// Lets this branch's own commits start from another branch's newest commit.
pub(super) fn plan_move_onto(repository: &Repository, other: &str) -> Result<Plan> {
    let (name, before) = ready(repository)?;
    let branches = repository.branches()?;
    let target = branches
        .iter()
        .find(|branch| branch.full_name == other)
        .ok_or_else(|| invalid("That branch no longer exists."))?;
    if repository.includes(&before, &target.commit)? {
        return Err(invalid(format!("“{name}” already builds on the newest “{}”.", target.name)));
    }
    let own = format!("^{}", target.commit);
    let count = |more: &[&str]| -> Result<String> {
        repository.ask(&[&["rev-list", "--count", &before, &own], more].concat())
    };
    let all = count(&[])?;
    if all == "0" {
        return Err(invalid(format!(
            "“{name}” has no commits of its own. Combine “{}” into it instead.",
            target.name
        )));
    }
    if count(&["--merges"])? != "0" {
        return Err(invalid(
            "This branch contains combined branches, which can't be moved. Combine instead.",
        ));
    }
    nothing_in_the_way(repository, &before, &target.commit)?;
    let mut cautions = Vec::new();
    if count(&["--not", "--remotes"])? != all {
        cautions.push(
            "Some of these commits are already uploaded. Afterwards the online copy no longer matches, and can only be replaced."
                .into(),
        );
    }
    if let Combining::Clashes { files } = repository.try_combining(&before, &target.commit)? {
        cautions.push(format!(
            "Both changed the same place in {}. You will choose what to keep, perhaps more than once, and can cancel at any time.",
            listed(&files)
        ));
    }
    Ok(Plan {
        preview: Preview {
            title: format!("Move “{name}” onto “{}”", target.name),
            what_happens: vec![
                format!(
                    "{} of “{name}” will be made again on top of the newest “{}”.",
                    commits(&all),
                    target.name
                ),
                "Your files will change to include what is new there.".into(),
            ],
            cautions,
            can_undo: true,
            ..Preview::default()
        },
        done: format!("“{name}” now builds on “{}”.", target.name),
        undo: Some(Undo::Rewind { before: before.clone(), after: String::new() }),
        steps: vec![
            keep(&before),
            Step::MayClash(owned(&[
                "-c",
                "core.editor=true",
                "rebase",
                "--no-autostash",
                "--no-update-refs",
                &target.commit,
            ])),
        ],
        changes_files: true,
    }
    .ready())
}

/// Makes the branch end at an earlier commit, dropping everything after it.
pub(super) fn plan_rewind(repository: &Repository, id: &str) -> Result<Plan> {
    let Head::Branch { name } = repository.head()? else {
        return Err(invalid("Open a branch first."));
    };
    not_halfway(repository)?;
    let before = repository.commit("HEAD")?;
    let target = describe(repository, &repository.commit(id)?)?;
    if target.id == before || !repository.includes(&before, &target.id)? {
        return Err(invalid(format!("Choose an earlier commit of “{name}”.")));
    }
    let changes = repository.changes()?;
    if let Some(change) = changes.iter().find(|change| !repository.is_kept(&change.path)) {
        return Err(invalid(format!(
            "“{}” has changes, but looks private or is very large, so the app keeps no copy of it. Commit or move it first.",
            change.path
        )));
    }
    nothing_in_the_way(repository, &before, &target.id)?;
    let own = format!("^{}", target.id);
    let all = repository.ask(&["rev-list", "--count", &before, &own])?;
    let private = repository.ask(&["rev-list", "--count", &before, &own, "--not", "--remotes"])?;
    let gone: Vec<String> = repository
        .log(&["--max-count=100", &before, &own])?
        .into_iter()
        .map(|commit| commit.message)
        .collect();
    let mut cautions = Vec::new();
    let edited: Vec<String> =
        changes.into_iter().filter(|change| change.tracked).map(|change| change.path).collect();
    if !edited.is_empty() {
        cautions.push(format!(
            "Changes that aren't committed are lost too, in {}. A copy is kept under Safety.",
            listed(&edited)
        ));
    }
    if private != all {
        cautions.push(
            "Some of these commits are already uploaded. The online copy keeps them, and no longer matches."
                .into(),
        );
    }
    Ok(Plan {
        preview: Preview {
            title: format!("Go back to “{}”", target.message),
            what_happens: vec![
                format!("“{name}” will end at this commit ({}).", short(&target.id)),
                format!("{} will no longer be part of it: {}.", commits(&all), listed(&gone)),
                "They stay under “Recover lost work”.".into(),
            ],
            cautions,
            can_undo: true,
            danger: true,
            ..Preview::default()
        },
        done: format!("Went back to “{}”.", target.message),
        undo: Some(Undo::Rewind { before: before.clone(), after: String::new() }),
        steps: vec![keep(&before), Step::git(&["reset", "--hard", "--quiet", &target.id])],
        changes_files: true,
    }
    .ready())
}

/// Shows an old version of the files, without any branch.
pub(super) fn plan_open_commit(repository: &Repository, id: &str) -> Result<Plan> {
    not_halfway(repository)?;
    clean(repository)?;
    let commit = describe(repository, &repository.commit(id)?)?;
    let undo = match repository.head()? {
        Head::Branch { name } => Some(Undo::SwitchBranch { previous: name }),
        Head::Detached { commit } => {
            leaves_nothing_behind(repository, &commit)?;
            None
        }
        Head::NoCommitsYet { .. } => None,
    };
    Ok(Plan {
        preview: Preview {
            title: format!("Look at the version “{}”", commit.message),
            what_happens: vec![
                format!(
                    "The files in this folder change to how they were ({}).",
                    short(&commit.id)
                ),
                "No branch is open meanwhile. Switch to a branch to return.".into(),
            ],
            cautions: vec!["To work from here, create a branch first.".into()],
            can_undo: undo.is_some(),
            ..Preview::default()
        },
        done: format!("You are looking at “{}”.", commit.message),
        undo,
        steps: vec![Step::git(&[
            "switch",
            "--detach",
            "--quiet",
            "--no-overwrite-ignore",
            &commit.id,
        ])],
        changes_files: true,
    }
    .ready())
}

pub(super) fn plan_undo_rewind(repository: &Repository, before: &str, after: &str) -> Result<Plan> {
    if repository.resolve_commit(before)?.is_none() {
        return Err(invalid("The earlier version is no longer kept."));
    }
    if repository.includes(before, after)? {
        // Nothing would be removed, so it doesn't matter whether it was uploaded.
        not_halfway(repository)?;
        if repository.commit("HEAD")? != after {
            return Err(invalid("There are newer commits, or another branch is open."));
        }
    } else {
        still_there(repository, after)?;
    }
    clean(repository)?;
    nothing_in_the_way(repository, after, before)?;
    Ok(Plan {
        preview: Preview {
            title: "Return to how the branch was before".into(),
            what_happens: vec!["This branch and your files go back to how they were.".into()],
            ..Preview::default()
        },
        done: "The branch is back to how it was.".into(),
        undo: None,
        steps: vec![keep(after), Step::git(&["reset", "--keep", "--quiet", before])],
        changes_files: true,
    }
    .ready())
}

/// The open branch and its newest commit, if a new commit can safely be made on it.
fn ready(repository: &Repository) -> Result<(String, String)> {
    let Head::Branch { name } = repository.head()? else {
        return Err(invalid("Open a branch with commits first."));
    };
    not_halfway(repository)?;
    clean(repository)?;
    needs_identity(repository)?;
    Ok((name, repository.commit("HEAD")?))
}

pub(super) fn not_halfway(repository: &Repository) -> Result<()> {
    match repository.unfinished()? {
        Some(_) => {
            Err(invalid("Something is half finished in this project. Finish or cancel it first."))
        }
        None => Ok(()),
    }
}

pub(super) fn describe(repository: &Repository, commit: &str) -> Result<Commit> {
    repository
        .log(&["--max-count=1", commit])?
        .pop()
        .ok_or_else(|| invalid("That commit could not be found."))
}

fn single(repository: &Repository, id: &str) -> Result<Commit> {
    let commit = describe(repository, &repository.commit(id)?)?;
    if commit.parents.len() > 1 {
        return Err(invalid("This commit combined two branches, so it can't be used here."));
    }
    Ok(commit)
}

/// Git replaces files that it ignores without asking, such as a `.env` that was once
/// committed. Refuses if going from one commit to the other would do that.
pub(super) fn nothing_in_the_way(repository: &Repository, from: &str, to: &str) -> Result<()> {
    let args = ["diff", "--name-only", "--no-renames", "--diff-filter=A", "-z", from, to, "--"];
    let appearing = repository.ask(&args)?;
    let there: Vec<&str> = appearing
        .split_terminator('\0')
        .filter(|path| repository.folder.join(path).symlink_metadata().is_ok())
        .collect();
    for path in there {
        let known = repository.ask(&["--literal-pathspecs", "ls-files", "-z", "--", path])?;
        if known.is_empty() {
            return Err(invalid(format!(
                "“{path}” isn't in Git now, and would be replaced by an older version. Move it somewhere else first."
            )));
        }
    }
    Ok(())
}
