//! The desktop shell: passes requests from the window to the core, and holds no Git logic.

mod agents;
mod connect;
mod labels;
mod seen;
mod terminal;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use agents::{Access, AgentKind, AgentStatus, Agents, OnScreen};
use branchboard_ai::{About, Assistant, Draft, Endpoints, Key, KeyList, KeyStore, Provider, Reply};
use branchboard_core::account::{self, Account, Accounts, Identity};
use branchboard_core::action::{Action, ActionDesk, Done, Outcome, Proposal, Requester};
use branchboard_core::clash::Clash;
use branchboard_core::diff::{CommitDetails, Comparison, DiffSource, FileDiff, HistoryQuery};
use branchboard_core::explore::{Origin, Search, VersionMark};
use branchboard_core::files::{Entry, FilePreview};
use branchboard_core::ignore::{Reason, Rule, Suggestion};
use branchboard_core::news::{ClashAlert, Review};
use branchboard_core::overview::{Commit, FileChange, Overview};
use branchboard_core::snapshot::{Snapshot, SnapshotKeeper};
use branchboard_core::{Error, ErrorKind, Git, GitVersion, ProjectWatcher, Repository, Result};
use branchboard_github::{AccountStore, CanSee, Details, GitHub, SignIn, SignInProgress};
use branchboard_storage::Keychain;
use labels::{LabelMap, Labels};
use seen::{News, Seen};
use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Builder, Emitter, Manager, RunEvent, Runtime, State, UserAttentionType};
use tauri_plugin_clipboard_manager::ClipboardExt;
use terminal::{Program, Size, Terminals};

/// Set when building, once the app is registered with GitHub. Until then people sign in
/// with a token.
const GITHUB_CLIENT_ID: Option<&str> = option_env!("BRANCHBOARD_GITHUB_CLIENT_ID");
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
    on_screen: State<'_, OnScreen>,
    folder: &Path,
    snapshots: bool,
) -> Result<()> {
    let project = open(folder)?;
    on_screen.set(Some(project.clone()));
    let changed = app.clone();
    // Sending only fails while the app is closing.
    let watcher = ProjectWatcher::start(&project.folders_to_watch()?, move || {
        let _ = changed.emit("project-changed", ());
    })?;
    let keeper = if snapshots {
        let mut folders = Vec::new();
        for item in project.working_folders()?.into_iter().filter(|item| item.exists) {
            folders.push(open(&item.folder)?);
        }
        Some(SnapshotKeeper::start(folders, SNAPSHOT_EVERY, move |error| {
            let _ = app.emit("snapshot-failed", error);
        }))
    } else {
        None
    };
    *watching.0.lock().unwrap_or_else(PoisonError::into_inner) = Some((watcher, keeper));
    Ok(())
}

