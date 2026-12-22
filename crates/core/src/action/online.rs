//! Less common things to do with the online copy.

use super::history::keep;
use super::sync::{commits, route, who};
use super::{Plan, Preview, Step, invalid, listed, owned};
use crate::account::Accounts;
use crate::{Head, Repository, Result};

const SHARED: &str =
    "Others who already have the old version will run into trouble. Agree on it with them first.";

/// Overwrites the online branch, for when the history here was changed on purpose.
pub(super) fn plan_replace(repository: &Repository, accounts: &dyn Accounts) -> Result<Plan> {
    let Head::Branch { name } = repository.head()? else {
        return Err(invalid("Open the branch that should replace its online copy first."));
    };
    let (remote, target) = route(repository, &name)?;
    let online =
        repository.ask(&["for-each-ref", "--format=%(upstream)", &format!("refs/heads/{name}")])?;
    let old = repository
        .resolve_commit(&online)?
        .ok_or_else(|| invalid("The online copy was deleted. Upload the branch instead."))?;
    let ours = repository.commit("HEAD")?;
    if repository.includes(&ours, &old)? {
        return Err(invalid("Nothing online would be lost, so an ordinary upload is enough."));
    }
    let without = format!("^{ours}");
    let lost = repository.log(&["--max-count=100", &old, &without])?;
    let count = repository.ask(&["rev-list", "--count", &old, &without])?;
    let names: Vec<String> =
        lost.iter().map(|commit| format!("{} ({})", commit.message, commit.author)).collect();
    let hidden = format!("--remotes={remote}");
    let mut cautions = vec![SHARED.to_owned()];
    cautions.extend(repository.worries_about_commits(&["HEAD", "--not", &hidden])?);
    let shown = target.trim_start_matches("refs/heads/");
    Ok(Plan {
        preview: Preview {
            title: format!("Replace the online copy of “{shown}”"),
            what_happens: vec![
                format!("The online “{shown}” becomes exactly what you have here."),
                format!("{} disappear online: {}.", commits(&count), listed(&names)),
                "A copy of them stays on this computer, under “Recover lost work”.".into(),
                "If someone uploaded more since your last check, nothing is replaced.".into(),
                who(repository, accounts)?,
            ],
            cautions,
            danger: true,
            ..Preview::default()
        },
        done: format!("Replaced the online copy of “{shown}”."),
        undo: None,
        steps: vec![
            keep(&old),
            Step::Online(owned(&[
                "push",
                "--quiet",
                &format!("--force-with-lease={target}:{old}"),
                "--",
                &remote,
                &format!("refs/heads/{name}:{target}"),
            ])),
        ],
        changes_files: false,
    }
    .ready())
}

pub(super) fn plan_delete_branch(
    repository: &Repository,
    accounts: &dyn Accounts,
    full_name: &str,
) -> Result<Plan> {
    let branches = repository.branches()?;
    let branch = branches
        .iter()
        .find(|branch| branch.online && branch.full_name == full_name)
        .ok_or_else(|| invalid("That online branch no longer exists."))?;
    let remotes = repository.ask(&["remote"])?;
    let (remote, name) = remotes
        .lines()
        .filter_map(|remote| Some((remote, branch.name.strip_prefix(remote)?.strip_prefix('/')?)))
        .max_by_key(|(remote, _)| remote.len())
        .ok_or_else(|| invalid("The app can't tell where this branch is kept."))?;
    let except = format!("--exclude={full_name}");
    let only_there = repository.ask(&[
        "rev-list",
        "--count",
        &branch.commit,
        "--not",
        "--branches",
        "--tags",
        &except,
        "--glob=refs/remotes/*",
    ])?;
    let mut cautions = vec![SHARED.to_owned()];
    if only_there != "0" {
        cautions.push(format!(
            "{} are on no other branch. A copy stays on this computer, under “Recover lost work”.",
            commits(&only_there)
        ));
    }
    Ok(Plan {
        preview: Preview {
            title: format!("Delete “{name}” online"),
            what_happens: vec![
                format!("The branch “{name}” disappears from the online copy, for everyone."),
                "Branches on this computer stay as they are.".into(),
                who(repository, accounts)?,
            ],
            cautions,
            danger: true,
            ..Preview::default()
        },
        done: format!("Deleted “{name}” online."),
        undo: None,
        steps: vec![
            keep(&branch.commit),
            Step::Online(owned(&[
                "push",
                "--quiet",
                &format!("--force-with-lease=refs/heads/{name}:{}", branch.commit),
                "--",
                remote,
                &format!(":refs/heads/{name}"),
            ])),
        ],
        changes_files: false,
    }
    .ready())
}

