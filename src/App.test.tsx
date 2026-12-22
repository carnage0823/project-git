import { mockIPC } from "@tauri-apps/api/mocks";
import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import type { Account, Branch, Overview, Proposal } from "./api";
import { App } from "./App";
import axe from "axe-core";
import { useStore } from "./store";
import { ruleText } from "./words";

const proposal: Proposal = {
  id: 7,
  folder: "/work/shop",
  requester: { kind: "person" },
  preview: {
    title: "Create the branch “idea”",
    whatHappens: ["A new branch called “idea” will start from “main”."],
    cautions: [],
    canUndo: true,
    danger: false,
    gitCommands: ["git branch --no-track idea abc"],
  },
};

const branch = (name: string, more: Partial<Branch> = {}): Branch => ({
  name,
  fullName: `refs/heads/${name}`,
  online: false,
  commit: "abc",
  time: 0,
  message: "",
  upload: { kind: "notLinked" },
  openIn: null,
  ...more,
});

const project: Omit<Overview, "readAt"> = {
  name: "shop",
  folder: "/work/shop",
  head: { kind: "branch", name: "main" },
  upload: { kind: "linked", upstream: "origin/main", ahead: 2, behind: 0 },
  unfinished: null,
  shallow: false,
  changes: [{ path: "cart.js", previousPath: null, kind: "edited", tracked: true }],
  commits: [
    { id: "abcdef123", parents: [], author: "Asha", time: 0, message: "Add cart", labels: [] },
  ],
  branches: [branch("idea"), branch("main", { openIn: "/work/shop" })],
  workingFolders: [],
  asides: [],
};

const work: Account = {
  id: "2",
  label: "Work",
  login: "asha-work",
  name: "Asha",
  email: "asha@work.example",
  sshKey: null,
};

let calls: string[];
let answers: Record<string, () => unknown>;

beforeEach(() => {
  useStore.setState(useStore.getInitialState(), true);
  calls = [];
  answers = {
    check_git: () => ({ major: 2, minor: 50 }),
    "plugin:dialog|open": () => "/work/shop",
    read_project: () => project,
    read_commits: () => [],
    watch_project: () => null,
    "plugin:event|listen": () => 1,
    list_accounts: () => [work],
    list_labels: () => ({}),
    list_keys: () => ({ keys: [], chosen: null }),
    installed_agents: () => ["claudeCode"],
    list_waiting: () => [],
    read_news: () => null,
    clash_alerts: () => [],
    review_branch: () => ({
      base: "a1",
      commit: "abc",
      commits: 1,
      changes: [{ path: "package.json", previousPath: null, kind: "edited", tracked: true }],
      combining: { kind: "clean" },
      worries: [],
    }),
    agent_status: () => ({ on: false, problem: null, connected: [] }),
    can_sign_in_with_browser: () => false,
    who_can_see: () => [{ account: "2", allowed: true }],
    read_identity: () => ({
      name: null,
      email: null,
      guessed: true,
      account: null,
      address: "https://github.com/team/shop",
    }),
    propose_action: () => proposal,
    propose_undo: () => ({ ...proposal, id: 8 }),
    approve_action: () => ({ message: "Created the branch “idea”.", undoId: 3 }),
    cancel_action: () => null,
  };
  mockIPC((command) => {
    calls.push(command);
    return answers[command]?.();
  });
});

function fail(kind: string, message: string) {
  return () => {
    throw { kind, message, detail: null };
  };
}

async function openProject() {
  const user = userEvent.setup();
  render(<App />);
  const button = screen.getByRole("button", { name: "Open a project" });
  await expect.poll(() => button).toBeEnabled();
  await user.click(button);
  await screen.findByRole("heading", { name: "main" });
  return user;
}

async function previewBranch() {
  const user = await openProject();
  await user.click(screen.getByRole("button", { name: "New" }));
  await user.type(screen.getByLabelText("Name of the new branch"), "idea{Enter}");
  await screen.findByRole("dialog", { name: proposal.preview.title });
  return user;
}

