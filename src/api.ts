/** The only file that talks to the Rust side. Types mirror `crates/core`. */
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";

export type GitVersion = { major: number; minor: number };

export type Head =
  | { kind: "branch"; name: string }
  | { kind: "noCommitsYet"; branch: string }
  | { kind: "detached"; commit: string };

export type Upload =
  | { kind: "noRemote" }
  | { kind: "notLinked" }
  | { kind: "gone"; upstream: string }
  | { kind: "linked"; upstream: string; ahead: number; behind: number };

export type ChangeKind = "new" | "edited" | "deleted" | "renamed" | "conflicted";

export type FileChange = {
  path: string;
  previousPath: string | null;
  kind: ChangeKind;
  tracked: boolean;
};

export type Commit = {
  id: string;
  parents: string[];
  author: string;
  time: number;
  message: string;
  labels: string[];
};

export type Branch = {
  name: string;
  fullName: string;
  online: boolean;
  commit: string;
  time: number;
  message: string;
  upload: Upload | null;
  openIn: string | null;
};

export type WorkingFolder = {
  folder: string;
  branch: string | null;
  exists: boolean;
  current: boolean;
  changedFiles: number | null;
};

export type Aside = { id: string; time: number; name: string };

export type Overview = {
  name: string;
  folder: string;
  head: Head;
  upload: Upload;
  unfinished: "merge" | "rebase" | "cherryPick" | "revert" | "bisect" | null;
  shallow: boolean;
  changes: FileChange[];
  commits: Commit[];
  branches: Branch[];
  workingFolders: WorkingFolder[];
  asides: Aside[];
  /** Rises each time the project is read. Added here, not by Rust. */
  readAt: number;
};

export type Entry = {
  name: string;
  path: string;
  kind: "folder" | "file" | "link";
  size: number;
  modified: number | null;
  ignored: boolean;
};

export type FilePreview =
  | { kind: "text"; text: string }
  | { kind: "image"; source: string }
  | { kind: "tooLarge"; size: number }
  | { kind: "binary"; size: number };

export type DiffSource =
  | { kind: "uncommitted" }
  | { kind: "commit"; id: string }
  | { kind: "between"; old: string; new: string };

export type DiffLine = { old: number | null; new: number | null; text: string };

export type FileDiff =
  { kind: "text"; parts: { lines: DiffLine[] }[]; shortened: boolean } | { kind: "binary" };

export type Side = { commit: string; commits: Commit[]; changes: FileChange[] };

export type Comparison = {
  base: string | null;
  ours: Side;
  theirs: Side;
  combining: { kind: "clean" } | { kind: "clashes"; files: string[] } | { kind: "unknown" };
};

export type HistoryQuery = { start: string | null; text: string; skip: number };

export type CommitDetails = { message: string; changes: FileChange[] };

export type Action =
  | { type: "createBranch"; name: string; startAt?: string }
  | { type: "switchBranch"; name: string }
  | { type: "discard"; paths: string[] }
  | { type: "restoreSnapshot"; id: string; paths?: string[] }
  | { type: "useAccount"; id: string | null }
  | { type: "setIdentity"; name: string; email: string }
  | { type: "connect"; address: string }
  | { type: "publish"; account: string; name: string; private: boolean }
  | { type: "commit"; message: string; paths: string[] }
  | { type: "upload" }
  | { type: "uploadBranch" | "updateBranch"; name: string }
  | { type: "getUpdates" }
  | { type: "combine"; branch: string }
  | { type: "finish" }
  | { type: "cancelUnfinished" }
  | { type: "resolveClash"; path: string; keep: Keep }
  | { type: "setAside"; name: string }
  | { type: "bringBack"; id: string }
  | { type: "deleteBranch"; name: string }
  | { type: "hide"; what: Hide[]; who: HideFor; stopTracking: boolean }
  | { type: "removeHideRule"; file: string | null; line: number; text: string }
  | { type: "reverseCommit" | "copyCommit" | "goBackTo" | "openCommit" | "removeAside"; id: string }
  | { type: "changeMessage"; message: string }
  | { type: "addToLastCommit"; paths: string[] }
  | { type: "joinCommits"; first: string; message: string }
  | { type: "moveOnto" | "deleteOnlineBranch"; branch: string }
  | { type: "restoreFile"; id: string; path: string }
  | { type: "renameBranch"; name: string; to: string }
  | { type: "createTag"; name: string; id: string; message: string }
  | { type: "deleteTag" | "uploadTag"; name: string }
  | { type: "addFolder"; branch: string; create: boolean }
  | { type: "removeFolder"; folder: string }
  | { type: "startSearch"; works: string; broken: string }
  | { type: "answerSearch"; verdict: Verdict }
  | { type: "replaceOnline" | "getFullHistory" | "getParts" | "disconnect" };

