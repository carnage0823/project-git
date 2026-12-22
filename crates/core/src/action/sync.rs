//! Exchanging work with the online copy and between branches.

use super::branch::{full_name, open_in};
use super::commit::{needs_identity, still_there};
use super::{Plan, Preview, Step, Undo, invalid, listed, owned};
use crate::account::{Accounts, SETTING};
use crate::diff::Combining;
use crate::overview::{Unfinished, Upload};
use crate::{Head, Repository, Result};

/// Uploads the open branch, or another one by its name.
pub(super) fn plan_upload(
    repository: &Repository,
    accounts: &dyn Accounts,
    other: Option<&str>,
) -> Result<Plan> {
    let name = match (other, repository.head()?) {
        (Some(name), _) => name.to_owned(),
        (None, Head::Branch { name }) => name,
        _ => return Err(invalid("Only a branch with commits can be uploaded.")),
    };
    let source = full_name(&name);
    let branch = current(repository, &name)?;
    let (remote, target, link, ahead) = match branch {
        Upload::NoRemote => {
            return Err(invalid("This project isn't connected to an online copy yet."));
        }
        Upload::Linked { behind, .. } if behind > 0 => {
            return Err(invalid(
                "The online copy has newer commits. Get updates first, then upload.",
            ));
        }
        Upload::Linked { ahead: 0, .. } => {
            return Err(invalid("Everything here is already uploaded."));
        }
        Upload::Linked { ahead, .. } => {
            let (remote, target) = route(repository, &name)?;
            (remote, target, false, Some(ahead))
        }
        Upload::NotLinked | Upload::Gone { .. } => {
            let remote = repository
                .remote()?
                .ok_or_else(|| invalid("This project isn't connected to an online copy yet."))?;
            (remote, format!("refs/heads/{name}"), true, None)
        }
    };
    let hidden = format!("--remotes={remote}");
    let range = [&*source, "--not", &hidden];
    let count = match ahead {
        Some(ahead) => ahead.to_string(),
        None => repository.ask(&[&["rev-list", "--count"], &range[..]].concat())?,
    };
    let address = repository.setting(&format!("remote.{remote}.url"))?.unwrap_or_default();
    let address = crate::error::redact_credentials(&address);
    let shown = target.trim_start_matches("refs/heads/");
    let mut what_happens = vec![
        format!("{} will be uploaded to “{shown}” at {address}.", commits(&count)),
        who(repository, accounts)?,
    ];
    if link {
        what_happens.push(format!("“{name}” will be linked to its online copy from now on."));
    }
    let uncommitted = repository.changes()?.len();
    if other.is_none() && uncommitted > 0 {
        what_happens.push("Changes that aren't committed yet are not uploaded.".into());
    }
    let mut cautions = repository.worries_about_commits(&range)?;
    cautions.push(
        "Others may get a copy as soon as this is uploaded, so it can't be undone from here."
            .into(),
    );

    let route = format!("{source}:{target}");
    let mut arguments = vec!["push", "--quiet"];
    if link {
        arguments.push("--set-upstream");
    }
    arguments.extend(["--", &remote, &route]);
    Ok(Plan {
        preview: Preview {
            title: format!("Upload “{name}”"),
            what_happens,
            cautions,
            can_undo: false,
            ..Preview::default()
        },
        done: format!("Uploaded “{name}”."),
        undo: None,
        steps: vec![Step::Online(owned(&arguments))],
        changes_files: false,
    }
    .ready())
}

