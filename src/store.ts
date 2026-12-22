import { create } from "zustand";
import * as api from "./api";
import type { Action, AppError, GitVersion, Outcome, Overview, Proposal } from "./api";

type State = {
  git: GitVersion | null;
  project: Overview | null;
  /** The full name of the branch being looked at, or null for the open one. */
  viewing: string | null;
  tab: Tab;
  /** Waiting for the person to approve or cancel. */
  proposal: Proposal | null;
  outcome: Outcome | null;
  error: AppError | null;
  /** Why the screen may be out of date, if live updates stopped. */
  stale: string | null;
  busy: boolean;
  /** Whether safety copies are made by themselves. */
  snapshots: boolean;

  checkGit: () => Promise<void>;
  chooseProject: () => Promise<void>;
  openProject: (folder: string) => Promise<void>;
  refresh: () => Promise<void>;
  /** Refreshes quietly, without touching messages or buttons. */
  sync: () => Promise<void>;
  setSnapshots: (on: boolean) => Promise<void>;
  closeProject: () => void;
  view: (branch: string | null) => void;
  show: (tab: Tab) => void;
  propose: (action: Action) => Promise<void>;
  undo: (undoId: number) => Promise<void>;
  approve: () => Promise<void>;
  cancel: () => Promise<void>;
};

export type Tab = "now" | "files" | "history" | "compare" | "safety";

const SNAPSHOTS_OFF = "snapshots-off";

export const useStore = create<State>()((set, get) => {
  let syncing = false;
  let syncAgain = false;

  /** Runs one step at a time, and turns any failure into something the person can read. */
  async function attempt(step: () => Promise<Partial<State>>) {
    if (get().busy) return;
    set({ busy: true, error: null, outcome: null });
    try {
      set(await step());
    } catch (error) {
      set({ error: api.toAppError(error) });
    } finally {
      set({ busy: false });
    }
  }

  async function load(folder: string): Promise<Partial<State>> {
    const project = await api.readProject(folder);
    let stale: string | null = null;
    try {
      await api.watchProject(project.folder, get().snapshots);
    } catch (error) {
      stale = api.toAppError(error).message;
    }
    return { project, stale, viewing: null };
  }

  return {
    git: null,
    project: null,
    viewing: null,
    tab: "now",
    proposal: null,
    outcome: null,
    error: null,
    stale: null,
    busy: false,
    snapshots: localStorage.getItem(SNAPSHOTS_OFF) === null,

    checkGit: () => attempt(async () => ({ git: await api.checkGit() })),
    chooseProject: () =>
      attempt(async () => {
        const folder = await api.chooseFolder();
        return folder ? load(folder) : {};
      }),
    openProject: (folder) => attempt(() => load(folder)),
    refresh: () =>
      attempt(async () => {
        const { project, viewing } = get();
        return project ? { ...(await load(project.folder)), viewing } : {};
      }),
    sync: async () => {
      const folder = get().project?.folder;
      if (!folder) return;
      if (syncing) {
        syncAgain = true;
        return;
      }
      syncing = true;
      try {
        const project = await api.readProject(folder);
        // The person may have moved to another project in the meantime.
        if (get().project?.folder === folder) set({ project, stale: null });
      } catch (error) {
        if (get().project?.folder === folder) set({ stale: api.toAppError(error).message });
      } finally {
        syncing = false;
        if (syncAgain) {
          syncAgain = false;
          void get().sync();
        }
      }
    },
    setSnapshots: async (snapshots) => {
      if (snapshots) localStorage.removeItem(SNAPSHOTS_OFF);
      else localStorage.setItem(SNAPSHOTS_OFF, "1");
      set({ snapshots });
      await get().refresh();
    },
    closeProject: () => {
      set({ project: null, viewing: null, error: null, outcome: null });
      void api.stopWatching();
    },
    view: (viewing) => set({ viewing, tab: "now" }),
    show: (tab) => set({ tab, viewing: null }),
    propose: (action) =>
      attempt(async () => {
        const { project } = get();
        return project ? { proposal: await api.proposeAction(project.folder, action) } : {};
      }),
    undo: (undoId) =>
      attempt(async () => {
        const { project } = get();
        return project ? { proposal: await api.proposeUndo(project.folder, undoId) } : {};
      }),
    approve: () =>
      attempt(async () => {
        const { proposal } = get();
        if (!proposal) return {};
        // Used up either way: after a failure the person needs a fresh preview.
        set({ proposal: null });
        try {
          return { outcome: await api.approveAction(proposal.id) };
        } finally {
          await get().sync();
        }
      }),
    cancel: () =>
      attempt(async () => {
        const { proposal } = get();
        if (proposal) await api.cancelAction(proposal.id);
        return { proposal: null };
      }),
  };
});
