# Branchboard

See, understand and control a Git project without the terminal. Runs on your computer, needs no
account, and is free and open source. The name is provisional.

**Status: early development.** It is not ready for real use yet.

## What works today

- Seeing the open branch: changed files, recent commits, and what isn't uploaded yet
- Browsing other branches and working folders
- Live updates while you or an AI tool works
- Browsing and previewing files, and seeing every changed line
- History with a branch graph, and comparing two branches, including where they would clash
- Committing chosen files, uploading, getting updates, and combining, switching or deleting branches
- Deciding clashes one place at a time, and setting work aside for later
- Hiding files from Git in plain words, and seeing why a file is hidden
- A warning before passwords, keys or huge files are committed or uploaded
- Discarding changes, with safety copies of uncommitted work and a list of what can be undone
- Several GitHub accounts at once, each project remembering its own
- Putting a project on GitHub, downloading an online project, and starting to use Git in a plain folder
- Your own labels for working folders, such as Claude, Codex or Human
- A practice project to try everything on
- An optional AI assistant with your own Anthropic, OpenAI or Gemini key. You see what is sent, and it can only suggest
- Outside agents such as Claude Code can ask for changes that you approve, with a summary of what they did while you were away
- Guided ways to recover lost work, find what broke, tidy commits, see who changed a line and mark versions
- One panel for your own Claude Code or Codex, a free AI on your computer, or your own keys
- A searchable list of actions that also understands Git commands
- Light and dark themes

Everything else in the [roadmap](docs/roadmap.md) is still to be built.

## Run it

You need [Git](https://git-scm.com/downloads) 2.38 or newer, [Node.js](https://nodejs.org) 22.12 or
newer, [Rust](https://rustup.rs), and
[Tauri's requirements](https://tauri.app/start/prerequisites/) for your system.

```sh
npm install
npm run app
```

If `cargo` is not found, open a new terminal, or run `. "$HOME/.cargo/env"` first.

## Check it

```sh
npm test            # interface
npm run typecheck
cargo test          # Git logic
cargo test -p branchboard   # window and core together
cargo clippy --workspace --all-targets
```

## GitHub sign-in

People sign in with a token, which works without any setup. To offer signing in through the
browser too, register an OAuth app on GitHub with the device flow turned on, and set its client ID
when building: `BRANCHBOARD_GITHUB_CLIENT_ID=… npm run tauri build`. The ID is not a secret.

## Make an installer

`npm run tauri build` makes an installer for the system you are on. See [Installing](docs/installing.md)
for what people see when they open an app that isn't signed.

## Learn more

- [Architecture](docs/architecture.md)
- [The AI assistant](docs/ai-assistant.md)
- [AI agents outside the app](docs/ai-agents.md)
- [Which Git commands are covered](docs/git-coverage.md)
- [Privacy and safety](docs/privacy-and-safety.md)
- [Installing](docs/installing.md)
- [Roadmap](docs/roadmap.md)

## Licence

[Apache-2.0](LICENSE)