/// Makes a project on GitHub for one that has no online copy, and uploads the open branch.
pub(super) fn plan_publish(
    repository: &Repository,
    accounts: &dyn Accounts,
    account: &str,
    name: &str,
    private: bool,
) -> Result<Plan> {
    if repository.has_remote()? {
        return Err(invalid("This project is already connected to an online copy."));
    }
    let Head::Branch { name: branch } = repository.head()? else {
        return Err(invalid("Commit something on a branch first."));
    };
    // GitHub would quietly change other names, and then the address would be a different one.
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    if name.is_empty()
        || name.len() > 100
        || !name.chars().all(plain)
        || matches!(name, "." | "..")
        || name.ends_with(".git")
    {
        return Err(invalid(
            "Use only letters, numbers, dots, dashes and underscores in the name.",
        ));
    }
    let account = accounts
        .find(account)
        .ok_or_else(|| invalid("That account is not signed in on this computer."))?;
    let address = format!("https://github.com/{}/{name}.git", account.login);
    let source = full_name(&branch);
    let count = repository.ask(&["rev-list", "--count", &source])?;
    let mut what_happens = vec![
        format!(
            "A new project called “{name}” will be made on GitHub, in your “{}” account ({}).",
            account.label, account.login
        ),
        if private {
            "Only you, and people you invite there, can see it.".into()
        } else {
            "Everyone on the internet can see it, with all of its history.".into()
        },
        format!("{} from “{branch}” will be uploaded to it.", commits(&count)),
        format!(
            "This project will use that account from now on. New commits here will be from {}, {}.",
            account.name, account.email
        ),
    ];
    if !repository.changes()?.is_empty() {
        what_happens.push("Changes that aren't committed yet are not uploaded.".into());
    }
    let mut cautions = repository.worries_about_commits(&[&source])?;
    cautions.push("This can't be undone from here. You can delete the project on GitHub.".into());

    let mut steps =
        vec![Step::MakeOnline { account: account.id.clone(), name: name.into(), private }];
    let settings =
        [(SETTING, &account.id), ("user.name", &account.name), ("user.email", &account.email)];
    steps.extend(settings.map(|(setting, value)| {
        Step::git(&["config", "--local", "--replace-all", setting, value])
    }));
    steps.push(Step::git(&["remote", "add", "origin", &address]));
    let route = format!("{source}:{source}");
    steps.push(Step::Online(owned(&["push", "--quiet", "--set-upstream", "--", "origin", &route])));
    Ok(Plan {
        preview: Preview {
            title: "Put this project on GitHub".into(),
            what_happens,
            cautions,
            can_undo: false,
            ..Preview::default()
        },
        done: format!("“{name}” is on GitHub now."),
        undo: None,
        steps,
        changes_files: false,
    }
    .ready())
}

/// The online copy and full name of the branch there that a branch is linked to.
pub(super) fn route(repository: &Repository, name: &str) -> Result<(String, String)> {
    let format = "--format=%(upstream:remotename)%00%(upstream:remoteref)";
    let text = repository.ask(&["for-each-ref", format, &format!("refs/heads/{name}")])?;
    match text.split_once('\0') {
        Some((".", _)) => Err(invalid(
            "This branch is linked to another branch on this computer, not to an online copy.",
        )),
        Some((remote, target)) if !remote.is_empty() && !target.is_empty() => {
            Ok((remote.to_owned(), target.to_owned()))
        }
        _ => Err(invalid("This branch isn't linked to an online copy.")),
    }
}

pub(super) fn who(repository: &Repository, accounts: &dyn Accounts) -> Result<String> {
    Ok(match repository.setting(SETTING)? {
        Some(id) => {
            let account = accounts.find(&id).ok_or_else(|| {
                invalid(
                    "The account chosen for this project is signed out. Choose another one first.",
                )
            })?;
            format!("Your “{}” account ({}) will be used.", account.label, account.login)
        }
        None => "Whatever login this computer has saved will be used.".into(),
    })
}

/// Brings in what is new on the linked online branch, as of the last check.
pub(super) fn plan_get_updates(repository: &Repository) -> Result<Plan> {
    let Head::Branch { name } = repository.head()? else {
        return Err(invalid("Only a branch can get updates."));
    };
    match current(repository, &name)? {
        Upload::Linked { behind: 0, .. } => Err(invalid(
            "Nothing new was found at the last check. Check for updates to look again.",
        )),
        Upload::Linked { upstream, .. } => {
            plan_merge(repository, &format!("refs/remotes/{upstream}"), &upstream, &name, true)
        }
        _ => Err(invalid("This branch isn't linked to an online copy.")),
    }
}

/// Lets a branch that isn't open catch up with its online copy, without touching any file.
pub(super) fn plan_update_branch(repository: &Repository, name: &str) -> Result<Plan> {
    let (upstream, behind) = match current(repository, name)? {
        Upload::Linked { behind: 0, .. } => {
            return Err(invalid(
                "Nothing new was found at the last check. Check for updates to look again.",
            ));
        }
        Upload::Linked { ahead, .. } if ahead > 0 => {
            return Err(invalid(format!(
                "“{name}” and its online copy both have new commits. Switch to it first, so they can be combined."
            )));
        }
        Upload::Linked { upstream, behind, .. } => (upstream, behind),
        _ => return Err(invalid("This branch isn't linked to an online copy.")),
    };
    stays_closed(repository, name)?;
    let before = repository.commit(&full_name(name))?;
    let after = repository.commit(&format!("refs/remotes/{upstream}"))?;
    Ok(Plan {
        preview: Preview {
            title: format!("Get updates for “{name}”"),
            what_happens: vec![
                format!(
                    "{} from “{upstream}” will be added to “{name}”.",
                    commits(&behind.to_string())
                ),
                "You stay on the branch that is open, and your files don't change.".into(),
            ],
            can_undo: true,
            ..Preview::default()
        },
        done: format!("“{name}” is up to date."),
        undo: Some(Undo::UpdateBranch { name: name.into(), before, after: after.clone() }),
        // Git itself also refuses if the branch is open in any folder.
        steps: vec![Step::git(&["branch", "--force", "--no-track", name, &after])],
        changes_files: false,
    }
    .ready())
}

