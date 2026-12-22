# Mukhbir

**Know who your laptop is talking to.**

Mukhbir (Hindi for "informer") is a desktop app that shows which apps on your computer are online and where they connect.

> **Early development.** There is no download yet. It currently runs on Windows, from source, and shows a live list of TCP connections. See [PLAN.md](PLAN.md) for what's next.

## Privacy

- Everything stays on your computer. There is no telemetry, no account and no server.
- Mukhbir looks at connection details only, never at the contents of your traffic.
- It runs without admin rights.

## What it can't see yet

- Connections that open and close in under a second can be missed.
- UDP traffic isn't shown. Many browsers use it for part of their traffic.
- It shows IP addresses, not website names.

[PLAN.md](PLAN.md) has the full list of limits.

## Run it from source

You need Windows 10 or 11, [Node.js](https://nodejs.org) 26, [Rust](https://rustup.rs), and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```
npm ci
npm run tauri dev
```

## Working on the code

```
npm run lint
npm test
npm run build
cargo clippy --workspace --all-targets
cargo test --workspace
```

This repo has checks that stop private details, such as real IP addresses, from being committed. To turn them on:

1. Run `git config core.hooksPath .githooks`.
2. Create a file called `.privacy-words.local` with one private word per line, such as your name. Git ignores this file. A line like `allow: YourGitHubName` marks a word as public.

## Licence

[Apache-2.0](LICENSE)