export type Verdict = "works" | "broken" | "skip";

/** How a search for the commit that broke something is going. */
export type Search = { trying: Commit; stepsLeft: number; found: Commit | null; stuck: boolean };

/** Lines that were last changed by the same commit. */
export type Origin = {
  commit: string | null;
  author: string;
  time: number;
  message: string;
  firstLine: number;
  lines: string[];
};

export type VersionMark = { name: string; commit: string; time: number; message: string };

export type Keep = { kind: "ours" } | { kind: "theirs" } | { kind: "text"; text: string };

export type Clash = {
  oursName: string;
  theirsName: string;
  ours: string | null;
  theirs: string | null;
  current: string | null;
  binary: boolean;
};

export type Hide =
  | { kind: "file"; path: string }
  | { kind: "folder"; path: string }
  | { kind: "ending"; ending: string }
  | { kind: "suggested"; rule: string }
  | { kind: "except"; path: string };

export type HideFor = "everyone" | "me";

export type Rule = { file: string | null; line: number; text: string; hides: number };

export type Reason = { rule: string; file: string; line: number };

export type Suggestion = { rule: string; reason: string };

export type Account = {
  id: string;
  label: string;
  login: string;
  name: string;
  email: string;
  sshKey: string | null;
};

export type AccountDetails = Pick<Account, "label" | "name" | "email" | "sshKey">;

export type Identity = {
  name: string | null;
  email: string | null;
  /** Nobody set these: Git made them up from the names of the user and the computer. */
  guessed: boolean;
  account: string | null;
  address: string | null;
};

export type CanSee = { account: string; allowed: boolean | null };

export type Page = "getGit" | "tokens" | "signIn" | "getOllama";

export type Snapshot = { id: string; time: number; reason: string; branch: string };

/** Something that was done through this app. */
export type Done = {
  id: number;
  time: number;
  message: string;
  undone: boolean;
  canUndo: boolean;
};

export type Preview = {
  title: string;
  whatHappens: string[];
  cautions: string[];
  canUndo: boolean;
  /** Something could be lost for good, so the person confirms twice. */
  danger: boolean;
  gitCommands: string[];
};

export type Requester =
  { kind: "person" } | { kind: "assistant" } | { kind: "agent"; name: string };

export type Proposal = { id: number; folder: string; requester: Requester; preview: Preview };

export type Outcome = { message: string; undoId: number | null };

export type AppError = { kind: string; message: string; detail: string | null };

export const checkGit = () => invoke<GitVersion>("check_git");
type OverviewFromRust = Omit<Overview, "readAt">;

let reads = 0;
export const readProject = async (folder: string): Promise<Overview> => ({
  ...(await invoke<OverviewFromRust>("read_project", { folder })),
  readAt: ++reads,
});
export const readCommits = (folder: string, name: string) =>
  invoke<Commit[]>("read_commits", { folder, name });
export const listFolder = (folder: string, path: string) =>
  invoke<Entry[]>("list_folder", { folder, path });
export const previewFile = (folder: string, path: string) =>
  invoke<FilePreview>("preview_file", { folder, path });
export const findFiles = (folder: string, text: string) =>
  invoke<string[]>("find_files", { folder, text });
export const readDiff = (folder: string, source: DiffSource, change: FileChange) =>
  invoke<FileDiff>("read_diff", { folder, source, change });
export const readHistory = (folder: string, query: HistoryQuery) =>
  invoke<Commit[]>("read_history", { folder, query });
export const readCommit = (folder: string, id: string) =>
  invoke<CommitDetails>("read_commit", { folder, id });
export const compare = (folder: string, ours: string, theirs: string) =>
  invoke<Comparison>("compare", { folder, ours, theirs });
export const watchProject = (folder: string, snapshots: boolean) =>
  invoke<void>("watch_project", { folder, snapshots });