pub(super) fn plan_undo_update_branch(
    repository: &Repository,
    name: &str,
    before: &str,
    after: &str,
) -> Result<Plan> {
    if repository.resolve_commit(&full_name(name))?.as_deref() != Some(after) {
        return Err(invalid(format!(
            "“{name}” has changed since then, so going back could lose work."
        )));
    }
    stays_closed(repository, name)?;
    Ok(Plan {
        preview: Preview {
            title: format!("Undo the updates for “{name}”"),
            what_happens: vec![
                format!("“{name}” goes back to how it was. The updates stay online."),
                "Your files don't change.".into(),
            ],
            can_undo: false,
            ..Preview::default()
        },
        done: format!("“{name}” is back to how it was."),
        undo: None,
        steps: vec![Step::git(&["branch", "--force", "--no-track", name, before])],
        changes_files: false,
    }
    .ready())
}

/// Moving a branch that is open somewhere would make its files look changed.
fn stays_closed(repository: &Repository, name: &str) -> Result<()> {
    let folder = open_in(repository, name)?;
    if folder.is_empty() {
        return Ok(());
    }
    Err(invalid(format!("“{name}” is open in a working folder. Do this in that folder instead."))
        .with_detail(&folder))
}

/// Brings another branch's work into the open one.
pub(super) fn plan_combine(repository: &Repository, other: &str) -> Result<Plan> {
    let Head::Branch { name } = repository.head()? else {
        return Err(invalid("Open the branch that should receive the work first."));
    };
    let found = repository
        .branches()?
        .into_iter()
        .find(|branch| branch.full_name == other)
        .ok_or_else(|| invalid("That branch no longer exists."))?;
    plan_merge(repository, other, &found.name, &name, false)
}

fn plan_merge(
    repository: &Repository,
    other: &str,
    shown: &str,
    name: &str,
    updating: bool,
) -> Result<Plan> {
    if repository.unfinished()?.is_some() {
        return Err(invalid(
            "Something is half finished in this project. Finish or cancel it first.",
        ));
    }
    clean(repository)?;
    let ours = repository.commit("HEAD")?;
    let theirs = repository.commit(other)?;
    let base = repository.git.run(&repository.folder, &["merge-base", &ours, &theirs])?;
    if !base.status.success() {
        return Err(invalid(
            "These branches have no history in common, so they can't be combined.",
        ));
    }
    let base = base.stdout.trim_end();
    if base == theirs {
        return Err(invalid(format!("Everything on “{shown}” is already on “{name}”.")));
    }
    let count = repository.ask(&["rev-list", "--count", &format!("{ours}..{theirs}")])?;
    let mut what_happens =
        vec![format!("{} from “{shown}” will be added to “{name}”.", commits(&count))];
    let mut cautions = Vec::new();
    let step = if base == ours {
        what_happens.push("Your files will change to include them.".into());
        Step::git(&["merge", "--ff-only", "--quiet", "--no-overwrite-ignore", &theirs])
    } else {
        needs_identity(repository)?;
        match repository.try_combining(&ours, &theirs)? {
            Combining::Clean => {
                what_happens
                    .push("Your files will change to include them. There are no clashes.".into());
            }
            Combining::Clashes { files } => {
                what_happens.push(
                    "Your files will change to include them, except where both sides clash.".into(),
                );
                cautions.push(format!(
                    "Both changed the same place in {}. You will choose what to keep, and can cancel at any time.",
                    listed(&files)
                ));
            }
            Combining::Unknown => {
                cautions.push("Git couldn't tell beforehand whether there will be clashes.".into());
            }
        }
        let message = format!("Combine {shown} into {name}");
        let options = ["merge", "--no-edit", "--quiet", "--no-overwrite-ignore"];
        Step::MayClash(owned(&[&options[..], &["-m", &message, &theirs]].concat()))
    };
    Ok(Plan {
        preview: Preview {
            title: if updating {
                format!("Get updates for “{name}”")
            } else {
                format!("Combine “{shown}” into “{name}”")
            },
            what_happens,
            cautions,
            can_undo: true,
            ..Preview::default()
        },
        done: if updating {
            format!("“{name}” is up to date.")
        } else {
            format!("Combined “{shown}” into “{name}”.")
        },
        undo: Some(Undo::Combine { before: ours, after: String::new() }),
        steps: vec![step],
        changes_files: true,
    }
    .ready())
}

