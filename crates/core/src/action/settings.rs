use super::{Plan, Preview, Step, Undo, invalid};
use crate::account::{Accounts, SETTING, check_address};
use crate::{Repository, Result};

/// The settings of this project only, which an action may change.
const NAMES: [&str; 3] = [SETTING, "user.name", "user.email"];

pub(super) fn plan_use_account(
    repository: &Repository,
    accounts: &dyn Accounts,
    id: Option<&str>,
) -> Result<Plan> {
    let (title, first, values, done) = match id {
        Some(id) => {
            let account = accounts
                .find(id)
                .ok_or_else(|| invalid("That account is not signed in on this computer."))?;
            let shown = format!("“{}” ({})", account.label, account.login);
            (
                format!("Use {shown} for this project"),
                format!("Uploads and updates of this project will use {shown}."),
                [Some(account.id), Some(account.name), Some(account.email)],
                format!("This project now uses {shown}."),
            )
        }
        None => (
            "Stop using an account for this project".into(),
            "Uploads and updates will use whatever login this computer has saved.".into(),
            [None, None, None],
            "This project no longer uses a particular account.".into(),
        ),
    };
    let mut plan = change(repository, title, values.map(Some), done)?;
    plan.preview.what_happens.insert(0, first);
    Ok(plan)
}

pub(super) fn plan_set_identity(repository: &Repository, name: &str, email: &str) -> Result<Plan> {
    let (name, email) = (name.trim(), email.trim());
    let odd = |text: &str| text.is_empty() || text.contains(['<', '>', '\n']);
    if odd(name) || odd(email) || !email.contains('@') {
        return Err(invalid("Enter a name and an email address."));
    }
    let title = "Set who this project's commits are from".into();
    let values = [None, Some(Some(name.to_owned())), Some(Some(email.to_owned()))];
    change(repository, title, values, "Saved your name and email for this project.".into())
}

pub(super) fn plan_undo(repository: &Repository, before: &[Option<String>; 3]) -> Result<Plan> {
    let title = "Put this project's account and name back".into();
    change(repository, title, before.clone().map(Some), "Put the earlier settings back.".into())
}

/// `None` leaves a setting alone; `Some(None)` removes it.
fn change(
    repository: &Repository,
    title: String,
    values: [Option<Option<String>>; 3],
    done: String,
) -> Result<Plan> {
    let mut before = [None, None, None];
    let mut steps = Vec::new();
    for ((name, value), old) in NAMES.iter().zip(&values).zip(&mut before) {
        *old = local(repository, name)?;
        match value {
            Some(Some(new)) if old.as_ref() != Some(new) => {
                steps.push(Step::git(&["config", "--local", "--replace-all", name, new]));
            }
            Some(None) if old.is_some() => {
                steps.push(Step::git(&["config", "--local", "--unset-all", name]));
            }
            _ => {}
        }
    }
    if steps.is_empty() {
        return Err(invalid("That is already how this project is set up."));
    }
    let [_, name, email] = values;
    let mut what_happens = Vec::new();
    if let (Some(Some(name)), Some(Some(email))) = (name, email) {
        what_happens.push(format!("New commits here will be from {name}, {email}."));
    }
    what_happens.push("Other projects and this computer's own Git settings stay the same.".into());
    Ok(Plan {
        preview: Preview {
            title,
            what_happens,
            cautions: vec![],
            can_undo: true,
            ..Preview::default()
        },
        done,
        undo: Some(Undo::Settings { before }),
        steps,
        changes_files: false,
    }
    .ready())
}

pub(super) fn plan_connect(repository: &Repository, address: &str) -> Result<Plan> {
    let address = address.trim();
    check_address(address)?;
    if repository.has_remote()? {
        return Err(invalid("This project is already connected to an online copy."));
    }
    if address.starts_with("https://") && address.contains('@') {
        return Err(invalid(
            "Leave names and passwords out of the address. Choose an account instead.",
        ));
    }
    Ok(Plan {
        preview: Preview {
            title: "Connect this project to its online copy".into(),
            what_happens: vec![
                format!("The project will remember this address: {address}"),
                "Nothing is uploaded yet.".into(),
            ],
            cautions: vec![],
            can_undo: true,
            ..Preview::default()
        },
        done: "Connected the project.".into(),
        undo: Some(Undo::Connect { address: address.into() }),
        steps: vec![Step::git(&["remote", "add", "origin", address])],
        changes_files: false,
    }
    .ready())
}

pub(super) fn plan_disconnect(repository: &Repository, address: &str) -> Result<Plan> {
    if local(repository, "remote.origin.url")?.as_deref() != Some(address) {
        return Err(invalid("The connection has been changed since, so it is left alone."));
    }
    Ok(Plan {
        preview: Preview {
            title: "Forget the online copy".into(),
            what_happens: vec![
                format!("This project will no longer be connected to {address}."),
                "The online copy itself stays as it is.".into(),
            ],
            cautions: vec![],
            can_undo: false,
            ..Preview::default()
        },
        done: "Disconnected the project.".into(),
        undo: None,
        steps: vec![Step::git(&["remote", "remove", "origin"])],
        changes_files: false,
    }
    .ready())
}

/// Like [`plan_disconnect`], for a connection that this app may not have made.
pub(super) fn plan_forget_address(repository: &Repository) -> Result<Plan> {
    if repository.ask(&["remote"])? != "origin" {
        return Err(invalid(
            "This only works for projects with one online copy that has the usual name.",
        ));
    }
    let address = local(repository, "remote.origin.url")?
        .ok_or_else(|| invalid("The address of the online copy could not be read."))?;
    let shown = crate::error::redact_credentials(&address);
    let mut plan = plan_disconnect(repository, &address)?;
    plan.preview.what_happens[0] = format!("This project will no longer be connected to {shown}.");
    plan.preview.cautions = vec![
        "The list of online branches disappears, and branches are no longer linked to them.".into(),
    ];
    // An address with a password in it must not be written to the undo list.
    if shown == address {
        plan.preview.can_undo = true;
        plan.undo = Some(Undo::Disconnect { address });
    }
    Ok(plan)
}

fn local(repository: &Repository, name: &str) -> Result<Option<String>> {
    let output = repository.git.run(&repository.folder, &["config", "--local", "--get", name])?;
    let value = output.stdout.trim_end_matches(['\r', '\n']);
    Ok(output.status.success().then(|| value.to_owned()))
}
