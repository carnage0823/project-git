//! The desktop shell: passes requests from the window to the core, and holds no Git logic.

use std::path::Path;

use branchboard_core::action::{Action, ActionDesk, Outcome, Proposal, Requester};
use branchboard_core::{Git, GitVersion, Repository, RepositoryInfo, Result};
use tauri::{Builder, Runtime, State};

// `async` here means "off the main thread", so the window never freezes while Git runs.

#[tauri::command(async)]
fn check_git() -> Result<GitVersion> {
    Ok(Git::locate()?.version())
}

#[tauri::command(async)]
fn open_repository(folder: &Path) -> Result<RepositoryInfo> {
    Repository::open(Git::locate()?, folder)?.info()
}

#[tauri::command(async)]
fn propose_action(desk: State<'_, ActionDesk>, folder: &Path, action: Action) -> Result<Proposal> {
    let repository = Repository::open(Git::locate()?, folder)?;
    desk.propose(repository, Requester::Person, action)
}

#[tauri::command(async)]
fn propose_undo(desk: State<'_, ActionDesk>, undo_id: u64) -> Result<Proposal> {
    desk.propose_undo(undo_id)
}

/// Only the Approve button may lead here. Never offer this to an AI tool.
#[tauri::command(async)]
fn approve_action(desk: State<'_, ActionDesk>, id: u64) -> Result<Outcome> {
    desk.approve(id)
}

#[tauri::command(async)]
fn cancel_action(desk: State<'_, ActionDesk>, id: u64) {
    desk.cancel(id);
}

fn with_commands<R: Runtime>(builder: Builder<R>) -> Builder<R> {
    builder
        .manage(ActionDesk::default())
        .invoke_handler(tauri::generate_handler![
            check_git,
            open_repository,
            propose_action,
            propose_undo,
            approve_action,
            cancel_action
        ])
}

pub fn run() {
    with_commands(Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .run(tauri::generate_context!())
        .expect("the app window could not be started");
}

#[cfg(test)]
mod tests {
    use branchboard_testkit::TestRepo;
    use serde_json::{Value, json};
    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
    use tauri::webview::InvokeRequest;

    /// Sends the same messages as `src/api.ts`, and checks the answers it relies on.
    #[test]
    fn window_and_core_understand_each_other() {
        let app = super::with_commands(mock_builder())
            .build(mock_context(noop_assets()))
            .unwrap();
        let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        let send = |command: &str, body: Value| -> Result<Value, Value> {
            let origin = if cfg!(windows) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            };
            let request = InvokeRequest {
                cmd: command.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: origin.parse().unwrap(),
                body: InvokeBody::Json(body),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.into(),
            };
            get_ipc_response(&window, request).map(|body| body.deserialize().unwrap())
        };
        let repo = TestRepo::with_commit();
        let folder = repo.folder();

        assert!(send("check_git", json!({})).unwrap()["major"].is_u64());
        let info = send("open_repository", json!({ "folder": folder })).unwrap();
        assert_eq!(info["head"], json!({ "kind": "branch", "name": "main" }));

        let action = json!({ "type": "createBranch", "name": "idea" });
        let proposal = send(
            "propose_action",
            json!({ "folder": folder, "action": action }),
        )
        .unwrap();
        assert_eq!(proposal["requester"], json!({ "kind": "person" }));
        assert_eq!(proposal["preview"]["canUndo"], true);
        assert!(proposal["preview"]["whatHappens"].is_array());
        assert!(proposal["preview"]["gitArguments"].is_array());

        let outcome = send("approve_action", json!({ "id": proposal["id"] })).unwrap();
        let undo = send("propose_undo", json!({ "undoId": outcome["undoId"] })).unwrap();
        send("cancel_action", json!({ "id": undo["id"] })).unwrap();
        let error = send("approve_action", json!({ "id": undo["id"] })).unwrap_err();
        assert_eq!(error["kind"], "unknownProposal");
        assert!(error["message"].is_string());
        assert_eq!(repo.git(&["branch", "--list", "idea"]).trim(), "idea");
    }
}