pub(super) fn plan_undo_combine(
    repository: &Repository,
    before: &str,
    after: &str,
) -> Result<Plan> {
    still_there(repository, after)?;
    clean(repository)?;
    super::history::nothing_in_the_way(repository, after, before)?;
    Ok(Plan {
        preview: Preview {
            title: "Undo combining".into(),
            what_happens: vec![
                "This branch and your files go back to how they were before.".into(),
                "The other branch stays as it is.".into(),
            ],
            cautions: vec![],
            can_undo: false,
            ..Preview::default()
        },
        done: "Went back to before combining.".into(),
        undo: None,
        // Unlike `--hard`, this stops if it would overwrite uncommitted work.
        steps: vec![Step::git(&["reset", "--keep", "--quiet", before])],
        changes_files: true,
    }
    .ready())
}

pub(super) fn plan_finish(repository: &Repository) -> Result<Plan> {
    let unfinished =
        repository.unfinished()?.ok_or_else(|| invalid("There is nothing left to finish."))?;
    if repository
        .changes()?
        .iter()
        .any(|change| change.kind == crate::overview::ChangeKind::Conflicted)
    {
        return Err(invalid("Decide what to keep in every file that clashes first."));
    }
    // There is no editor here, so accept the message that Git has prepared.
    let quiet = ["-c", "core.editor=true"];
    let command: &[&str] = match unfinished {
        Unfinished::Merge => &["commit", "--no-edit", "--quiet"],
        Unfinished::Rebase => &["rebase", "--continue"],
        Unfinished::CherryPick => &["cherry-pick", "--continue"],
        Unfinished::Revert => &["revert", "--continue"],
        Unfinished::Bisect => return Err(invalid("A search can only be stopped, not finished.")),
    };
    needs_identity(repository)?;
    let before = repository.commit("HEAD")?;
    Ok(Plan {
        preview: Preview {
            title: "Finish what was started".into(),
            what_happens: vec!["Your decisions are saved in the project's history.".into()],
            cautions: vec![],
            can_undo: unfinished == Unfinished::Merge,
            ..Preview::default()
        },
        done: "Finished.".into(),
        undo: (unfinished == Unfinished::Merge)
            .then(|| Undo::Combine { before, after: String::new() }),
        steps: vec![Step::MayClash(owned(&[&quiet[..], command].concat()))],
        changes_files: true,
    }
    .ready())
}

pub(super) fn plan_cancel_unfinished(repository: &Repository) -> Result<Plan> {
    let command: &[&str] =
        match repository.unfinished()?.ok_or_else(|| invalid("There is nothing to cancel."))? {
            Unfinished::Merge => &["merge", "--abort"],
            Unfinished::Rebase => &["rebase", "--abort"],
            Unfinished::CherryPick => &["cherry-pick", "--abort"],
            Unfinished::Revert => &["revert", "--abort"],
            Unfinished::Bisect => &["bisect", "reset"],
        };
    Ok(Plan {
        preview: Preview {
            title: "Cancel what was started".into(),
            what_happens: vec!["The project goes back to how it was before you started.".into()],
            cautions: vec![
                "Decisions you already made about clashes are dropped. A copy is kept under Safety.".into(),
            ],
            can_undo: false,
            ..Preview::default()
        },
        done: "Cancelled. The project is back to how it was.".into(),
        undo: None,
        steps: vec![Step::git(command)],
        changes_files: true,
    }
    .ready())
}

pub(super) fn clean(repository: &Repository) -> Result<()> {
    if repository.changes()?.iter().any(|change| change.tracked) {
        return Err(invalid(
            "You have changes that aren't committed yet. Commit them or set them aside first, so nothing gets mixed up.",
        ));
    }
    Ok(())
}

fn current(repository: &Repository, name: &str) -> Result<Upload> {
    let branches = repository.branches()?;
    let found = branches.into_iter().find(|branch| !branch.online && branch.name == name);
    found.and_then(|branch| branch.upload).ok_or_else(|| invalid("That branch no longer exists."))
}

pub(super) fn commits(count: &str) -> String {
    if count == "1" { "1 commit".into() } else { format!("{count} commits") }
}
