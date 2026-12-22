/** The only file that talks to the Rust side. Types mirror `crates/core`. */
import { invoke } from "@tauri-apps/api/core";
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
};

export type Action =
  | { type: "createBranch"; name: string; startAt?: string }
  | { type: "switchBranch"; name: string };

export type Preview = {
  title: string;
  whatHappens: string[];
  cautions: string[];
  canUndo: boolean;
  gitArguments: string[];
};

export type Requester = { kind: "person" } | { kind: "assistant" } | { kind: "agent"; name: string };

export type Proposal = { id: number; folder: string; requester: Requester; preview: Preview };

export type Outcome = { message: string; undoId: number | null };

export type AppError = { kind: string; message: string; detail: string | null };

export const checkGit = () => invoke<GitVersion>("check_git");
export const readProject = (folder: string) => invoke<Overview>("read_project", { folder });
export const readCommits = (folder: string, name: string) =>
  invoke<Commit[]>("read_commits", { folder, name });
export const watchProject = (folder: string) => invoke<void>("watch_project", { folder });
export const onProjectChanged = (handler: () => void) => listen("project-changed", handler);
export const proposeAction = (folder: string, action: Action) =>
  invoke<Proposal>("propose_action", { folder, action });
export const proposeUndo = (undoId: number) => invoke<Proposal>("propose_undo", { undoId });
export const approveAction = (id: number) => invoke<Outcome>("approve_action", { id });
export const cancelAction = (id: number) => invoke<void>("cancel_action", { id });

/** Shows the system's folder picker. Returns null if the person closes it. */
export const chooseFolder = () => open({ directory: true, title: "Open a project" });

/** Failures from Rust arrive as an `AppError`; anything else is a fault in the app itself. */
export function toAppError(error: unknown): AppError {
  if (typeof error === "object" && error !== null && "kind" in error && "message" in error) {
    return error as AppError;
  }
  return { kind: "unexpected", message: "Something went wrong in the app.", detail: String(error) };
}