test("explains what to do when Git is missing", async () => {
  answers.check_git = fail("gitMissing", "Git was not found on this computer.");
  render(<App />);
  expect(await screen.findByRole("alert")).toHaveTextContent("Git was not found");
  expect(screen.queryByRole("button", { name: "Open a project" })).not.toBeInTheDocument();

  answers.check_git = () => ({ major: 2, minor: 50 });
  await userEvent.click(screen.getByRole("button", { name: "Check again" }));
  expect(await screen.findByRole("button", { name: "Open a project" })).toBeEnabled();
});

test("stays on the welcome screen when a folder can't be opened", async () => {
  answers.read_project = fail("notARepository", "This folder isn't a Git project yet.");
  render(<App />);
  const button = screen.getByRole("button", { name: "Open a project" });
  await expect.poll(() => button).toBeEnabled();
  await userEvent.click(button);
  expect(await screen.findByRole("alert")).toHaveTextContent("isn't a Git project");
  expect(button).toBeEnabled();
});

test("carries out an action only after Approve, then offers undo", async () => {
  const user = await previewBranch();
  expect(calls).not.toContain("approve_action");
  expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();

  await user.click(screen.getByRole("button", { name: "Approve" }));
  expect(await screen.findByRole("status")).toHaveTextContent("Created the branch");
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

  await user.click(screen.getByRole("button", { name: "Undo" }));
  await screen.findByRole("dialog");
  expect(calls.filter((call) => call === "approve_action")).toHaveLength(1);
});

test.each(["Cancel", "Escape"])("%s closes the review without doing anything", async (way) => {
  const user = await previewBranch();
  if (way === "Cancel") await user.click(screen.getByRole("button", { name: "Cancel" }));
  else await user.keyboard("{Escape}");
  await expect.poll(() => screen.queryByRole("dialog")).toBeNull();
  expect(calls).toContain("cancel_action");
  expect(calls).not.toContain("approve_action");
});

