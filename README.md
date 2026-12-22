# Mukhbir

**Know who your laptop is talking to.**

Mukhbir (Hindi for "informer") is a desktop app that shows which apps on your computer are online and where they connect.

> **Early development.** There is no download yet. It currently runs on Windows, from source. It shows a live list of TCP connections and keeps a history. See [PLAN.md](PLAN.md) for what's next.

## Privacy

- Everything stays on your computer. There is no telemetry, no account and no server.
- Mukhbir looks at connection details only, never at the contents of your traffic.
- Country and network owner are looked up in a file on your computer, so nobody learns which addresses you contacted.
- History is kept in one file in your local app data folder. Connections are deleted 90 days after they end. A list of which apps, scripts and servers were seen before is kept until you press **Delete everything**, so that later versions can tell what is new.
- Mukhbir reads the command line of programs like `node` and `python` to find the name of the script. It keeps the script's path and package name, never the rest of the command line.
- It runs without admin rights.

## What it can't see yet

- Connections that open and close in under a second can be missed.
- It shows which apps can use UDP, but not who they talk to. Many browsers use UDP for part of their traffic.
- It shows the network owner, such as "Cloudflare, Inc.", but not the website name.
- Locations are approximate. A server's registered country can differ from where it really is.
- Windows hides the path and script of some system programs unless an app has admin rights.

[PLAN.md](PLAN.md) has the full list of limits.

## Run it from source

You need Windows 10 or 11, [Node.js](https://nodejs.org) 26, [Rust](https://rustup.rs), and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```
npm ci
npm run tauri dev
```

The first start downloads two location files (18 MB) from [DB-IP](https://db-ip.com). Without them, everything works except countries and network owners. DB-IP keeps only recent months online, so if the download fails, run `npm run data -- --update`.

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

[Apache-2.0](LICENSE). The location data is from DB-IP. See [THIRD_PARTY.md](THIRD_PARTY.md).
