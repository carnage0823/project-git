import { create } from "zustand";
import * as api from "./api";
import type {
  About,
  AgentProgram,
  KeyList,
  News,
  Account,
  Offer,
  Action,
  AppError,
  GitVersion,
  Outcome,
  Overview,
  Proposal,
} from "./api";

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
  accounts: Account[];
  labels: Record<string, string>;
  keys: KeyList;
  /** Requests from outside agents. */
  waiting: Proposal[];
  news: News | null;
  /** Who answers in the assistant: the chosen key, or an agent inside the window. */
  talker: Talker;
  /** Whether the assistant takes the whole window. */
  wide: boolean;
  managingAgents: boolean;
  managingKeys: boolean;
  /** Set while the assistant is open. Each new question gets a new number. */
  asking: Asking | null;
  /** What was done, for the box on the Now tab. Kept here so that the assistant can fill it in. */
  commitMessage: string;
  /** Waits beside the box if the person has already typed something. */
  offeredMessage: string;
  /** Whether the list of accounts is open. */
  managingAccounts: boolean;
  /** A folder that could be turned into a project, after it failed to open as one. */
  plainFolder: string | null;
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
  startProject: () => Promise<void>;
  openPractice: () => Promise<void>;
  loadWaiting: () => Promise<void>;
  /** Shows an agent's request for approval. */
  review: (proposal: Proposal) => void;
  /** Closes the preview. An agent's request keeps waiting. */
  later: () => void;
  catchUp: () => Promise<void>;
  dismissNews: () => void;
  manageAgents: (open: boolean) => void;
  loadKeys: () => Promise<void>;
  manageKeys: (open: boolean) => void;
  ask: (about: About, question: string, agentQuestion?: string) => void;
  /** The question of a help button has been passed on. */
  asked: () => void;
  closeAssistant: () => void;
  talkTo: (talker: Talker) => void;
  widen: (wide: boolean) => void;
  writeMessage: (commitMessage: string) => void;
  /** An agent wrote a message. Never replaces what the person typed. */
  offerMessage: (offer: Offer) => void;
  reviewSuggestion: (conversation: number) => Promise<void>;
  loadLabels: () => Promise<void>;
  setLabel: (folder: string, label: string) => Promise<void>;
  cloneProject: (address: string, account: string | null) => Promise<void>;
  checkOnline: () => Promise<void>;
  showFolder: (folder: string) => Promise<void>;
  loadAccounts: () => Promise<void>;
  manageAccounts: (open: boolean) => void;
  view: (branch: string | null) => void;
  show: (tab: Tab) => void;
  /** Asks for a preview. `whenDone` runs if the person approves and it succeeds. */
  propose: (action: Action, whenDone?: () => void) => Promise<void>;
  undo: (undoId: number) => Promise<void>;
  approve: (sure: boolean) => Promise<void>;
  cancel: () => Promise<void>;
};

export type Tab = "now" | "files" | "history" | "compare" | "hidden" | "safety" | "more";

type Asking = {
  number: number;
  about: About;
  question: string;
  /** For an agent, if it has to be asked in another way. */
  agentQuestion?: string;
};

export type Talker = "key" | AgentProgram;

const TALKER = "talker";
const SNAPSHOTS_OFF = "snapshots-off";

