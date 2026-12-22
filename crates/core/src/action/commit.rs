use super::{Plan, Preview, Step, Undo, files::chosen, invalid, listed};
use crate::overview::ChangeKind;
use crate::{Head, Repository, Result};

pub(super) fn plan_commit(
    repository: &Repository,
    message: &str,
    paths: &[String],
) -> Result<Plan> {
    let message = message.trim();
    if message.is_empty() {
        return Err(invalid("Describe what you changed first."));
    }
    let changes = chosen(repository, paths)?;
    if repository.unfinished()?.is_some() {
        return Err(invalid(
            "Something is half finished in this project. Finish or cancel it first.",
        ));
    }
    if changes.iter().any(|change| change.kind == ChangeKind::Conflicted) {
        return Err(invalid("Decide what to keep in the files that clash first."));
    }
    let guessed = needs_identity(repository)?;

    let head = repository.head()?;
    let names: Vec<String> = changes.iter().map(|change| change.path.clone()).collect();
    let text: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut cautions = repository.worries_about_files(&text);
    if let Head::Detached { .. } = head {
        cautions.push(
            "You are not on a branch, so this commit would be hard to find later. Create a branch first."
                .into(),
        );
    }
    if let Some(author) = guessed {
        cautions.push(format!(
            "No name and email are set here, so Git makes some up: {author}. GitHub may not show this commit as yours. You can set your own under Change, above your changes."
        ));
    }
    let new: Vec<String> =
        changes.iter().filter(|change| !change.tracked).map(|change| change.path.clone()).collect();
    let mut all = names.clone();
    all.extend(changes.iter().filter_map(|change| change.previous_path.clone()));
    let mut steps = Vec::new();
    if !new.is_empty() {
        steps.push(Step::with_paths(&["add"], &new));
    }
    // `--only` leaves out anything else that was prepared elsewhere for a commit.
    // The cleanup mode keeps lines that start with `#`.
    let message = format!("--message={message}");
    steps.push(Step::with_paths(
        &["commit", "--quiet", "--only", "--cleanup=whitespace", &message],
        &all,
    ));
    let count = if names.len() == 1 { "1 file".into() } else { format!("{} files", names.len()) };
    Ok(Plan {
        preview: Preview {
            title: format!("Commit {count}"),
            what_happens: vec![
                format!(
                    "The changes in these files become part of the project's history: {}.",
                    listed(&names)
                ),
                "The commit stays on this computer until you upload it.".into(),
            ],
            cautions,
            can_undo: true,
            ..Preview::default()
        },
        done: format!("Committed {count}."),
        undo: Some(Undo::Commit {
            before: repository.resolve_commit("HEAD")?,
            after: String::new(),
        }),
        steps,
        changes_files: false,
    }
    .ready())
}

/// Takes the last commit apart again. Its changes become uncommitted; no file changes.
pub(super) fn plan_undo_commit(
    repository: &Repository,
    before: Option<&str>,
    after: &str,
) -> Result<Plan> {
    still_there(repository, after)?;
    let step = match before {
        Some(before) => Step::git(&["reset", "--soft", before]),
        None => Step::git(&["update-ref", "-d", "HEAD", after]),
    };
    // Both have the same parents if the commit was only changed, not added.
    let parents = |id: &str| super::history::describe(repository, id).map(|commit| commit.parents);
    let changed = match before {
        Some(before) => parents(before)? == parents(after)?,
        None => false,
    };
    if changed {
        return Ok(Plan {
            preview: Preview {
                title: "Undo the change to the last commit".into(),
                what_happens: vec![
                    "The commit goes back to its earlier message and contents.".into(),
                    "Your files will not change. Anything you had added to it is uncommitted again."
                        .into(),
                ],
                ..Preview::default()
            },
            done: "The last commit is back to how it was.".into(),
            undo: None,
            steps: vec![step],
            changes_files: false,
        }
        .ready());
    }
    Ok(Plan {
        preview: Preview {
            title: "Undo the last commit".into(),
            what_happens: vec![
                "The commit is taken apart, and its changes go back to not being committed.".into(),
                "Your files will not change.".into(),
            ],
            cautions: vec![],
            can_undo: false,
            ..Preview::default()
        },
        done: "Undid the commit. Its changes are still in your files.".into(),
        undo: None,
        steps: vec![step],
        changes_files: false,
    }
    .ready())
}

/// Refuses unless `commit` is the latest one here and has not been shared.
pub(super) fn still_there(repository: &Repository, commit: &str) -> Result<()> {
    if repository.unfinished()?.is_some() {
        return Err(invalid(
            "Something is half finished in this project. Finish or cancel it first.",
        ));
    }
    if repository.resolve_commit("HEAD")?.as_deref() != Some(commit) {
        return Err(invalid(
            "There are newer commits, or another branch is open, so this can't be undone now.",
        ));
    }
    let hidden = ["rev-list", "--count", "--max-count=1", commit, "--not", "--remotes"];
    if repository.ask(&hidden)? == "0" {
        return Err(invalid(
            "This has already been uploaded, so undoing it here would cause trouble for others.",
        ));
    }
    Ok(())
}

/// Commits need an author. Git's own message about this is hard to understand.
/// Whoever Git would record is fine, as in a terminal. Returns them if Git made them up.
pub(super) fn needs_identity(repository: &Repository) -> Result<Option<String>> {
    let identity = repository.identity()?;
    if let (Some(name), Some(email)) = (&identity.name, &identity.email) {
        return Ok(identity.guessed.then(|| format!("{name}, {email}")));
    }
    Err(invalid("Choose an account, or set the name and email for commits in this project first."))
}
