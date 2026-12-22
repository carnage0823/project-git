//! The desktop shell: passes requests from the window to the core, and holds no Git logic.

use std::path::Path;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use branchboard_core::action::{Action, ActionDesk, Done, Outcome, Proposal, Requester};
use branchboard_core::diff::{CommitDetails, Comparison, DiffSource, FileDiff, HistoryQuery};
use branchboard_core::files::{Entry, FilePreview};
use branchboard_core::overview::{Commit, FileChange, Overview};
use branchboard_core::snapshot::{Snapshot, SnapshotKeeper};
use branchboard_core::{Git, GitVersion, ProjectWatcher, Repository, Result};
use tauri::{AppHandle, Builder, Emitter, Manager, Runtime, State};

const SNAPSHOT_EVERY: Duration = Duration::from_secs(5 * 60);

/// Work that goes on for the project on screen. Replacing it stops the previous one's.
#[derive(Default)]
struct Watching(Mutex<Option<(ProjectWatcher, Option<SnapshotKeeper>)>>);

// `async` here means "off the main thread", so the window never freezes while Git runs.

/// Looks for Git until it is found, then remembers it.
fn git() -> Result<Git> {
    static GIT: OnceLock<Git> = OnceLock::new();
    match GIT.get() {
        Some(git) => Ok(git.clone()),
        None => Ok(GIT
            .get_or_init({
                let git = Git::locate()?;
                || git
            })
            .clone()),
    }
}

#[tauri::command(async)]
fn check_git() -> Result<GitVersion> {
    Ok(git()?.version())
}

fn open(folder: &Path) -> Result<Repository> {
    Repository::open(git()?, folder)
}

#[tauri::command(async)]
fn read_project(folder: &Path) -> Result<Overview> {
    open(folder)?.overview()
}

#[tauri::command(async)]
fn read_commits(folder: &Path, name: &str) -> Result<Vec<Commit>> {
    open(folder)?.recent_commits(name)
}

#[tauri::command(async)]
fn list_folder(folder: &Path, path: &str) -> Result<Vec<Entry>> {
    open(folder)?.list_folder(path)
}

#[tauri::command(async)]
fn preview_file(folder: &Path, path: &str) -> Result<FilePreview> {
    open(folder)?.preview_file(path)
}

#[tauri::command(async)]
fn find_files(folder: &Path, text: &str) -> Result<Vec<String>> {
    open(folder)?.find_files(text)
}

#[tauri::command(async)]
fn read_diff(folder: &Path, source: DiffSource, change: FileChange) -> Result<FileDiff> {
    open(folder)?.file_diff(&source, &change)
}

#[tauri::command(async)]
fn read_history(folder: &Path, query: HistoryQuery) -> Result<Vec<Commit>> {
    open(folder)?.history(&query)
}

#[tauri::command(async)]
fn read_commit(folder: &Path, id: &str) -> Result<CommitDetails> {
    open(folder)?.commit_details(id)
}

#[tauri::command(async)]
fn compare(folder: &Path, ours: &str, theirs: &str) -> Result<Comparison> {
    open(folder)?.compare(ours, theirs)
}

/// Sends `project-changed` to the window whenever something changes on disk, and keeps
/// safety copies of every working folder if `snapshots` is on.
#[tauri::command(async)]
fn watch_project<R: Runtime>(
    app: AppHandle<R>,
    watching: State<'_, Watching>,
    folder: &Path,
    snapshots: bool,
) -> Result<()> {
    let project = open(folder)?;
    let changed = app.clone();
    // Sending only fails while the app is closing.
    let watcher = ProjectWatcher::start(&project.folders_to_watch()?, move || {
        let _ = changed.emit("project-changed", ());
    })?;
    let keeper = if snapshots {
        let mut folders = Vec::new();
        for item in project
            .working_folders()?
            .into_iter()
            .filter(|item| item.exists)
        {
            folders.push(open(&item.folder)?);
        }
        Some(SnapshotKeeper::start(
            folders,
            SNAPSHOT_EVERY,
            move |error| {
                let _ = app.emit("snapshot-failed", error);
            },
        ))
    } else {
        None
    };
    *watching.0.lock().unwrap_or_else(PoisonError::into_inner) = Some((watcher, keeper));
    Ok(())
}

/// Stops watching when the project is closed.
#[tauri::command]
fn stop_watching(watching: State<'_, Watching>) {
    *watching.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

#[tauri::command(async)]
fn list_snapshots(folder: &Path) -> Result<Vec<Snapshot>> {
    open(folder)?.snapshots()
}

/// What was done here through this app, newest first.
#[tauri::command(async)]
fn list_done(desk: State<'_, ActionDesk>, folder: &Path) -> Vec<Done> {
    desk.done(folder)
}

#[tauri::command(async)]
fn propose_action(desk: State<'_, ActionDesk>, folder: &Path, action: Action) -> Result<Proposal> {
    desk.propose(open(folder)?, Requester::Person, action)
}

#[tauri::command(async)]
fn propose_undo(desk: State<'_, ActionDesk>, folder: &Path, undo_id: u64) -> Result<Proposal> {
    desk.propose_undo(open(folder)?, undo_id)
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
        .manage(Watching::default())
        .invoke_handler(tauri::generate_handler![
            check_git,
            read_project,
            read_commits,
            watch_project,
            stop_watching,
            list_snapshots,
            list_done,
            list_folder,
            preview_file,
            find_files,
            read_diff,
            read_history,
            read_commit,
            compare,
            propose_action,
            propose_undo,
            approve_action,
            cancel_action
        ])
}

pub fn run() {
    with_commands(Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let file = app.path().app_data_dir()?.join("done.json");
            app.manage(ActionDesk::with_log(file));
            Ok(())
        })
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
            .manage(super::ActionDesk::default())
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
        let info = send("read_project", json!({ "folder": folder })).unwrap();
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
        assert!(proposal["preview"]["gitCommands"].is_array());

        let outcome = send("approve_action", json!({ "id": proposal["id"] })).unwrap();
        let undo = send(
            "propose_undo",
            json!({ "folder": folder, "undoId": outcome["undoId"] }),
        )
        .unwrap();
        send("cancel_action", json!({ "id": undo["id"] })).unwrap();
        let error = send("approve_action", json!({ "id": undo["id"] })).unwrap_err();
        assert_eq!(error["kind"], "unknownProposal");
        assert!(error["message"].is_string());
        assert_eq!(repo.git(&["branch", "--list", "idea"]).trim(), "idea");
    }
}
