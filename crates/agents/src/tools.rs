use std::path::Path;

use branchboard_core::action::{Decision, Suggestion};
use branchboard_core::{Error, ErrorKind, Repository, Result};
use serde_json::{Map, Value, json};

use crate::Host;

const MAX_ITEMS: usize = 200;
const MAX_MESSAGE: usize = 5_000;

pub fn list() -> Value {
    let folder = json!({
        "type": "string",
        "description": "Which working folder of the project. The one open in the app if absent.",
    });
    let reads = json!({ "readOnlyHint": true, "openWorldHint": false });
    json!([
        {
            "name": "project_status",
            "title": "See the project's state",
            "description": "The open branch, changed files, branches, recent commits, and every \
                            working folder with who works in it. Contains no file contents.",
            "inputSchema": {
                "type": "object",
                "properties": { "folder": folder },
                "additionalProperties": false,
            },
            "annotations": reads,
        },
        {
            "name": "check_clashes",
            "title": "Check for clashing work",
            "description": "Finds files that are being changed in more than one working folder, \
                            and commits that will clash when combined.",
            "inputSchema": { "type": "object", "additionalProperties": false },
            "annotations": reads,
        },
        {
            "name": "propose_action",
            "title": "Ask for a change",
            "description": "Asks the person to approve one Git change. Nothing happens until they \
                            do. Returns an ID for proposal_result.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "folder": folder,
                    "kind": {
                        "type": "string",
                        "enum": Suggestion::KINDS,
                        "description": "commit needs message and paths. createBranch, \
                            switchBranch and combine need branch; combine brings it into the \
                            open branch. setAside needs message, a short name for the work. hide \
                            needs paths for Git to ignore. resolveClash needs one path, and text \
                            with the whole finished file.",
                    },
                    "branch": { "type": "string" },
                    "message": { "type": "string" },
                    "paths": { "type": "array", "items": { "type": "string" } },
                    "text": { "type": "string" },
                },
                "required": ["kind"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false },
        },
        {
            "name": "suggest_commit_message",
            "title": "Suggest a commit message",
            "description": "Puts a commit message into the text box in the app, where the person \
                            can edit it and decide whether to commit. Commits nothing.",
            "inputSchema": {
                "type": "object",
                "properties": { "folder": folder, "message": { "type": "string" } },
                "required": ["message"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "openWorldHint": false },
        },
        {
            "name": "proposal_result",
            "title": "See what the person decided",
            "description": "Whether a request is waiting, done, declined or failed.",
            "inputSchema": {
                "type": "object",
                "properties": { "id": { "type": "integer" } },
                "required": ["id"],
                "additionalProperties": false,
            },
            "annotations": reads,
        },
    ])
}

/// `None` if there is no such tool.
pub fn call(
    name: &str,
    mut given: Map<String, Value>,
    agent: String,
    host: &dyn Host,
) -> Option<Value> {
    let result = match name {
        "project_status" => folder(&given, host).and_then(|place| status(&place, host)),
        "check_clashes" => {
            project(host).and_then(|project| Ok(json!({ "clashes": project.clash_alerts()? })))
        }
        "propose_action" => propose(&mut given, agent, host),
        "suggest_commit_message" => offer(&given, host),
        "proposal_result" => match given.get("id").and_then(Value::as_u64) {
            Some(id) => Ok(match host.decision(id) {
                Decision::Waiting => json!({
                    "status": "waiting",
                    "message": "The person has not decided yet. Carry on with something else, or ask them.",
                }),
                decision => json!(decision),
            }),
            None => Err(invalid("Give the ID of the request.")),
        },
        _ => return None,
    };
    let (text, failed) = match result {
        Ok(value) => (value.to_string(), false),
        Err(error) => (error.message, true),
    };
    Some(json!({ "content": [{ "type": "text", "text": text }], "isError": failed }))
}

fn offer(given: &Map<String, Value>, host: &dyn Host) -> Result<Value> {
    let place = folder(given, host)?;
    let message = given.get("message").and_then(Value::as_str).unwrap_or_default();
    let message: String =
        message.chars().filter(|c| *c == '\n' || !c.is_control()).take(MAX_MESSAGE).collect();
    if message.trim().is_empty() {
        return Err(invalid("Write a message first."));
    }
    host.offer_message(&place.overview()?.folder, message.trim().into());
    Ok(
        json!({ "message": "It is in the app now. The person can edit it, and decides whether to commit." }),
    )
}

fn propose(given: &mut Map<String, Value>, agent: String, host: &dyn Host) -> Result<Value> {
    let place = folder(given, host)?;
    given.remove("folder");
    let suggestion: Suggestion = serde_json::from_value(Value::Object(std::mem::take(given)))
        .map_err(|error| {
            invalid("This request is not in the right form.").with_detail(&error.to_string())
        })?;
    let action = suggestion.into_action().ok_or_else(|| {
        invalid("That kind of change can't be asked for, or something is missing.")
    })?;
    let proposal = host.propose(place, agent, action)?;
    Ok(json!({
        "id": proposal.id,
        "status": "waiting",
        "title": proposal.preview.title,
        "whatHappens": proposal.preview.what_happens,
        "cautions": proposal.preview.cautions,
    }))
}

fn status(place: &Repository, host: &dyn Host) -> Result<Value> {
    let overview = place.overview()?;
    let branches = overview.branches.iter().filter(|branch| !branch.online);
    Ok(json!({
        "folder": overview.folder,
        "open": overview.head,
        "onlineCopy": overview.upload,
        "unfinished": overview.unfinished,
        "changedFiles": overview.changes.len(),
        "changes": overview.changes.iter().take(MAX_ITEMS).map(|change| {
            json!({ "path": change.path, "kind": change.kind })
        }).collect::<Vec<_>>(),
        "recentCommits": overview.commits.iter().take(10).map(|commit| {
            json!({ "id": commit.id, "message": commit.message })
        }).collect::<Vec<_>>(),
        "branches": branches.take(MAX_ITEMS).map(|branch| {
            json!({ "name": branch.name, "commit": branch.commit, "openIn": branch.open_in })
        }).collect::<Vec<_>>(),
        "workingFolders": overview.working_folders.iter().map(|item| json!({
            "folder": item.folder,
            "branch": item.branch,
            "changedFiles": item.changed_files,
            "whoWorksHere": host.label(&item.folder),
        })).collect::<Vec<_>>(),
    }))
}

fn project(host: &dyn Host) -> Result<Repository> {
    host.project()
        .ok_or_else(|| invalid("No project is open in Branchboard. Ask the person to open it."))
}

/// The folder asked for, only if it belongs to the project on screen.
fn folder(given: &Map<String, Value>, host: &dyn Host) -> Result<Repository> {
    let project = project(host)?;
    let Some(asked) = given.get("folder") else { return Ok(project) };
    let asked = asked.as_str().and_then(|path| Path::new(path).canonicalize().ok());
    let found = project
        .working_folders()?
        .into_iter()
        .find(|item| asked.is_some() && item.exists && item.folder.canonicalize().ok() == asked);
    match found {
        Some(item) => Repository::open(project.git().clone(), &item.folder),
        None => Err(invalid("That is not a working folder of the project open in Branchboard.")),
    }
}

fn invalid(message: &str) -> Error {
    Error::new(ErrorKind::InvalidInput, message)
}
