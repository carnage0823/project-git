# Roadmap

**Promise:** see, understand and control any Git project without ever needing the terminal.

## Release 1: See, act, undo
- Open or clone a project; browse files, branches, working folders, changes, history and comparisons.
- Everyday actions: commit, upload, get updates, create/switch/combine branches, set work aside, discard.
- Conflict screen: keep mine, keep theirs, keep both, or edit the text.
- Hidden from Git: right-click to ignore, suggestions, "why is this hidden?", and handling of already-tracked files and leaked secrets.
- Safety snapshots of uncommitted work, plus an undo history. Snapshots stay on this computer, have a storage limit, and skip hidden and likely secret files.
- Pre-upload check for secrets, huge files and leftover conflict markers.
- Manual labels for working folders: Claude, Codex, Human or custom.

### Multiple GitHub accounts (Release 1)
- Sign in to several GitHub accounts through the browser, each with its own label such as Personal or Work. All stay signed in; tokens live in the system keychain.
- Each project remembers its account, so projects on different accounts work side by side with no global switching.
- The account also sets the commit name and email, so work commits don't carry a personal address or the reverse.
- When a project is opened or cloned, check which signed-in accounts can access it and suggest one; ask if several can.
- The account in use is always visible, and is shown again before every upload.
- If access fails, explain it plainly ("Work can't see this private project. Use Personal?") and never switch without asking.
- Settings apply to that project only. Existing global Git settings and saved logins are left alone.
- Handles both HTTPS and SSH projects; SSH needs the right key for each account. GitHub first, GitLab and Bitbucket later.

## Release 2: AI inside the app *(Done, tested only against stand-ins for the providers)*
- Chat with sources, a preview of what will be sent, and secret redaction. It can propose actions, but only the user can approve them.
- One provider first to prove the design, then the other two of OpenAI, Anthropic and Gemini.
- Paste a key to switch provider; several named keys with a default. Never switch provider without asking. Keys live in the system keychain.
- Help in place: explain this change, write a commit message, explain a conflict, suggest what to do next.

## Release 3: AI agents outside the app *(Done, tested with the official MCP inspector but not yet with a real agent)*
- Local MCP server, off by default: agents can identify themselves, read status and propose actions for approval in the app.
- "While you were away" summary, clash alerts and a review checklist.
- Known limit: agents with their own terminal can bypass the app; we can show those changes, not block them.

## Release 4 onwards: Full Git coverage *(First part done. [What is covered](git-coverage.md), and what is not yet)*
- Guided flows: tidy commits, copy a commit, find what broke, recover lost work, who changed this line.
- Searchable action library for everything else, with a public list showing available, planned and internal-only.
- Force push and hard reset: show what could be lost, take a recovery point, and confirm twice.

## Build order for Release 1
1. *(Done)* App skeleton, design system, action layer, and test repositories covering awkward cases.
2. *(Done)* Open a project: branches, working folders, status and live refresh.
3. *(Done)* Files, previews, changes, history and comparisons.
4. *(Done)* Snapshots and undo, before any action that changes files.
5. *(Done)* GitHub accounts, before upload and get updates.
6. *(Done)* Everyday actions, Hidden from Git, conflict screen and pre-upload check.
7. *(Done, see the limits in [Installing](installing.md))* Accessibility, documentation, demo project, and installers for macOS, Windows and Linux.
Each step ends with passing tests, a runnable app and an honest list of limitations.
