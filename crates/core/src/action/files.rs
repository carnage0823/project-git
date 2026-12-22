use std::collections::BTreeSet;

use super::{Plan, Preview, Step, Undo, invalid, listed};
use crate::overview::{ChangeKind, FileChange};
use crate::{Repository, Result};

pub(super) fn plan_discard(repository: &Repository, paths: &[String]) -> Result<Plan> {
    let changes = chosen(repository, paths)?;
    if changes.iter().any(|change| change.kind == ChangeKind::Conflicted) {
        return Err(invalid(
            "Some of these files clash with another branch. Decide what to keep in them first.",
        ));
    }
    if let Some(change) = changes.iter().find(|change| !repository.is_kept(&change.path)) {
        return Err(invalid(format!(
            "“{}” looks private or is very large, so the app keeps no copy of it and won't throw its changes away.",
            change.path
        )));
    }

    let mut restore = Vec::new();
    let mut untrack = Vec::new();
    let mut delete = Vec::new();
    for change in &changes {
        match change.kind {
            ChangeKind::New | ChangeKind::Renamed => {
                if change.tracked {
                    untrack.push(change.path.clone());
                }
                delete.push(change.path.clone());
                restore.extend(change.previous_path.clone());
            }
            _ => restore.push(change.path.clone()),
        }
    }
    let mut what_happens = Vec::new();
    if !restore.is_empty() {
        what_happens.push(format!(
            "These go back to how they were in the last commit: {}.",
            listed(&restore)
        ));
    }
    if !delete.is_empty() {
        what_happens.push(format!("These new files will be deleted: {}.", listed(&delete)));
    }
    let mut steps = Vec::new();
    if !untrack.is_empty() {
        steps.push(Step::with_paths(&["rm", "--cached", "--force", "--quiet"], &untrack));
    }
    if !restore.is_empty() {
        steps.push(Step::with_paths(
            &["restore", "--source=HEAD", "--staged", "--worktree"],
            &restore,
        ));
    }
    if !delete.is_empty() {
        steps.push(Step::Delete(delete));
    }

    let mut touched: BTreeSet<String> = changes.iter().map(|change| change.path.clone()).collect();
    touched.extend(changes.iter().filter_map(|change| change.previous_path.clone()));
    Ok(Plan {
        preview: Preview {
            title: match changes.as_slice() {
                [only] => format!("Discard the changes in “{}”", only.path),
                many => format!("Discard the changes in {} files", many.len()),
            },
            what_happens,
            cautions: vec![
                "Changes that aren't committed will be removed from these files.".into(),
            ],
            can_undo: true,
            ..Preview::default()
        },
        done: "Discarded the changes.".into(),
        undo: Some(Undo::Files { paths: touched.into_iter().collect() }),
        steps,
        changes_files: true,
    }
    .ready())
}

/// Puts files back to how they were in a snapshot. Never deletes anything.
pub(super) fn plan_restore(
    repository: &Repository,
    snapshot: &str,
    paths: Option<&[String]>,
) -> Result<Plan> {
    let snapshot = repository
        .snapshots()?
        .into_iter()
        .find(|known| known.id == snapshot)
        .ok_or_else(|| invalid("That snapshot is no longer kept."))?;
    if repository.unfinished()?.is_some() {
        return Err(invalid(
            "Something is half finished in this project, such as combining branches. Finish or cancel it first.",
        ));
    }
    let details = repository.commit_details(&snapshot.id)?;
    let wanted = |path: &String| paths.is_none_or(|paths| paths.contains(path));
    let files: Vec<String> = details
        .changes
        .into_iter()
        .filter(|change| change.kind != ChangeKind::Deleted)
        .map(|change| change.path)
        .filter(wanted)
        .collect();
    if files.is_empty() {
        return Err(invalid("There are no files to bring back from that snapshot."));
    }
    if let Some(path) = files.iter().find(|path| !repository.is_kept(path)) {
        return Err(invalid(format!(
            "“{path}” looks private or is very large now, so the app won't replace it."
        )));
    }

    let mut cautions = vec!["What is in these files now will be replaced.".to_owned()];
    let branch = repository.head()?.to_string();
    if branch != snapshot.branch {
        cautions.push(format!(
            "The snapshot was made on “{}”, but you are on “{branch}” now.",
            snapshot.branch
        ));
    }
    Ok(Plan {
        preview: Preview {
            title: match files.as_slice() {
                [only] => format!("Bring back “{only}”"),
                many => format!("Bring back {} files", many.len()),
            },
            what_happens: vec![
                format!("These go back to how they were in the snapshot: {}.", listed(&files)),
                "Files that aren't in the snapshot stay as they are.".into(),
            ],
            cautions,
            can_undo: true,
            ..Preview::default()
        },
        done: "Brought back the earlier version.".into(),
        undo: Some(Undo::Files { paths: files.clone() }),
        steps: vec![Step::with_paths(
            &["restore", &format!("--source={}", snapshot.id), "--worktree"],
            &files,
        )],
        changes_files: true,
    }
    .ready())
}