/// Stops watching when the project is closed.
#[tauri::command]
fn stop_watching(watching: State<'_, Watching>, on_screen: State<'_, OnScreen>) {
    on_screen.set(None);
    *watching.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

#[tauri::command(async)]
fn list_snapshots(folder: &Path) -> Result<Vec<Snapshot>> {
    open(folder)?.snapshots()
}

/// What was done here through this app, newest first.
#[tauri::command(async)]
fn list_done(desk: State<'_, Arc<ActionDesk>>, folder: &Path) -> Vec<Done> {
    desk.done(folder)
}

#[tauri::command(async)]
fn propose_action(
    desk: State<'_, Arc<ActionDesk>>,
    folder: &Path,
    action: Action,
) -> Result<Proposal> {
    desk.propose(open(folder)?, Requester::Person, action)
}

#[tauri::command(async)]
fn propose_undo(desk: State<'_, Arc<ActionDesk>>, folder: &Path, undo_id: u64) -> Result<Proposal> {
    desk.propose_undo(open(folder)?, undo_id)
}

/// Only the Approve button may lead here. Never offer this to an AI tool.
/// `sure` means that the person also ticked the box about what could be lost.
#[tauri::command(async)]
fn approve_action(desk: State<'_, Arc<ActionDesk>>, id: u64, sure: bool) -> Result<Outcome> {
    if sure { desk.approve_danger(id) } else { desk.approve(id) }
}

#[tauri::command(async)]
fn cancel_action(desk: State<'_, Arc<ActionDesk>>, id: u64) {
    desk.cancel(id);
}

/// Requests from outside agents that wait for the person.
#[tauri::command(async)]
fn list_waiting(desk: State<'_, Arc<ActionDesk>>, folder: &Path) -> Result<Vec<Proposal>> {
    Ok(desk.waiting(&open(folder)?))
}

#[tauri::command(async)]
fn agent_status(agents: State<'_, Agents>) -> Result<AgentStatus> {
    agents.status()
}

/// Adds this app to an agent's own settings. Only a click leads here.
#[tauri::command(async)]
fn connect_agent(agents: State<'_, Agents>, program: Program) -> Result<()> {
    agents.connect(program)
}

#[tauri::command(async)]
fn disconnect_agents(agents: State<'_, Agents>) -> Result<()> {
    agents.turn_off()
}

#[tauri::command(async)]
fn renew_agent_code(agents: State<'_, Agents>) -> Result<()> {
    agents.renew()
}

/// Copies the settings for an agent. The window never gets to see the secret code.
#[tauri::command(async)]
fn copy_agent_setup<R: Runtime>(
    app: AppHandle<R>,
    agents: State<'_, Agents>,
    kind: AgentKind,
) -> Result<()> {
    app.clipboard().write_text(agents.setup(kind)?).map_err(|error| {
        Error::new(ErrorKind::NotWritable, "This could not be copied.")
            .with_detail(&error.to_string())
    })
}

#[tauri::command(async)]
fn installed_agents() -> Vec<Program> {
    terminal::installed()
}

/// Starts the person's own agent in a terminal inside the window. Only a click leads here, and
/// `question` is the one on the button that was clicked.
#[allow(clippy::too_many_arguments, reason = "each is a field of the window's message")]
/// `output` gets everything it prints, then an empty message once it has ended.
#[tauri::command(async)]
fn start_agent(
    terminals: State<'_, Terminals>,
    agents: State<'_, Agents>,
    folder: &Path,
    program: Program,
    resume: bool,
    question: Option<String>,
    size: Size,
    output: Channel<InvokeResponseBody>,
) -> Result<u64> {
    // Only real projects.
    open(folder)?;
    let show = move |bytes| {
        // Sending only fails while the window is closing.
        let _ = output.send(InvokeResponseBody::Raw(bytes));
    };
    terminals.start(
        folder,
        program,
        resume,
        question.as_deref(),
        agents.window_link().ok(),
        size,
        show,
    )
}

#[tauri::command]
fn type_to_agent(terminals: State<'_, Terminals>, id: u64, text: String) -> Result<()> {
    terminals.type_text(id, text)
}

#[tauri::command]
fn resize_agent(terminals: State<'_, Terminals>, id: u64, size: Size) -> Result<()> {
    terminals.resize(id, size)
}

#[tauri::command(async)]
fn stop_agent(terminals: State<'_, Terminals>, id: u64) {
    terminals.stop(id);
}

#[tauri::command(async)]
fn read_news(seen: State<'_, Seen>, folder: &Path) -> Result<Option<News>> {
    seen.news(&open(folder)?)
}

#[tauri::command(async)]
fn mark_seen(seen: State<'_, Seen>, folder: &Path) -> Result<()> {
    seen.mark(&open(folder)?)
}

#[tauri::command(async)]
fn clash_alerts(folder: &Path) -> Result<Vec<ClashAlert>> {
    open(folder)?.clash_alerts()
}

#[tauri::command(async)]
fn review_branch(folder: &Path, branch: &str) -> Result<Review> {
    open(folder)?.review(branch)
}

#[tauri::command(async)]
fn read_search(folder: &Path) -> Result<Option<Search>> {
    open(folder)?.search()
}

#[tauri::command(async)]
fn lost_work(folder: &Path) -> Result<Vec<Commit>> {
    open(folder)?.lost_work()
}

#[tauri::command(async)]
fn read_origins(folder: &Path, path: &str) -> Result<Vec<Origin>> {
    open(folder)?.origins(path)
}

#[tauri::command(async)]
fn file_history(folder: &Path, path: &str) -> Result<Vec<Commit>> {
    open(folder)?.file_history(path)
}

#[tauri::command(async)]
fn version_marks(folder: &Path) -> Result<Vec<VersionMark>> {
    open(folder)?.version_marks()
}

#[tauri::command(async)]
fn read_clash(folder: &Path, path: &str) -> Result<Clash> {
    open(folder)?.read_clash(path)
}

#[tauri::command(async)]
fn ignore_rules(folder: &Path) -> Result<Vec<Rule>> {
    open(folder)?.ignore_rules()
}

#[tauri::command(async)]
fn ignore_suggestions(folder: &Path) -> Result<Vec<Suggestion>> {
    open(folder)?.ignore_suggestions()
}

#[tauri::command(async)]
fn why_hidden(folder: &Path, path: &str) -> Result<Option<Reason>> {
    open(folder)?.why_hidden(path)
}

/// Opens a pretend project, kept with the app's own files.
#[tauri::command(async)]
fn open_practice<R: Runtime>(app: AppHandle<R>) -> Result<PathBuf> {
    let parent = app.path().app_data_dir().map_err(|error| {
        Error::new(ErrorKind::NotWritable, "The app has nowhere to keep the practice project.")
            .with_detail(&error.to_string())
    })?;
    Ok(Repository::practice(git()?, &parent.join("practice"))?.overview()?.folder)
}

#[tauri::command(async)]
fn list_labels(labels: State<'_, Arc<Labels>>) -> LabelMap {
    labels.list()
}

#[tauri::command(async)]
fn set_label(labels: State<'_, Arc<Labels>>, folder: PathBuf, label: &str) -> Result<()> {
    labels.set(folder, label)
}

type Keys<'a> = State<'a, Arc<KeyStore>>;

#[tauri::command(async)]
fn list_keys(keys: Keys<'_>) -> KeyList {
    keys.list()
}

#[tauri::command(async)]
fn add_key(keys: Keys<'_>, label: &str, provider: Option<Provider>, secret: &str) -> Result<Key> {
    keys.add(label, provider, secret)
}

#[tauri::command(async)]
fn update_key(keys: Keys<'_>, id: &str, label: &str, model: &str) -> Result<()> {
    keys.update(id, label, model)
}

#[tauri::command(async)]
fn choose_key(keys: Keys<'_>, id: &str) -> Result<()> {
    keys.choose(id)
}

#[tauri::command(async)]
fn remove_key(keys: Keys<'_>, id: &str) -> Result<()> {
    keys.remove(id)
}

#[tauri::command(async)]
fn list_models(keys: Keys<'_>, id: &str) -> Result<Vec<String>> {
    keys.models(id)
}

/// Prepares a question. Nothing is sent before `send_question`.
#[tauri::command(async)]
fn start_question(
    assistant: State<'_, Assistant>,
    folder: &Path,
    about: About,
    question: &str,
) -> Result<Draft> {
    assistant.start(&open(folder)?, &about, question)
}

#[tauri::command(async)]
fn send_question(assistant: State<'_, Assistant>, id: u64) -> Result<Reply> {
    assistant.send(id)
}

#[tauri::command(async)]
fn follow_up(assistant: State<'_, Assistant>, id: u64, question: &str) -> Result<Reply> {
    assistant.follow_up(id, question)
}

#[tauri::command(async)]
fn end_conversation(assistant: State<'_, Assistant>, id: u64) {
    assistant.end(id);
}

/// Shows the assistant's suggestion as a preview. Only the person's click can approve it.
#[tauri::command(async)]
fn propose_suggestion(
    assistant: State<'_, Assistant>,
    desk: State<'_, Arc<ActionDesk>>,
    id: u64,
) -> Result<Proposal> {
    let (folder, action) = assistant.suggestion(id)?;
    desk.propose(open(&folder)?, Requester::Assistant, action)
}

type Store<'a> = State<'a, Arc<AccountStore>>;

#[tauri::command(async)]
fn read_identity(folder: &Path) -> Result<Identity> {
    open(folder)?.identity()
}

/// Asks the online copy what is new. Changes none of the person's files or branches.
#[tauri::command(async)]
fn check_online(store: Store<'_>, folder: &Path) -> Result<()> {
    open(folder)?.check_online(&**store)
}

/// Copies an online project to this computer, and returns its folder.
#[tauri::command(async)]
fn clone_project(
    store: Store<'_>,
    desk: State<'_, Arc<ActionDesk>>,
    address: &str,
    parent: &Path,
    account: Option<String>,
) -> Result<PathBuf> {
    let access = account.as_deref().map(|id| store.access(id)).transpose()?;
    let folder = account::clone(&git()?, address, parent, access.as_ref())?;
    if account.is_some() {
        // Choosing the account and pressing Download approved exactly this.
        let action = Action::UseAccount { id: account };
        let proposal = desk.propose(open(&folder)?, Requester::Person, action)?;
        desk.approve(proposal.id)?;
    }
    Ok(folder)
}

/// Starts using Git in an ordinary folder.
#[tauri::command(async)]
fn start_project(folder: &Path) -> Result<()> {
    Repository::create(&git()?, folder)
}

#[tauri::command(async)]
fn list_accounts(store: Store<'_>) -> Vec<Account> {
    store.list()
}

#[tauri::command(async)]
fn add_account(store: Store<'_>, label: &str, token: &str) -> Result<Account> {
    store.add(label, token)
}

#[tauri::command(async)]
fn update_account(store: Store<'_>, id: &str, details: Details) -> Result<()> {
    store.update(id, details)
}

#[tauri::command(async)]
fn remove_account(store: Store<'_>, id: &str) -> Result<()> {
    store.remove(id)
}

#[tauri::command(async)]
fn who_can_see(store: Store<'_>, address: &str) -> Vec<CanSee> {
    store.who_can_see(address)
}

/// The browser sign-in in progress. Its secret part never reaches the window.
#[derive(Default)]
struct SigningIn(Mutex<Option<SignIn>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SignInCode {
    code: String,
    seconds: u64,
}

#[tauri::command(async)]
fn can_sign_in_with_browser(store: Store<'_>) -> bool {
    store.github().has_browser_sign_in()
}

#[tauri::command(async)]
fn start_sign_in(store: Store<'_>, signing_in: State<'_, SigningIn>) -> Result<SignInCode> {
    let started = store.github().start_sign_in()?;
    let code = SignInCode { code: started.user_code.clone(), seconds: started.interval };
    *signing_in.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(started);
    Ok(code)
}

/// Returns the account once the person has finished in the browser.
#[tauri::command(async)]
fn check_sign_in(
    store: Store<'_>,
    signing_in: State<'_, SigningIn>,
    label: &str,
) -> Result<Option<Account>> {
    let started = signing_in.0.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let Some(started) = started else { return Ok(None) };
    match store.github().check_sign_in(&started)? {
        SignInProgress::Waiting { .. } => Ok(None),
        SignInProgress::Done { token } => store.add(label, &token).map(Some),
    }
}

/// Web pages that the window may open. It can't ask for any others.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Page {
    GetGit,
    Tokens,
    SignIn,
    GetOllama,
}

#[tauri::command(async)]
fn open_page(page: Page) -> Result<()> {
    let address = match page {
        Page::GetGit => "https://git-scm.com/downloads",
        Page::Tokens => {
            "https://github.com/settings/tokens/new?scopes=repo,workflow&description=Branchboard"
        }
        Page::SignIn => "https://github.com/login/device",
        Page::GetOllama => "https://ollama.com/download",
    };
    tauri_plugin_opener::open_url(address, None::<&str>).map_err(|error| not_opened(&error))
}

/// Shows a project's folder in Finder, File Explorer or the like.
#[tauri::command(async)]
fn show_folder(folder: &Path) -> Result<()> {
    let folder = open(folder)?.overview()?.folder;
    tauri_plugin_opener::reveal_item_in_dir(folder).map_err(|error| not_opened(&error))
}

fn not_opened(error: &tauri_plugin_opener::Error) -> Error {
    Error::new(ErrorKind::FolderUnavailable, "This computer could not open it.")
        .with_detail(&error.to_string())
}

fn with_commands<R: Runtime>(builder: Builder<R>) -> Builder<R> {
    builder
        .manage(Watching::default())
        .manage(SigningIn::default())
        .manage(OnScreen::default())
        .manage(Terminals::default())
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
            cancel_action,
            read_search,
            lost_work,
            read_origins,
            file_history,
            version_marks,
            list_waiting,
            agent_status,
            connect_agent,
            disconnect_agents,
            renew_agent_code,
            copy_agent_setup,
            installed_agents,
            start_agent,
            type_to_agent,
            resize_agent,
            stop_agent,
            read_news,
            mark_seen,
            clash_alerts,
            review_branch,
            list_keys,
            add_key,
            update_key,
            choose_key,
            remove_key,
            list_models,
            start_question,
            send_question,
            follow_up,
            end_conversation,
            propose_suggestion,
            open_practice,
            list_labels,
            set_label,
            read_clash,
            ignore_rules,
            ignore_suggestions,
            why_hidden,
            read_identity,
            check_online,
            clone_project,
            start_project,
            list_accounts,
            add_account,
            update_account,
            remove_account,
            who_can_see,
            can_sign_in_with_browser,
            start_sign_in,
            check_sign_in,
            open_page,
            show_folder,
        ])
}

