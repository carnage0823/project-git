# Privacy and safety

## What leaves your computer

The app has no server, no account of its own, and collects no usage data. It goes online only for:

| When | Where | What |
| --- | --- | --- |
| You check for updates, get updates, upload or download a project | The address of that project | What Git itself sends |
| You press Send in the assistant | The AI provider whose key you chose | [What you were shown](ai-assistant.md) |
| You ask a free AI on this computer | Nobody. It goes to Ollama on this computer | [What you were shown](ai-assistant.md) |
| You start your own agent in the panel | Its provider, as in any terminal. This app sends nothing | Whatever the agent decides to read, under your agreement with its provider |
| You add or test an AI key | That provider | The key |
| You add a GitHub account, or the app checks which account can see a project | `api.github.com` | That account's token and the project's name |
| You put a project on GitHub | `api.github.com`, then `github.com` | The token, the name, whether it is private, and the commits of the open branch |

## Where secrets are kept

Tokens, AI keys and the code for outside agents are only in the system keychain. They are never in settings files, logs or the window.
Connecting an agent puts its code into that agent's own settings file. Copying the setup puts it on
the clipboard.
Claude Code started in the panel gets another code, which is never saved and ends with the app.
If the keychain isn't available, signing in fails.

## What the app protects against

| Risk | Protection |
| --- | --- |
| Losing uncommitted work | Actions that would overwrite it refuse, or make a safety copy first |
| Going back to an earlier commit, or replacing or deleting something online | You see what could be lost and confirm twice. The commits are kept on this computer |
| Something changes between the preview and your approval | The preview is worked out again. If it differs, nothing is done |
| A project that tries to trick Git, through file names, links or settings | Names are never read as options, links that lead outside the project are not followed, and Git is started without a shell |
| Uploading passwords, keys or huge files | A warning that covers every commit about to be uploaded |
| The AI being wrong, or misled by text in a project | It can only suggest. You see a preview and approve |
| Using the wrong GitHub account | Each project remembers its account, and the upload preview names it |

## What it can't protect against

- The check for secrets knows common patterns only. It will miss some.
- Hooks in a project are programs that Git runs, for example when committing. The app leaves them
  on, because people rely on them. Only work in projects you trust.
- Programs on this computer can try to connect to the app while agents are allowed. They need the
  secret code, and web pages are turned away.
- An AI agent or person with a terminal can change the project without the app. The app shows the
  result, but can't block it.
- Files that usually hold secrets, and files over 50 MB, are not in safety copies.
- Safety copies are ordinary data inside `.git`. Anyone who can read the folder can read them.
- Undoing an upload isn't possible: others may already have a copy.