/// Downloads the part of the history that was left out at first.
pub(super) fn plan_full_history(repository: &Repository, accounts: &dyn Accounts) -> Result<Plan> {
    if repository.ask(&["rev-parse", "--is-shallow-repository"])? != "true" {
        return Err(invalid("The whole history is already here."));
    }
    let remote = remote(repository)?;
    Ok(Plan {
        preview: Preview {
            title: "Download the whole history".into(),
            what_happens: vec![
                "Older commits are added. Your files and branches don't change.".into(),
                who(repository, accounts)?,
            ],
            cautions: vec!["For a large project this can take a while.".into()],
            ..Preview::default()
        },
        done: "The whole history is here.".into(),
        undo: None,
        steps: vec![Step::Online(owned(&["fetch", "--unshallow", "--quiet", "--", &remote]))],
        changes_files: false,
    }
    .ready())
}

/// Downloads other projects that this one contains, which Git calls submodules.
pub(super) fn plan_get_parts(repository: &Repository, accounts: &dyn Accounts) -> Result<Plan> {
    let listed_parts = repository.git.run(
        &repository.folder,
        &["config", "--file", ".gitmodules", "--get-regexp", r"^submodule\..*\.url$"],
    )?;
    let addresses: Vec<String> = listed_parts
        .stdout
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(_, address)| crate::error::redact_credentials(address))
        .collect();
    if addresses.is_empty() {
        return Err(invalid("This project doesn't contain other projects."));
    }
    Ok(Plan {
        preview: Preview {
            title: "Download the projects inside this one".into(),
            what_happens: vec![
                format!("These are downloaded, or set to the version needed here: {}.", listed(&addresses)),
                "Projects inside those are included as well.".into(),
                who(repository, accounts)?,
            ],
            cautions: vec![
                "They come from the addresses that this project names. Only continue if you trust it.".into(),
            ],
            ..Preview::default()
        },
        done: "Downloaded the projects inside this one.".into(),
        undo: None,
        // Stops rather than replacing changes made inside them.
        steps: vec![Step::Online(owned(&["submodule", "update", "--init", "--recursive"]))],
        changes_files: true,
    }
    .ready())
}

pub(super) fn plan_upload_tag(
    repository: &Repository,
    accounts: &dyn Accounts,
    name: &str,
) -> Result<Plan> {
    let full = super::tag::existing(repository, name)?.0;
    let remote = remote(repository)?;
    Ok(Plan {
        preview: Preview {
            title: format!("Upload the version mark “{name}”"),
            what_happens: vec![
                format!("“{name}” and the commits it needs are uploaded."),
                who(repository, accounts)?,
            ],
            cautions: repository.worries_about_commits(&[&full, "--not", "--remotes"])?,
            ..Preview::default()
        },
        done: format!("Uploaded “{name}”."),
        undo: None,
        steps: vec![Step::Online(owned(&[
            "push",
            "--quiet",
            "--",
            &remote,
            &format!("{full}:{full}"),
        ]))],
        changes_files: false,
    }
    .ready())
}

fn remote(repository: &Repository) -> Result<String> {
    repository
        .remote()?
        .ok_or_else(|| invalid("This project isn't connected to an online copy yet."))
}
