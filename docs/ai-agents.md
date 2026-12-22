# AI agents outside the app

Optional, and most people don't need it. The app shows what an agent did, and can undo much of it,
without any connection. This only lets an agent ask for your approval in the app's window.

Tools such as Claude Code and Codex can see the project that is open in the app, and ask you before
they change something in Git. This is off until you turn it on.

## Set it up

1. Open **More**, then **Advanced: let AI agents ask through this app**.
2. Press **Connect Claude Code** or **Connect Codex**.
3. If the agent was already open, close it and start it again.

This adds an entry called `branchboard` to the agent's own settings, for all projects on this
computer. **Disconnect** removes it and turns the connection off. For another agent, choose
**Set up another agent by hand**, press **Copy setup**, and paste it into that agent's settings.

Any agent works that supports the Model Context Protocol (MCP) over HTTP.

## What agents can do

| Tool | Result |
| --- | --- |
| `project_status` | Branches, names of changed files, recent commit messages, and who works in which folder |
| `check_clashes` | Files that are being changed in two working folders, and commits that will clash |
| `propose_action` | Asks for one step: commit, create, switch or combine branches, set work aside, get updates, upload, hide files, or settle a clash |
| `suggest_commit_message` | Puts a message in the box for describing changes. Commits nothing |
| `proposal_result` | Whether you approved |

A request appears at the top of the window. **Review** opens the usual preview, where you approve,
decline, or decide later. Up to 20 requests can wait. They are forgotten when the app closes.

Agents can't approve, discard work, delete branches or change accounts through the app, and they
don't get file contents from it. They reach only the project on screen and its working folders.

## What to know

- **An agent with its own terminal can go around the app.** The app shows what changed, but can't
  prevent it. If your agent lets you block commands such as `git commit`, do that too.
- The name in a request is what the agent calls itself. Nothing proves it.
- The setup contains a secret code. Anyone who has it, and can run programs on this computer, can
  make requests. **Make a new code** shuts out everyone who has the old one. Agents that you connected with a
  click get the new one by themselves.
- What an agent learns may go to its AI provider, under your agreement with that provider.

## Working beside agents

- Give each agent its own working folder and label it under **Who works in this folder?**
- **While you were away** lists new commits, rewritten history and deleted branches since the
  window was last in use.
- A warning appears when two folders change the same files, or have commits that will clash.
- Open a branch to see what to check before you combine it.
