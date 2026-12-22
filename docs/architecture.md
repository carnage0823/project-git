# Architecture

| Part | Job |
| --- | --- |
| `src/` | The interface, in React. Decides nothing about Git. |
| `src-tauri/` | The desktop shell. Passes requests to the core. |
| `crates/core/` | All Git logic and every safety rule. |
| `crates/testkit/` | Throwaway repositories in awkward states, for tests. |

`src/api.ts` is the only interface file that talks to Rust. Its types mirror those in the core.

## Changing a project

Every change takes the same path (`crates/core/src/action/`), whoever asks for it:

1. **Propose.** The request is checked and turned into a preview. Nothing changes.
2. **Approve.** The person clicks Approve in the review window.
3. **Check again.** The preview is worked out afresh. If it differs, because an agent changed
   something in the meantime, nothing is done and the person is asked to look again.
4. **Carry out.** One action at a time per repository, across all its working folders.
5. **Undo**, where possible. This is itself previewed and approved.

The AI assistant and outside agents will be able to propose, but never to approve.

To add an action: add it to `Action`, then write a function that returns its `Plan`. Planning must
not change anything, and must describe everything that matters in the preview, because step 3
compares previews.

## Running Git

`crates/core/src/git.rs` is the only place that starts Git.

- Arguments are passed as a list, never through a shell.
- Names from people or repositories are checked, so they can't be read as options.
- Each command has a time limit and an output limit.
- Credentials in web addresses are removed from error details.
- The `core.fsmonitor` program that a repository can name in its settings is never run.
  Git hooks are not blocked, because people rely on them.

## Main choices

- **The installed Git program**, not a library: it behaves exactly as other tools do. Version 2.38
  is the minimum because its `merge-tree` can predict conflicts without touching files.
- **Tauri**: small installers and a Rust core, with one codebase for three systems.
- **Radix**: keyboard and screen-reader behaviour for dialogs. **Zustand**: small shared state.
  **Tailwind**: styling from the colour tokens in `src/styles.css`.
