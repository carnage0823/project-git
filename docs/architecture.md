# Architecture

| Part | Job |
| --- | --- |
| `src/` | The interface, in React. Decides nothing about Git. |
| `src-tauri/` | The desktop shell. Passes requests to the core. |
| `crates/core/` | All Git logic and every safety rule. |
| `crates/agents/` | The local MCP server for outside agents. |
| `crates/ai/` | The assistant: providers, and what may be sent to them. |
| `crates/github/` | GitHub accounts. |
| `crates/storage/` | Secrets in the system keychain, and small settings in files. |
| `crates/testkit/` | Throwaway repositories in awkward states, for tests. |

`src/api.ts` is the only interface file that talks to Rust. Its types mirror those in the core.

## Changing a project

Every change takes the same path (`crates/core/src/action/`), whoever asks for it:

1. **Propose.** The request is checked and turned into a preview. Nothing changes.
2. **Approve.** The person clicks Approve in the review window.
3. **Check again.** The preview is worked out afresh. If it differs, because an agent changed
   something in the meantime, nothing is done and the person is asked to look again.
4. **Copy.** If files will change, a snapshot of uncommitted work is made first.
5. **Carry out.** One action at a time per repository, across all its working folders.
6. **Undo**, where possible. This is itself previewed and approved.

The AI assistant and outside agents can propose, but never approve.

To add an action: add it to `Action`, then write a function that returns its `Plan`. Planning must
not change anything, and must describe everything that matters in the preview, because step 3
compares previews.

Actions that could lose something for good set `danger` in their preview. `approve` refuses those;
only `approve_danger`, after a second confirmation, carries them out.

## Snapshots

`crates/core/src/snapshot.rs` keeps copies of uncommitted work, made just before an action changes files, as Git commits that no branch
contains, named `refs/branchboard/snapshots/…`. They are made with a separate index, so the
person's files, index and branches are untouched. An ordinary upload never includes them, but
`git push --mirror` run elsewhere would. Files that usually hold secrets, and new files over 50 MB,
are left out, so the app refuses to discard or replace those.

## The agent's terminal

`src-tauri/src/terminal.rs` runs Claude Code or Codex in a pseudo-terminal, and xterm.js shows it.
The window can only name one of these two programs, never a command. The agent's code for
connecting to the app goes into its environment, because arguments are visible to other programs.
`src/agentTerminal.ts` keeps the screens outside React, so that closing the panel ends nothing.

## Recovery points

Before a commit leaves a branch, because history is rewritten, the branch goes back, or the online
copy is replaced, its ID is kept under `refs/branchboard/recovery/`. "Recover lost work" lists those
and whatever Git's own reflog still knows. The app never removes them. Replacing the online copy
names the exact commit it expects there, so newer work by someone else is never overwritten.

## Coverage

`src/coverage.json` says which Git commands the app offers. The app shows it, and a test keeps
`docs/git-coverage.md` the same. Update it with every new action.

## Running Git

`crates/core/src/git.rs` is the only place that starts Git.

- Arguments are passed as a list, never through a shell.
- Names from people or repositories are checked, so they can't be read as options.
- Each command has a time limit and an output limit.
- Credentials in web addresses are removed from error details.
- The `core.fsmonitor` program that a repository can name in its settings is never run.
  Git hooks are not blocked, because people rely on them.

## Accounts

A project remembers its account in its own Git settings (`branchboard.account`), together with the
name and email for commits. The computer's global Git settings are never changed.

When Git needs a login, it gets the token through an environment variable, only for
`https://github.com`, and only for that one command. The system's saved logins are ignored for that
command, so that Git can't quietly use another account. If the keychain is not available, signing in
fails: tokens are never kept anywhere less safe.

## The assistant

`Assistant::start` gathers the context and returns it as a draft; `send` sends that same draft. The
window can't add anything in between. Every provider is asked for JSON of one fixed shape, which can
name at most one action from a short list. The core turns it into an `Action` proposed by
`Requester::Assistant`. Models get no tools, so they can't fetch more by themselves.

Claude is reached through Anthropic's Rust SDK, OpenAI through its Responses API, and Gemini through
its Interactions API. To add a provider, extend `crates/ai/src/provider.rs`.

## Outside agents

`crates/agents` serves MCP on `127.0.0.1:47615`, only while the person allows it. It speaks the
2026-07-28 version and the two before it, and keeps no sessions. Before reading a request it checks
the host name, refuses anything a web page sent, and compares the secret code.

It sees the app through the `Host` trait, which has no way to approve. Both it and the assistant
turn requests into actions through `Suggestion`, the list of what an AI may ask for.

## Main choices

- **The installed Git program**, not a library: it behaves exactly as other tools do. Version 2.38
  is the minimum because its `merge-tree` can predict conflicts without touching files.
- **Tauri**: small installers and a Rust core, with one codebase for three systems.
- **Radix**: keyboard and screen-reader behaviour for dialogs. **Zustand**: small shared state.
  **Tailwind**: styling from the colour tokens in `src/styles.css`.
