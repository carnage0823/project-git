import { create } from "zustand";
import * as api from "./api";
import type { Action, AppError, GitVersion, Outcome, Proposal, RepositoryInfo } from "./api";

type State = {
  git: GitVersion | null;
  repository: RepositoryInfo | null;
  /** Waiting for the person to approve or cancel. */
  proposal: Proposal | null;
  outcome: Outcome | null;
  error: AppError | null;
  busy: boolean;

  checkGit: () => Promise<void>;
  chooseRepository: () => Promise<void>;
  refresh: () => Promise<void>;
  closeRepository: () => void;
  propose: (action: Action) => Promise<void>;
  undo: (undoId: number) => Promise<void>;
  approve: () => Promise<void>;
  cancel: () => Promise<void>;
};

export const useStore = create<State>()((set, get) => {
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

  return {
    git: null,
    repository: null,
    proposal: null,
    outcome: null,
    error: null,
    busy: false,

    checkGit: () => attempt(async () => ({ git: await api.checkGit() })),
    chooseRepository: () =>
      attempt(async () => {
        const folder = await api.chooseFolder();
        return folder ? { repository: await api.openRepository(folder) } : {};
      }),
    refresh: () =>
      attempt(async () => {
        const { repository } = get();
        return repository ? { repository: await api.openRepository(repository.folder) } : {};
      }),
    closeRepository: () => set({ repository: null, error: null, outcome: null }),
    propose: (action) =>
      attempt(async () => {
        const { repository } = get();
        return repository ? { proposal: await api.proposeAction(repository.folder, action) } : {};
      }),
    undo: (undoId) => attempt(async () => ({ proposal: await api.proposeUndo(undoId) })),
    approve: () =>
      attempt(async () => {
        const { proposal } = get();
        if (!proposal) return {};
        // Used up either way: after a failure the person needs a fresh preview.
        set({ proposal: null });
        return { outcome: await api.approveAction(proposal.id) };
      }),
    cancel: () =>
      attempt(async () => {
        const { proposal } = get();
        if (proposal) await api.cancelAction(proposal.id);
        return { proposal: null };
      }),
  };
});