export const useStore = create<State>()((set, get) => {
  let syncing = false;
  let syncAgain = false;
  let afterApproval: (() => void) | undefined;

  /** Runs one step at a time, and turns any failure into something the person can read. */
  async function attempt(step: () => Promise<Partial<State>>) {
    if (get().busy) return;
    set({ busy: true, error: null, outcome: null, plainFolder: null });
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
    // A message belongs to the project it was written for.
    const commitMessage = get().project?.folder === project.folder ? get().commitMessage : "";
    return { project, stale, viewing: null, commitMessage, offeredMessage: "" };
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
    accounts: [],
    labels: {},
    keys: { keys: [], chosen: null },
    waiting: [],
    news: null,
    talker:
      (["claudeCode", "codex"] as const).find((name) => name === localStorage.getItem(TALKER)) ??
      "key",
    wide: false,
    managingAgents: false,
    managingKeys: false,
    asking: null,
    commitMessage: "",
    offeredMessage: "",
    managingAccounts: false,
    plainFolder: null,
    snapshots: localStorage.getItem(SNAPSHOTS_OFF) === null,

    checkGit: () => attempt(async () => ({ git: await api.checkGit() })),
    chooseProject: () =>
      attempt(async () => {
        const folder = await api.chooseFolder("Open a project");
        if (!folder) return {};
        try {
          return await load(folder);
        } catch (error) {
          if (api.toAppError(error).kind === "notARepository") set({ plainFolder: folder });
          throw error;
        }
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
        void get().loadWaiting();
        // Changes that happen while the window is in use are not news.
        if (document.hasFocus()) void api.markSeen(folder).catch(() => {});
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
      set({
        project: null,
        commitMessage: "",
        viewing: null,
        asking: null,
        wide: false,
        waiting: [],
        news: null,
        error: null,
        outcome: null,
      });
      void api.stopWatching();
    },
    openPractice: () => attempt(async () => load(await api.openPractice())),
    loadWaiting: async () => {
      const folder = get().project?.folder;
      if (!folder) return;
      try {
        const waiting = await api.listWaiting(folder);
        if (get().project?.folder === folder) set({ waiting });
      } catch (error) {
        set({ error: api.toAppError(error) });
      }
    },
    review: (proposal) => {
      if (get().busy || get().proposal) return;
      afterApproval = undefined;
      set({ proposal, outcome: null, error: null });
    },
    later: () => {
      if (get().proposal?.requester.kind === "agent") set({ proposal: null });
      else void get().cancel();
    },
    catchUp: async () => {
      const folder = get().project?.folder;
      if (!folder) return;
      try {
        const news = await api.readNews(folder);
        await api.markSeen(folder);
        // Earlier news stays until the person puts it away.
        if (news && get().project?.folder === folder) set({ news });
      } catch {
        // Only a convenience: the project itself is still shown correctly.
      }
    },
    dismissNews: () => set({ news: null }),
    manageAgents: (managingAgents) => set({ managingAgents }),
    loadKeys: async () => {
      try {
        set({ keys: await api.listKeys() });
      } catch (error) {
        set({ error: api.toAppError(error) });
      }
    },
    manageKeys: (managingKeys) => set({ managingKeys }),
    ask: (about, question, agentQuestion) =>
      set({
        asking: { number: (get().asking?.number ?? 0) + 1, about, question, agentQuestion },
      }),
    asked: () => {
      const { asking } = get();
      if (asking) set({ asking: { ...asking, question: "" } });
    },
    closeAssistant: () => set({ asking: null, wide: false }),
    talkTo: (talker) => {
      localStorage.setItem(TALKER, talker);
      set({ talker });
    },
    widen: (wide) => set({ wide }),
    writeMessage: (commitMessage) => set({ commitMessage, offeredMessage: "" }),
    offerMessage: ({ folder, message }) => {
      if (get().project?.folder !== folder) return;
      if (get().commitMessage.trim()) set({ offeredMessage: message });
      else get().writeMessage(message);
    },
    reviewSuggestion: (conversation) =>
      attempt(async () => {
        afterApproval = undefined;
        return { proposal: await api.proposeSuggestion(conversation) };
      }),
    loadLabels: async () => {
      try {
        set({ labels: await api.listLabels() });
      } catch (error) {
        set({ error: api.toAppError(error) });
      }
    },
    setLabel: async (folder, label) => {
      try {
        await api.setLabel(folder, label);
      } catch (error) {
        set({ error: api.toAppError(error) });
      }
      await get().loadLabels();
    },
    startProject: async () => {
      const folder = get().plainFolder;
      if (!folder) return;
      await attempt(async () => {
        await api.startProject(folder);
        return load(folder);
      });
    },
    cloneProject: (address, account) =>
      attempt(async () => {
        const parent = await api.chooseFolder("Choose where to put the project");
        return parent ? load(await api.cloneProject(address, parent, account)) : {};
      }),
    checkOnline: () =>
      attempt(async () => {
        const { project, viewing } = get();
        if (!project) return {};
        await api.checkOnline(project.folder);
        return { ...(await load(project.folder)), viewing };
      }),
    showFolder: (folder) =>
      attempt(async () => {
        await api.showFolder(folder);
        return {};
      }),
    loadAccounts: async () => {
      try {
        set({ accounts: await api.listAccounts() });
      } catch (error) {
        set({ error: api.toAppError(error) });
      }
    },
    manageAccounts: (managingAccounts) => set({ managingAccounts }),
    view: (viewing) => set({ viewing, tab: "now" }),
    show: (tab) => set({ tab, viewing: null }),
    propose: (action, whenDone) =>
      attempt(async () => {
        const { project } = get();
        if (!project) return {};
        const proposal = await api.proposeAction(project.folder, action);
        afterApproval = whenDone;
        return { proposal };
      }),
    undo: (undoId) =>
      attempt(async () => {
        const { project } = get();
        afterApproval = undefined;
        return project ? { proposal: await api.proposeUndo(project.folder, undoId) } : {};
      }),
    approve: (sure) =>
      attempt(async () => {
        const { proposal } = get();
        if (!proposal) return {};
        // Used up either way: after a failure the person needs a fresh preview.
        set({ proposal: null });
        try {
          const outcome = await api.approveAction(proposal.id, sure);
          afterApproval?.();
          return { outcome };
        } finally {
          afterApproval = undefined;
          await get().sync();
        }
      }),
    cancel: () =>
      attempt(async () => {
        const { proposal } = get();
        if (proposal) await api.cancelAction(proposal.id);
        void get().loadWaiting();
        return { proposal: null };
      }),
  };
});