/// Puts one file back to how it was in a commit.
pub(super) fn plan_restore_file(repository: &Repository, id: &str, path: &str) -> Result<Plan> {
    let commit = super::history::describe(repository, &repository.commit(id)?)?;
    super::history::not_halfway(repository)?;
    let args = ["--literal-pathspecs", "ls-tree", "--name-only", "-z", &commit.id, "--", path];
    if repository.ask(&args)?.trim_end_matches('\0') != path {
        return Err(invalid(format!("“{path}” was not in the project then.")));
    }
    if !repository.is_kept(path) {
        return Err(invalid(format!(
            "“{path}” looks private or is very large, so the app won't replace it."
        )));
    }
    let known = repository.ask(&["--literal-pathspecs", "ls-files", "-z", "--", path])?;
    let is_there = repository.folder.join(path).symlink_metadata().is_ok();
    let is_new = repository.changes()?.iter().any(|change| change.path == path);
    if is_there && known.is_empty() && !is_new {
        return Err(invalid(format!(
            "“{path}” is hidden from Git now, so there would be no copy of it. Move it first."
        )));
    }
    Ok(Plan {
        preview: Preview {
            title: format!("Bring back “{path}” from an earlier version"),
            what_happens: vec![
                format!("The file becomes what it was in “{}”.", commit.message),
                "Nothing is committed yet, so you can look at it first.".into(),
            ],
            cautions: vec!["What is in this file now will be replaced.".into()],
            can_undo: true,
            ..Preview::default()
        },
        done: format!("Brought back “{path}”."),
        undo: Some(Undo::Files { paths: vec![path.into()] }),
        steps: vec![Step::with_paths(
            &["restore", &format!("--source={}", commit.id), "--worktree"],
            &[path.into()],
        )],
        changes_files: true,
    }
    .ready())
}

/// Returns files to how they were before an action: contents from the snapshot made just
/// before it, or the last commit if they had no changes then.
pub(super) fn plan_undo_files(
    repository: &Repository,
    snapshot: Option<&str>,
    paths: &[String],
) -> Result<Plan> {
    let source = match snapshot {
        Some(id) => id.to_owned(),
        None => repository.last_commit_or_nothing()?,
    };
    if repository.resolve_commit(&source)?.is_none() {
        return Err(invalid("The copy needed to undo this is no longer kept."));
    }
    let known = repository.git.read_with(
        &repository.folder,
        &["ls-tree", "-r", "--name-only", "-z", &source],
        &Default::default(),
    )?;
    let known: BTreeSet<&str> = known.split_terminator('\0').collect();
    let (back, extra): (Vec<String>, Vec<String>) =
        paths.iter().cloned().partition(|path| known.contains(path.as_str()));
    // Only what the action itself created, and only if it is still there.
    let delete: Vec<String> = extra
        .into_iter()
        .filter(|path| repository.folder.join(path).symlink_metadata().is_ok())
        .collect();
    if let Some(path) = back.iter().chain(&delete).find(|path| !repository.is_kept(path)) {
        return Err(invalid(format!(
            "“{path}” looks private or is very large, so the app won't replace it."
        )));
    }
    let mut what_happens = Vec::new();
    let mut steps = Vec::new();
    if !back.is_empty() {
        what_happens.push(format!("These go back to how they were before: {}.", listed(&back)));
        steps.push(Step::with_paths(
            &["restore", &format!("--source={source}"), "--worktree"],
            &back,
        ));
    }
    if !delete.is_empty() {
        what_happens.push(format!("These will be deleted again: {}.", listed(&delete)));
        steps.push(Step::Delete(delete));
    }
    if steps.is_empty() {
        return Err(invalid("There is nothing left to undo."));
    }
    Ok(Plan {
        preview: Preview {
            title: "Undo the change to these files".into(),
            what_happens,
            cautions: vec![
                "Anything you changed in these files since then will be replaced.".into(),
            ],
            can_undo: true,
            ..Preview::default()
        },
        done: "Undone.".into(),
        undo: Some(Undo::Files { paths: paths.to_vec() }),
        steps,
        changes_files: true,
    }
    .ready())
}

/// The current changes to these files. Every path must have one.
pub(super) fn chosen(repository: &Repository, paths: &[String]) -> Result<Vec<FileChange>> {
    let wanted: BTreeSet<&String> = paths.iter().collect();
    let changes: Vec<_> =
        repository.changes()?.into_iter().filter(|change| wanted.contains(&change.path)).collect();
    if changes.is_empty() {
        return Err(invalid("Choose at least one changed file."));
    }
    if changes.len() != wanted.len() {
        return Err(invalid("Some of these files have no changes any more."));
    }
    Ok(changes)
}