pub fn run() {
    with_commands(Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let folder = app.path().app_data_dir()?;
            let github = GitHub::new(GITHUB_CLIENT_ID);
            let file = folder.join("accounts.json");
            let accounts =
                Arc::new(AccountStore::open(file, Box::new(Keychain::new("github")), github)?);
            let desk = ActionDesk::with_log(folder.join("done.json"));
            let desk = Arc::new(desk.with_accounts(accounts.clone()));
            app.manage(desk.clone());
            app.manage(accounts);
            let vault = Box::new(Keychain::new("ai"));
            let keys = KeyStore::open(folder.join("keys.json"), vault, Endpoints::default())?;
            let keys = Arc::new(keys);
            app.manage(Assistant::new(keys.clone()));
            app.manage(keys);
            let labels = Arc::new(Labels::open(folder.join("labels.json")));
            app.manage(labels.clone());
            app.manage(Seen::open(folder.join("seen.json")));

            let (window, offering) = (app.handle().clone(), app.handle().clone());
            let access = Access {
                desk,
                labels,
                on_screen: app.state::<OnScreen>().inner().clone(),
                offered: Box::new(move |folder, message| {
                    let offer = serde_json::json!({ "folder": folder, "message": message });
                    let _ = offering.emit("message-offered", offer);
                }),
                asked: Box::new(move || {
                    let _ = window.emit("agent-asked", ());
                    if let Some(window) = window.get_webview_window("main") {
                        let _ =
                            window.request_user_attention(Some(UserAttentionType::Informational));
                    }
                }),
            };
            let vault = Box::new(Keychain::new("agents"));
            app.manage(Agents::new(folder.join("agents.json"), vault, access));
            let app = app.handle().clone();
            // The keychain may ask the person something, which must not hold up the window.
            std::thread::spawn(move || app.state::<Agents>().resume());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the app window could not be started")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                app.state::<Terminals>().stop_all();
            }
        });
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use branchboard_testkit::TestRepo;
    use serde_json::{Value, json};
    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
    use tauri::webview::InvokeRequest;

    /// Sends the same messages as `src/api.ts`, and checks the answers it relies on.
    #[test]
    fn window_and_core_understand_each_other() {
        let app = super::with_commands(mock_builder())
            .manage(std::sync::Arc::new(super::ActionDesk::default()))
            .build(mock_context(noop_assets()))
            .unwrap();
        let window =
            tauri::WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap();
        let send = |command: &str, body: Value| -> Result<Value, Value> {
            let origin = if cfg!(windows) { "http://tauri.localhost" } else { "tauri://localhost" };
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
        let proposal =
            send("propose_action", json!({ "folder": folder, "action": action })).unwrap();
        assert_eq!(proposal["requester"], json!({ "kind": "person" }));
        assert_eq!(proposal["preview"]["canUndo"], true);
        assert!(proposal["preview"]["whatHappens"].is_array());
        assert!(proposal["preview"]["gitCommands"].is_array());

        let outcome =
            send("approve_action", json!({ "id": proposal["id"], "sure": false })).unwrap();
        let undo =
            send("propose_undo", json!({ "folder": folder, "undoId": outcome["undoId"] })).unwrap();
        send("cancel_action", json!({ "id": undo["id"] })).unwrap();
        let error = send("approve_action", json!({ "id": undo["id"], "sure": false })).unwrap_err();
        assert_eq!(error["kind"], "unknownProposal");
        assert!(error["message"].is_string());
        assert_eq!(repo.git(&["branch", "--list", "idea"]).trim(), "idea");
    }

    /// The window calls commands by name, so nothing else would notice a missing one.
    #[test]
    fn every_command_the_window_uses_exists() {
        let quoted_after = |text: &str, marker: &str| -> BTreeSet<String> {
            let parts = text.split(marker).skip(1);
            parts
                .filter_map(|part| Some(part.split_once('"')?.1.split_once('"')?.0.into()))
                .collect()
        };
        let used = quoted_after(include_str!("../../src/api.ts"), "invoke<");
        let source = include_str!("lib.rs");
        let list = source.split_once("generate_handler![").unwrap().1.split_once(']').unwrap().0;
        let offered = list.split(',').map(|name| name.trim().to_owned());
        assert_eq!(used, offered.filter(|name| !name.is_empty()).collect());
    }
}