export const stopWatching = () => invoke<void>("stop_watching");
export const listSnapshots = (folder: string) => invoke<Snapshot[]>("list_snapshots", { folder });
export const listDone = (folder: string) => invoke<Done[]>("list_done", { folder });
export const onProjectChanged = (handler: () => void) => listen("project-changed", handler);
export const onSnapshotFailed = (handler: (error: AppError) => void) =>
  listen<AppError>("snapshot-failed", ({ payload }) => handler(payload));
export const proposeAction = (folder: string, action: Action) =>
  invoke<Proposal>("propose_action", { folder, action });
export const proposeUndo = (folder: string, undoId: number) =>
  invoke<Proposal>("propose_undo", { folder, undoId });
export const approveAction = (id: number, sure: boolean) =>
  invoke<Outcome>("approve_action", { id, sure });

export const readSearch = (folder: string) => invoke<Search | null>("read_search", { folder });
export const lostWork = (folder: string) => invoke<Commit[]>("lost_work", { folder });
export const readOrigins = (folder: string, path: string) =>
  invoke<Origin[]>("read_origins", { folder, path });
export const fileHistory = (folder: string, path: string) =>
  invoke<Commit[]>("file_history", { folder, path });
export const versionMarks = (folder: string) => invoke<VersionMark[]>("version_marks", { folder });
export const cancelAction = (id: number) => invoke<void>("cancel_action", { id });

/** Requests from outside agents that wait for the person. */
export const listWaiting = (folder: string) => invoke<Proposal[]>("list_waiting", { folder });
/** A commit message that an agent wrote for the box on the Now tab. */
export type Offer = { folder: string; message: string };
export const onMessageOffered = (handler: (offer: Offer) => void) =>
  listen<Offer>("message-offered", (event) => handler(event.payload));
export const onAgentAsked = (handler: () => void) => listen("agent-asked", handler);

export type AgentKind = "claudeCode" | "codex" | "other";
export type AgentStatus = {
  on: boolean;
  problem: AppError | null;
  /** The agents that this app has set up. */
  connected: AgentProgram[];
};

export const agentStatus = () => invoke<AgentStatus>("agent_status");
export const connectAgent = (program: AgentProgram) => invoke<void>("connect_agent", { program });
export const disconnectAgents = () => invoke<void>("disconnect_agents");
export const renewAgentCode = () => invoke<void>("renew_agent_code");

/** An agent that can run inside the window. */
export type AgentProgram = "claudeCode" | "codex";
type Size = { rows: number; cols: number };

export const installedAgents = () => invoke<AgentProgram[]>("installed_agents");

/** `show` gets what the agent prints, then nothing at all once it has ended. */
export const startAgent = (
  folder: string,
  program: AgentProgram,
  resume: boolean,
  question: string | undefined,
  size: Size,
  show: (bytes: ArrayBuffer) => void,
) => {
  const output = new Channel<ArrayBuffer>(show);
  return invoke<number>("start_agent", { folder, program, resume, question, size, output });
};
export const typeToAgent = (id: number, text: string) =>
  invoke<void>("type_to_agent", { id, text });
export const resizeAgent = (id: number, size: Size) => invoke<void>("resize_agent", { id, size });
export const stopAgent = (id: number) => invoke<void>("stop_agent", { id });

export const copyAgentSetup = (kind: AgentKind) => invoke<void>("copy_agent_setup", { kind });

export type BranchNews = {
  name: string;
  openIn: string | null;
  what:
    | { kind: "new"; commits: Commit[] }
    | { kind: "moved"; commits: Commit[]; rewritten: boolean }
    | { kind: "deleted" };
};
export type News = { since: number; branches: BranchNews[] };

/** What happened since the person last looked, or null if nothing did. */
export const readNews = (folder: string) => invoke<News | null>("read_news", { folder });
export const markSeen = (folder: string) => invoke<void>("mark_seen", { folder });

export type ClashAlert = { one: string; other: string; committed: boolean; files: string[] };
export const clashAlerts = (folder: string) => invoke<ClashAlert[]>("clash_alerts", { folder });

export type Review = {
  base: string | null;
  commit: string;
  commits: number;
  changes: FileChange[];
  combining: Comparison["combining"];
  worries: string[];
};
export const reviewBranch = (folder: string, branch: string) =>
  invoke<Review>("review_branch", { folder, branch });

/** `local` is Ollama on this computer, which needs no key. */
export type Provider = "anthropic" | "openAi" | "gemini" | "local";

