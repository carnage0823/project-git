use super::{Plan, Preview, Step, Undo, invalid, listed};
use crate::ignore::{Hide, HideFor};
use crate::snapshot::is_private;
use crate::text_file::TextFile;
use crate::{Repository, Result};

pub(super) fn plan_hide(
    repository: &Repository,
    what: &[Hide],
    who: HideFor,
    stop_tracking: bool,
) -> Result<Plan> {
    let mut rules = Vec::new();
    for item in what {
        rules.push(item.rule().ok_or_else(|| invalid("The app can't write a rule for that."))?);
        if let Hide::Except { path } = item {
            can_be_shown(repository, path)?;
        }
    }
    let (file, place) = match who {
        HideFor::Everyone => {
            (TextFile::Project(".gitignore".into()), "for everyone who works on this project")
        }
        HideFor::Me => (TextFile::PrivateIgnore, "only in this copy of the project"),
    };
    let before = repository.read_text(&file)?;
    let mut text = before.clone().unwrap_or_default();
    let ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let new: Vec<String> =
        rules.into_iter().filter(|rule| !text.lines().any(|line| line == rule)).collect();
    if new.is_empty() {
        return Err(invalid("There is already a rule for that."));
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push_str(ending);
    }
    for rule in &new {
        text.push_str(rule);
        text.push_str(ending);
    }

    let (hidden, tracked) = repository.matches(&new)?;
    let showing = what.iter().all(|item| matches!(item, Hide::Except { .. }));
    let mut what_happens = Vec::new();
    let mut cautions = Vec::new();
    let mut steps = vec![Step::Write { file: file.clone(), text: Some(text.clone()) }];
    let mut untracked = Vec::new();
    if showing {
        what_happens.push(format!("This will be visible to Git again, {place}."));
    } else {
        what_happens.push(match hidden.len() {
            0 => {
                format!("Nothing matches yet, but matching files will be hidden from Git, {place}.")
            }
            _ => format!("Hidden from Git, {place}: {}.", listed(&hidden)),
        });
        what_happens.push("The files themselves stay where they are.".into());
    }
    if !tracked.is_empty() && !showing {
        if stop_tracking {
            what_happens.push(format!("Git stops tracking {}.", listed(&tracked)));
            cautions.push(
                "Once you commit and upload this, others who get the update may see these files deleted from their copy."
                    .into(),
            );
            steps.push(Step::with_paths(&["rm", "--cached", "--quiet"], &tracked));
            untracked = tracked.clone();
        } else {
            cautions.push(format!(
                "Git already tracks {}, so hiding has no effect there. To hide them too, choose “Stop tracking”.",
                listed(&tracked)
            ));
        }
        if tracked.iter().any(|path| is_private(path)) {
            cautions.push(
                "Older commits still contain what is in there. If it holds a password or key, replace that password or key."
                    .into(),
            );
        }
    }
    Ok(Plan {
        preview: Preview {
            title: if showing { "Show this file to Git again" } else { "Hide from Git" }.into(),
            what_happens,
            cautions,
            can_undo: true,
            git_commands: vec![],
        },
        done: if showing { "Git can see it again." } else { "Hidden from Git." }.into(),
        undo: Some(Undo::Text { file, before, after: Some(text), untracked }),
        steps,
        changes_files: true,
    }
    .ready())
}

/// Git never looks inside a hidden folder, so an exception there would do nothing.
fn can_be_shown(repository: &Repository, path: &str) -> Result<()> {
    let mut folder = path;
    while let Some((parent, _)) = folder.rsplit_once('/') {
        if repository.why_hidden(parent)?.is_some() {
            return Err(invalid(format!(
                "The whole folder “{parent}” is hidden. Remove the rule for the folder instead."
            )));
        }
        folder = parent;
    }
    Ok(())
}

pub(super) fn plan_remove_rule(
    repository: &Repository,
    file: Option<&str>,
    line: usize,
    text: &str,
) -> Result<Plan> {
    let file = match file {
        Some(path) if path.rsplit('/').next() == Some(".gitignore") => {
            TextFile::Project(path.into())
        }
        Some(_) => return Err(invalid("That isn't a file with rules.")),
        None => TextFile::PrivateIgnore,
    };
    let before = repository.read_text(&file)?.unwrap_or_default();
    let mut lines: Vec<&str> = before.split_inclusive('\n').collect();
    let matches = |found: &&str| found.trim_end_matches(['\r', '\n']) == text;
    if line == 0 || !lines.get(line - 1).is_some_and(matches) {
        return Err(invalid("The rules have changed since. Look at the list again."));
    }
    lines.remove(line - 1);
    let after = lines.concat();
    Ok(Plan {
        preview: Preview {
            title: format!("Remove the rule “{text}”"),
            what_happens: vec![
                "Files that only this rule was hiding become visible to Git again.".into(),
            ],
            cautions: vec![],
            can_undo: true,
            git_commands: vec![],
        },
        done: "Removed the rule.".into(),
        undo: Some(Undo::Text {
            file: file.clone(),
            before: Some(before),
            after: Some(after.clone()),
            untracked: vec![],
        }),
        steps: vec![Step::Write { file, text: Some(after) }],
        changes_files: true,
    }
    .ready())
}

pub(super) fn plan_undo_text(
    repository: &Repository,
    file: &TextFile,
    before: Option<&str>,
    after: Option<&str>,
    untracked: &[String],
) -> Result<Plan> {
    if repository.read_text(file)?.as_deref() != after {
        return Err(invalid("The rules have been changed since, so they are left alone."));
    }
    let mut steps = vec![Step::Write { file: file.clone(), text: before.map(Into::into) }];
    if !untracked.is_empty() {
        steps.push(Step::with_paths(&["restore", "--staged", "--source=HEAD"], untracked));
    }
    Ok(Plan {
        preview: Preview {
            title: "Undo the change to what is hidden".into(),
            what_happens: vec!["The list of hidden files goes back to how it was before.".into()],
            cautions: vec![],
            can_undo: false,
            git_commands: vec![],
        },
        done: "Put the earlier rules back.".into(),
        undo: None,
        steps,
        changes_files: true,
    }
    .ready())
}
