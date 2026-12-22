import { mockIPC } from "@tauri-apps/api/mocks";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import type { Account, Branch, Overview, Proposal } from "./api";
import { App } from "./App";
import { useStore } from "./store";

const proposal: Proposal = {
  id: 7,
  folder: "/work/shop",
  requester: { kind: "person" },
  preview: {
    title: "Create the branch “idea”",
    whatHappens: ["A new branch called “idea” will start from “main”."],
    cautions: [],
    canUndo: true,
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
  commits: [{ id: "abcdef123", parents: [], author: "Asha", time: 0, message: "Add cart", labels: [] }],
  branches: [branch("idea"), branch("main", { openIn: "/work/shop" })],
  workingFolders: [],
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
    can_sign_in_with_browser: () => false,
    who_can_see: () => [{ account: "2", allowed: true }],
    read_identity: () => ({
      name: null,
      email: null,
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
    parts: [{ lines: [{ old: 1, new: null, text: "before()" }, { old: null, new: 1, text: "after()" }] }],
  });
  const user = await openProject();
  await user.click(screen.getByRole("button", { name: /cart\.js/ }));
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
  answers.list_snapshots = () => [{ id: "s1", time: 0, reason: "Automatic copy", branch: "main" }];
  answers.read_commit = () => ({ message: "", changes: project.changes });
  answers.read_diff = () => ({ kind: "binary" });
  const user = await openProject();
  await user.click(screen.getByRole("button", { name: "Safety" }));
  expect(await screen.findByText("Already undone")).toBeVisible();
  expect(screen.getAllByRole("button", { name: "Undo" })).toHaveLength(1);

  await user.click(screen.getByRole("button", { name: /Automatic copy/ }));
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