test("asks for a fresh preview when the project changed in the meantime", async () => {
  const user = await previewBranch();
  answers.approve_action = fail("changedSincePreview", "The project changed.");
  await user.click(screen.getByRole("button", { name: "Approve" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("The project changed.");
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
});

test("shows what is happening on the open branch", async () => {
  await openProject();
  expect(screen.getByText("1 file changed. 2 commits not uploaded.")).toBeVisible();
  expect(screen.getByText("cart.js")).toBeVisible();
  expect(screen.getByText("Add cart")).toBeVisible();
});

test("opens a changed file to show its lines", async () => {
  answers.read_diff = () => ({
    kind: "text",
    shortened: false,
    parts: [
      {
        lines: [
          { old: 1, new: null, text: "before()" },
          { old: null, new: 1, text: "after()" },
        ],
      },
    ],
  });
  const user = await openProject();
  await user.click(screen.getByRole("button", { name: /^Edited\s*cart\.js/ }));
  expect(await screen.findByRole("row", { name: /Removed before\(\)/ })).toBeVisible();
  expect(screen.getByRole("row", { name: /Added after\(\)/ })).toBeVisible();
});

test("browses files and hides ignored ones at first", async () => {
  const entry = { size: 3, modified: 0, ignored: false };
  answers.list_folder = () => [
    { ...entry, name: "cart.js", path: "cart.js", kind: "file" },
    { ...entry, name: ".env", path: ".env", kind: "file", ignored: true },
  ];
  // What looks like HTML in a file must stay plain text.
  answers.preview_file = () => ({ kind: "text", text: 'const x = "<img src=x>";' });
  const user = await openProject();
  await user.click(screen.getByRole("button", { name: "Files" }));
  await user.click(await screen.findByRole("button", { name: /cart\.js.*Edited/ }));
  expect(await screen.findByText(/<img src=x>/)).toBeVisible();
  expect(document.querySelector("img")).toBeNull();

  expect(screen.queryByText(".env")).not.toBeInTheDocument();
  await user.click(screen.getByLabelText("Show files hidden from Git"));
  expect(screen.getByText(".env")).toBeVisible();
});

test("compares two branches and names the files that clash", async () => {
  const side = { commit: "abc", commits: project.commits, changes: project.changes };
  answers.compare = () => ({
    base: "000",
    ours: side,
    theirs: side,
    combining: { kind: "clashes", files: ["cart.js"] },
  });
  const user = await openProject();
  await user.click(screen.getByRole("button", { name: "Compare" }));
  expect(await screen.findByText(/needs your decision/)).toHaveTextContent("cart.js");
  expect(screen.getByRole("heading", { name: "Only on idea" })).toBeVisible();
});

test("lists safety copies and brings one file back", async () => {
  answers.list_done = () => [
    { id: 4, time: 0, message: "Discarded the changes.", undone: false, canUndo: true },
    { id: 3, time: 0, message: "Created the branch “x”.", undone: true, canUndo: false },
  ];
  answers.list_snapshots = () => [
    { id: "s1", time: 0, reason: "Before: Discard changes", branch: "main" },
  ];
  answers.read_commit = () => ({ message: "", changes: project.changes });
  answers.read_diff = () => ({ kind: "binary" });
  const user = await openProject();
  await user.click(screen.getByRole("button", { name: "Safety" }));
  expect(await screen.findByText("Already undone")).toBeVisible();
  expect(screen.getAllByRole("button", { name: "Undo" })).toHaveLength(1);
  expect(screen.queryByRole("checkbox")).toBeNull();

  await user.click(screen.getByRole("button", { name: /Before: Discard changes/ }));
  await user.click(await screen.findByRole("button", { name: /cart\.js/ }));
  await user.click(screen.getByRole("button", { name: "Bring back this file" }));
  await screen.findByRole("dialog");
  expect(calls).not.toContain("approve_action");
});

test("suggests the account that can see the project", async () => {
  const user = await openProject();
  await user.click(await screen.findByRole("button", { name: "Change" }));
  expect(await screen.findByText("Can see this project")).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Use Work" }));
  await screen.findByRole("dialog");
  expect(calls).not.toContain("approve_action");
});

test("signs in with a token and forgets what was typed", async () => {
  render(<App />);
  await userEvent.click(screen.getByRole("button", { name: "GitHub accounts" }));
  const token = await screen.findByLabelText("GitHub token");
  expect(token).toHaveAttribute("type", "password");
  answers.add_account = fail("signedOut", "GitHub did not accept this sign-in.");
  await userEvent.type(token, "ghp_wrong{Enter}");
  expect(await screen.findByRole("alert")).toHaveTextContent("did not accept");

  answers.add_account = () => work;
  await userEvent.click(screen.getByRole("button", { name: "Sign in" }));
  await expect.poll(() => token).toHaveValue("");
});

test("offers to start using Git in a plain folder", async () => {
  answers.read_project = fail("notARepository", "This folder isn't a Git project yet.");
  render(<App />);
  const button = screen.getByRole("button", { name: "Open a project" });
  await expect.poll(() => button).toBeEnabled();
  await userEvent.click(button);
  const start = await screen.findByRole("button", { name: "Start using Git here" });
  expect(calls).not.toContain("start_project");
  answers.start_project = () => null;
  answers.read_project = () => project;
  await userEvent.click(start);
  await screen.findByRole("heading", { name: "main" });
});

test("commits the chosen files and clears the message only when done", async () => {
  let asked: unknown;
  answers.why_hidden = () => null;
  answers.read_project = () => ({
    ...project,
    changes: [
      ...project.changes,
      { path: "b.js", previousPath: null, kind: "new", tracked: false },
    ],
  });
  mockIPC((command, payload) => {
    calls.push(command);
    if (command === "propose_action") asked = payload;
    return answers[command]?.();
  });
  const user = await openProject();
  await user.click(screen.getByLabelText("Include b.js"));
  const message = screen.getByLabelText("What did you change?");
  await user.type(message, "Fix cart");
  await user.click(screen.getByRole("button", { name: "Commit 1 file" }));
  await screen.findByRole("dialog");
  expect(asked).toMatchObject({
    action: { type: "commit", message: "Fix cart", paths: ["cart.js"] },
  });
  expect(message).toHaveValue("Fix cart");
  await user.click(screen.getByRole("button", { name: "Approve" }));
  await expect.poll(() => message).toHaveValue("");
});

test("saves a clash only after every place is decided", async () => {
  answers.read_project = () => ({
    ...project,
    unfinished: "merge",
    changes: [{ path: "cart.js", previousPath: null, kind: "conflicted", tracked: true }],
  });
  answers.read_clash = () => ({
    oursName: "main",
    theirsName: "idea",
    ours: "a",
    theirs: null,
    current: "<<<<<<< HEAD\na\n=======\nb\n>>>>>>> idea\n",
    binary: false,
  });
  const user = await openProject();
  expect(screen.getByRole("button", { name: "Finish" })).toBeDisabled();
  await user.click(screen.getByRole("button", { name: /^Clash\s*cart\.js/ }));
  expect(await screen.findByRole("button", { name: "Delete it, as in idea" })).toBeVisible();
  const save = screen.getByRole("button", { name: "Save this file" });
  expect(save).toBeDisabled();
  await user.click(screen.getByLabelText("Both, one after the other"));
  expect(save).toBeEnabled();
});

test("every tab can be used with a screen reader", async () => {
  Object.assign(answers, {
    list_folder: () => [],
    read_history: () => project.commits,
    ignore_rules: () => [{ file: ".gitignore", line: 1, text: "*.log", hides: 1 }],
    ignore_suggestions: () => [],
    list_snapshots: () => [],
    list_done: () => [],
    compare: () => ({
      base: "0",
      ours: { commit: "a", commits: project.commits, changes: project.changes },
      theirs: { commit: "b", commits: [], changes: [] },
      combining: { kind: "clean" },
    }),
  });
  const user = await openProject();
  for (const tab of ["Now", "Files", "History", "Compare", "Hidden", "Safety", "More"]) {
    await user.click(screen.getByRole("button", { name: tab }));
    expect(await screen.findAllByRole("heading", { level: 1 })).toHaveLength(1);
    // The simulated browser has no layout, so contrast can't be checked here.
    const { violations } = await axe.run(document, {
      rules: {
        "color-contrast": { enabled: false },
        // These come from index.html, which the test does not load.
        "document-title": { enabled: false },
        "html-has-lang": { enabled: false },
      },
    });
    expect(violations.map(({ id }) => `${tab}: ${id}`)).toEqual([]);
  }
});

test("the assistant shows what it will send, and its suggestion still needs approval", async () => {
  const key = { id: "k", label: "Work", provider: "anthropic", model: "claude-opus-5-6" };
  Object.assign(answers, {
    list_keys: () => ({ keys: [key], chosen: "k" }),
    start_question: () => ({
      id: 1,
      key,
      parts: [{ name: "cart.js", text: "key = [hidden secret]", hidden: 1, shortened: false }],
      leftOut: [".env"],
      question: "Suggest a commit",
    }),
    send_question: () => ({
      text: "You fixed totals.",
      sources: ["cart.js"],
      hasAction: true,
      message: "Fix totals",
    }),
    propose_suggestion: () => ({ ...proposal, requester: { kind: "assistant" } }),
  });
  const user = await openProject();
  await user.click(await screen.findByRole("button", { name: "Suggest a message" }));
  const sent = await screen.findByRole("region", { name: "What will be sent" });
  expect(sent).toHaveTextContent("Anthropic");
  expect(sent).toHaveTextContent("Left out: .env");
  expect(sent).toHaveTextContent("1 likely password or key replaced");
  expect(calls).not.toContain("send_question");

  await user.click(screen.getByRole("button", { name: "Send" }));
  await user.click(await screen.findByRole("button", { name: "Use this message" }));
  expect(screen.getByLabelText("What did you change?")).toHaveValue("Fix totals");
  await user.click(await screen.findByRole("button", { name: "Look at the suggested step" }));
  expect(await screen.findByRole("dialog")).toHaveTextContent("The AI assistant suggested this.");
  expect(calls).not.toContain("approve_action");
});

test("an agent's message goes into the box, but never over the person's own", async () => {
  const change = { path: "src/a.ts", previousPath: null, kind: "edited", tracked: true };
  answers.read_project = () => ({ ...project, changes: [change] });
  let started: { question?: string; output: { onmessage: (b: ArrayBuffer) => void } } | undefined;
  mockIPC((command, payload) => {
    calls.push(command);
    if (command === "start_agent") started = payload as typeof started;
    return command === "start_agent" ? 5 : answers[command]?.();
  });
  const user = await openProject();
  // Nobody was chosen yet, so the assistant asks who should answer, then passes the question on.
  await user.click(await screen.findByRole("button", { name: "Suggest a message" }));
  await user.click(await screen.findByRole("button", { name: "I already use Claude Code" }));
  await expect.poll(() => started?.question).toMatch(/suggest_commit_message.*src\/a\.ts/);
  expect(calls.filter((name) => name === "start_agent")).toHaveLength(1);

  const box = screen.getByLabelText("What did you change?");
  const { offerMessage } = useStore.getState();
  act(() => offerMessage({ folder: "/another", message: "Not for here" }));
  expect(box).toHaveValue("");
  act(() => offerMessage({ folder: project.folder, message: "Add totals" }));
  expect(box).toHaveValue("Add totals");
  act(() => offerMessage({ folder: project.folder, message: "Add cart totals" }));
  expect(box).toHaveValue("Add totals");
  await user.click(screen.getByRole("button", { name: "Use it instead" }));
  expect(box).toHaveValue("Add cart totals");
  expect(calls).not.toContain("propose_action");
  act(() => started?.output.onmessage(new ArrayBuffer(0)));
});

test("a project that is only on this computer can be put on GitHub", async () => {
  answers.read_project = () => ({ ...project, upload: { kind: "noRemote" } });
  answers.list_accounts = () => [work, { ...work, id: "77", label: "Home", login: "home" }];
  let asked: unknown;
  mockIPC((command, payload) => {
    if (command === "propose_action") asked = payload;
    return answers[command]?.();
  });
  const user = await openProject();
  await user.click(await screen.findByRole("button", { name: "Put on GitHub" }));
  const form = within(screen.getByRole("form", { name: "Put on GitHub" }));
  // The account is never guessed, and it is private unless the person says otherwise.
  expect(form.getByRole("button", { name: "Preview" })).toBeDisabled();
  await user.selectOptions(screen.getByRole("combobox", { name: "Account" }), "77");
  const { violations } = await axe.run(document.body, {
    rules: { "color-contrast": { enabled: false } },
  });
  expect(violations.map(({ id }) => id)).toEqual([]);
  await user.clear(screen.getByLabelText("Name on GitHub"));
  await user.type(screen.getByLabelText("Name on GitHub"), "shop");
  await user.click(form.getByRole("button", { name: "Preview" }));
  await expect
    .poll(() => asked)
    .toMatchObject({ action: { type: "publish", account: "77", name: "shop", private: true } });
});

test("the open branch can be renamed too", async () => {
  let asked: unknown;
  mockIPC((command, payload) => {
    if (command === "propose_action") asked = payload;
    return answers[command]?.();
  });
  const user = await openProject();
  await user.click(await screen.findByRole("button", { name: "Rename" }));
  await user.type(screen.getByLabelText("New name"), "shop{Enter}");
  await expect
    .poll(() => asked)
    .toMatchObject({ action: { type: "renameBranch", name: "main", to: "shop" } });
});

test("the person's own agent answers in the same panel, without a key", async () => {
  const typed: unknown[] = [];
  const started: unknown[] = [];
  let output: { onmessage: (bytes: ArrayBuffer) => void } | undefined;
  mockIPC((command, payload) => {
    calls.push(command);
    if (command === "type_to_agent") typed.push(payload);
    if (command === "start_agent") {
      started.push(payload);
      output = (payload as { output: typeof output }).output;
      expect(payload).toMatchObject({
        folder: project.folder,
        program: "claudeCode",
        resume: false,
      });
      return 5;
    }
    return answers[command]?.();
  });
  const user = await openProject();
  await user.click(await screen.findByRole("button", { name: "Assistant" }));
  const who = await screen.findByRole("combobox", { name: "Who answers" });
  await expect
    .poll(() => screen.getByRole("option", { name: "Codex (not installed)" }))
    .toBeDisabled();
  await user.click(screen.getByRole("button", { name: "I already use Claude Code" }));
  expect(who).toHaveValue("claudeCode");
  // Choosing it starts nothing yet.
  const start = await screen.findByRole("button", { name: "Start Claude Code" });
  expect(calls).not.toContain("start_agent");
  await user.click(start);
  await screen.findByRole("button", { name: "Stop" });

  // Closing the panel leaves it running, and a help button then only types the question.
  await user.click(screen.getByRole("button", { name: "Close the assistant" }));
  await user.click(await screen.findByRole("button", { name: "What next?" }));
  await expect.poll(() => typed.length).toBe(1);
  expect(calls.filter((name) => name === "start_agent")).toHaveLength(1);
  expect(calls).not.toContain("start_question");
  expect(typed).toHaveLength(1);
  expect(JSON.stringify(typed)).not.toMatch(/\\r|\\n/);

  // Once the question shows up in the text box, it is sent.
  const { text } = typed[0] as { text: string };
  output?.onmessage(new TextEncoder().encode(`❯ ${text}`).buffer);
  await expect.poll(() => typed.length).toBe(2);
  expect(typed[1]).toMatchObject({ text: "\r" });

  await user.click(screen.getByRole("button", { name: "Stop" }));
  expect(calls).toContain("stop_agent");
  output?.onmessage(new ArrayBuffer(0));
  expect(await screen.findByText("Claude Code has ended.")).toBeVisible();

  // When it isn't running, one click on a help button starts it with the question.
  await user.click(screen.getByRole("button", { name: "What next?" }));
  await expect.poll(() => started.length).toBe(2);
  expect(started[0]).toMatchObject({ question: undefined });
  expect((started[1] as { question: string }).question).toMatch(/\w+/);
  await screen.findByRole("button", { name: "Stop" });
  expect(started).toHaveLength(2);
  const { violations } = await axe.run(document.body, {
    rules: { "color-contrast": { enabled: false } },
  });
  expect(violations.map(({ id }) => id)).toEqual([]);
});

test("keys and a free AI on this computer are chosen in the same place", async () => {
  const paid = { id: "k", label: "Work", provider: "anthropic", model: "claude-opus-5-6" };
  const own = { id: "o", label: "On this computer", provider: "local", model: "gemma4" };
  let keys = { keys: [paid], chosen: "k" };
  answers.list_keys = () => keys;
  answers.add_key = () => {
    keys = { keys: [paid, own], chosen: "o" };
    return own;
  };
  answers.choose_key = () => {
    keys = { ...keys, chosen: "k" };
  };
  const user = await openProject();
  await user.click(await screen.findByRole("button", { name: "Assistant" }));
  const who = await screen.findByRole("combobox", { name: "Who answers" });
  expect(who).toHaveValue("k");
  await user.selectOptions(who, "add");
  await user.click(await screen.findByRole("button", { name: "Use Ollama" }));
  await expect.poll(() => (who as HTMLSelectElement).value).toBe("o");
  await user.keyboard("{Escape}");
  await user.selectOptions(who, "k");
  await expect.poll(() => (who as HTMLSelectElement).value).toBe("k");
  expect(calls).toContain("choose_key");
});

test("an agent's request waits until the person decides", async () => {
  const request = { ...proposal, id: 9, requester: { kind: "agent", name: "robot" } };
  answers.list_waiting = () => (calls.includes("cancel_action") ? [] : [request]);
  const user = await openProject();
  await user.click(await screen.findByRole("button", { name: "Review" }));
  const dialog = await screen.findByRole("dialog");
  expect(dialog).toHaveTextContent("An outside tool calling itself “robot” asked for this.");
  await user.click(screen.getByRole("button", { name: "Decide later" }));
  expect(calls).not.toContain("cancel_action");
  await user.click(await screen.findByRole("button", { name: "Review" }));
  await user.click(await screen.findByRole("button", { name: "Decline" }));
  await expect.poll(() => screen.queryByRole("button", { name: "Review" })).toBeNull();
  expect(calls).not.toContain("approve_action");
});

test("shows what happened meanwhile, and work that clashes", async () => {
  const [commit] = project.commits;
  answers.list_labels = () => ({ "/work/shop-ai": "Claude" });
  answers.read_project = () => ({
    ...project,
    workingFolders: ["/work/shop", "/work/shop-ai"].map((folder) => ({
      folder,
      branch: "idea",
      exists: true,
      current: folder === "/work/shop",
      changedFiles: 1,
    })),
  });
  answers.read_news = () => ({
    since: 0,
    branches: [
      {
        name: "idea",
        openIn: "/work/shop-ai",
        what: { kind: "moved", commits: [commit], rewritten: false },
      },
      { name: "old", openIn: null, what: { kind: "deleted" } },
    ],
  });
  answers.clash_alerts = () => [
    { one: "/work/shop", other: "/work/shop-ai", committed: false, files: ["cart.js"] },
  ];
  const user = await openProject();
  const news = await screen.findByRole("region", { name: "While you were away" });
  expect(news).toHaveTextContent("idea in Claude (shop-ai)1 commit addedAdd cart");
  expect(
    await screen.findByText(/shop and Claude \(shop-ai\) are both changing 1 file right now/),
  ).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Look at idea" }));
  expect(await screen.findByText(/Changes what runs by itself.*package.json/)).toBeVisible();
  expect(screen.getByText(/No tests were added or changed/)).toBeVisible();
});

test("an agent is connected with one click, and disconnected with another", async () => {
  let status = { on: false, problem: null, connected: [] as string[] };
  answers.agent_status = () => status;
  answers.connect_agent = () => void (status = { ...status, on: true, connected: ["claudeCode"] });
  answers.disconnect_agents = () => void (status = { ...status, on: false, connected: [] });
  const user = await openProject();
  await user.click(screen.getByRole("button", { name: "More" }));
  await user.click(screen.getByText(/^Advanced: let AI agents/));
  await user.click(await screen.findByRole("button", { name: "Open the settings" }));
  const connect = await screen.findByRole("button", { name: "Connect Claude Code" });
  // Nothing is offered for a program that isn't there.
  expect(screen.queryByRole("button", { name: "Connect Codex" })).toBeNull();
  expect(calls).not.toContain("connect_agent");
  await user.click(connect);
  expect(await screen.findByText(/Connected. If it is already open/)).toBeVisible();
  const { violations } = await axe.run(document.body, {
    rules: { "color-contrast": { enabled: false } },
  });
  expect(violations.map(({ id }) => id)).toEqual([]);
  await user.click(screen.getByRole("button", { name: "Disconnect" }));
  expect(await screen.findByRole("button", { name: "Connect Claude Code" })).toBeVisible();
});

test("a branch that isn't open can get its updates", async () => {
  const behind = (name: string, ahead: number) =>
    branch(name, { upload: { kind: "linked", upstream: `origin/${name}`, ahead, behind: 2 } });
  answers.read_project = () => ({ ...project, branches: [behind("late", 0), behind("both", 1)] });
  const user = await openProject();
  await user.click(await screen.findByRole("button", { name: /^late/ }));
  expect(screen.getByRole("button", { name: "Check for updates" })).toBeEnabled();
  await user.click(screen.getByRole("button", { name: "Get updates" }));
  await expect.poll(() => calls).toContain("propose_action");
  await user.click(await screen.findByRole("button", { name: "Cancel" }));
  await user.click(screen.getByRole("button", { name: /^both/ }));
  expect(screen.queryByRole("button", { name: "Get updates" })).toBeNull();
  expect(screen.getByText(/Switch to this branch to combine them/)).toBeVisible();
});

test("a dangerous action needs a second confirmation", async () => {
  const danger = { ...proposal, preview: { ...proposal.preview, danger: true } };
  answers.propose_action = () => danger;
  const user = await previewBranch();
  const approve = screen.getByRole("button", { name: "Approve" });
  expect(approve).toBeDisabled();
  await user.click(screen.getByRole("checkbox", { name: /could be lost/ }));
  await user.click(approve);
  await expect.poll(() => calls).toContain("approve_action");
});

test("the library finds actions by plain words and by Git's own", async () => {
  answers.lost_work = () => project.commits;
  const user = await openProject();
  await user.click(screen.getByRole("button", { name: "More" }));
  const search = screen.getByRole("searchbox", { name: "Search actions" });
  await user.type(search, "git reflog");
  expect(screen.queryByText("Version marks")).toBeNull();
  await user.click(screen.getByText("Recover lost work", { selector: "summary *" }));
  await user.click(await screen.findByRole("button", { name: "Bring back" }));
  await user.type(screen.getByLabelText("Name for its branch"), "found{Enter}");
  await expect.poll(() => calls).toContain("propose_action");
  await user.click(await screen.findByRole("button", { name: "Cancel" }));
  await user.clear(search);
  await user.type(search, "zip");
  expect(screen.getByText("Not yet")).toBeVisible();
});

test("a search for what broke asks one question at a time", async () => {
  const [trying] = project.commits;
  answers.read_project = () => ({ ...project, unfinished: "bisect" });
  answers.read_search = () => ({ trying, stepsLeft: 2, found: null, stuck: false });
  const user = await openProject();
  expect(await screen.findByText(/Does it work/)).toHaveTextContent("Add cart");
  await user.click(screen.getByRole("button", { name: "It's broken" }));
  expect(calls).toContain("propose_action");
});

test("describes rules in plain words", () => {
  expect(
    ["*.log", "node_modules/", "/dist/", "/a.txt", ".env", "!/a.log", "a*b", "/x\\[1\\]"].map(
      ruleText,
    ),
  ).toEqual([
    "All files ending in .log",
    "Every folder called node_modules",
    "The folder dist",
    "Only a.txt",
    "Everything called .env",
    "Except: Only a.log",
    "Everything that matches a*b",
    "Only x[1]",
  ]);
});

test("offers to switch to another branch", async () => {
  const user = await openProject();
  await user.click(screen.getByRole("button", { name: /^idea/ }));
  await user.click(screen.getByRole("button", { name: "Switch to this branch" }));
  await screen.findByRole("dialog");
  expect(calls).not.toContain("approve_action");
});

test("updates quietly, and says so when it no longer can", async () => {
  await openProject();
  answers.read_project = () => ({ ...project, changes: [] });
  await useStore.getState().sync();
  expect(await screen.findByText(/No changes since the last commit/)).toBeVisible();

  answers.read_project = fail("folderUnavailable", "That folder could not be opened.");
  await useStore.getState().sync();
  expect(await screen.findByText("That folder could not be opened.")).toBeVisible();
});

test("remembers the chosen theme", async () => {
  render(<App />);
  await userEvent.click(screen.getByRole("button", { name: "Use dark theme" }));
  expect(document.documentElement.dataset.theme).toBe("dark");
  expect(localStorage.getItem("theme")).toBe("dark");
});
