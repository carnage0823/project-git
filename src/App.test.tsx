import { mockIPC } from "@tauri-apps/api/mocks";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import type { Proposal } from "./api";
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
    gitArguments: ["branch", "--no-track", "idea", "abc"],
  },
};

let calls: string[];
let answers: Record<string, () => unknown>;

beforeEach(() => {
  useStore.setState(useStore.getInitialState(), true);
  calls = [];
  answers = {
    check_git: () => ({ major: 2, minor: 50 }),
    "plugin:dialog|open": () => "/work/shop",
    open_repository: () => ({
      name: "shop",
      folder: "/work/shop",
      head: { kind: "branch", name: "main" },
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
  await screen.findByRole("heading", { name: "shop" });
  return user;
}

async function previewBranch() {
  const user = await openProject();
  await user.type(screen.getByLabelText("Create a branch"), "idea{Enter}");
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
  answers.open_repository = fail("notARepository", "This folder isn't a Git project yet.");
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

test("remembers the chosen theme", async () => {
  render(<App />);
  await userEvent.click(screen.getByRole("button", { name: "Use dark theme" }));
  expect(document.documentElement.dataset.theme).toBe("dark");
  expect(localStorage.getItem("theme")).toBe("dark");
});