export type AiKey = { id: string; label: string; provider: Provider; model: string };

export type KeyList = { keys: AiKey[]; chosen: string | null };

export type About =
  | { kind: "project" }
  | { kind: "changes"; paths: string[] }
  | { kind: "commit"; id: string }
  | { kind: "clash"; path: string }
  | { kind: "files"; paths: string[] }
  | { kind: "branch"; name: string };

/** Exactly what will be sent to the AI provider. */
export type Draft = {
  id: number;
  key: AiKey;
  parts: { name: string; text: string; hidden: number; shortened: boolean }[];
  leftOut: string[];
  question: string;
};

export type Reply = {
  text: string;
  sources: string[];
  hasAction: boolean;
  /** The message, if it suggests a commit. */
  message: string | null;
};

export const listKeys = () => invoke<KeyList>("list_keys");
export const addKey = (label: string, provider: Provider | null, secret: string) =>
  invoke<AiKey>("add_key", { label, provider, secret });
export const updateKey = (id: string, label: string, model: string) =>
  invoke<void>("update_key", { id, label, model });
export const chooseKey = (id: string) => invoke<void>("choose_key", { id });
export const removeKey = (id: string) => invoke<void>("remove_key", { id });
export const listModels = (id: string) => invoke<string[]>("list_models", { id });

/** Prepares a question and returns what would be sent. Sends nothing yet. */
export const startQuestion = (folder: string, about: About, question: string) =>
  invoke<Draft>("start_question", { folder, about, question });
export const sendQuestion = (id: number) => invoke<Reply>("send_question", { id });
export const followUp = (id: number, question: string) =>
  invoke<Reply>("follow_up", { id, question });
export const endConversation = (id: number) => invoke<void>("end_conversation", { id });
/** Turns the assistant's latest suggestion into a preview to approve. */
export const proposeSuggestion = (id: number) => invoke<Proposal>("propose_suggestion", { id });

export const openPractice = () => invoke<string>("open_practice");
/** Labels by working folder. */
export const listLabels = () => invoke<Record<string, string>>("list_labels");
export const setLabel = (folder: string, label: string) =>
  invoke<void>("set_label", { folder, label });

export const readClash = (folder: string, path: string) =>
  invoke<Clash>("read_clash", { folder, path });
export const ignoreRules = (folder: string) => invoke<Rule[]>("ignore_rules", { folder });
export const ignoreSuggestions = (folder: string) =>
  invoke<Suggestion[]>("ignore_suggestions", { folder });
export const whyHidden = (folder: string, path: string) =>
  invoke<Reason | null>("why_hidden", { folder, path });

export const readIdentity = (folder: string) => invoke<Identity>("read_identity", { folder });
export const checkOnline = (folder: string) => invoke<void>("check_online", { folder });
export const cloneProject = (address: string, parent: string, account: string | null) =>
  invoke<string>("clone_project", { address, parent, account });
export const startProject = (folder: string) => invoke<void>("start_project", { folder });

export const listAccounts = () => invoke<Account[]>("list_accounts");
export const addAccount = (label: string, token: string) =>
  invoke<Account>("add_account", { label, token });
export const updateAccount = (id: string, details: AccountDetails) =>
  invoke<void>("update_account", { id, details });
export const removeAccount = (id: string) => invoke<void>("remove_account", { id });
export const whoCanSee = (address: string) => invoke<CanSee[]>("who_can_see", { address });
export const canSignInWithBrowser = () => invoke<boolean>("can_sign_in_with_browser");
export const startSignIn = () => invoke<{ code: string; seconds: number }>("start_sign_in");
export const checkSignIn = (label: string) => invoke<Account | null>("check_sign_in", { label });

export const openPage = (page: Page) => invoke<void>("open_page", { page });
export const showFolder = (folder: string) => invoke<void>("show_folder", { folder });

/** Shows the system's folder picker. Returns null if the person closes it. */
export const chooseFolder = (title: string) => open({ directory: true, title });
export const chooseFile = (title: string) => open({ title });

/** Failures from Rust arrive as an `AppError`; anything else is a fault in the app itself. */
export function toAppError(error: unknown): AppError {
  if (typeof error === "object" && error !== null && "kind" in error && "message" in error) {
    return error as AppError;
  }
  return { kind: "unexpected", message: "Something went wrong in the app.", detail: String(error) };
}
