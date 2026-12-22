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
- Creating and switching branches: preview, approve, undo
- Discarding changes, with safety copies of uncommitted work and a list of what can be undone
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

`npm run tauri build` makes an installer for the system you are on.

## Learn more

- [Architecture](docs/architecture.md)
- [Roadmap](docs/roadmap.md)

## Licence

[Apache-2.0](LICENSE)
