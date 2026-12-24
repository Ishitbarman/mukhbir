# Mukhbir

**Know who your laptop is talking to.**

Mukhbir (Hindi for "informer") is a desktop app that shows which apps on your computer are online and where they connect.

**Mukhbir is finished.** It works, but no new versions are planned. You are welcome to copy it and continue.

It runs on Windows 10 and 11. It shows live TCP connections on a globe and in a list, keeps a history, tells you when something new goes online, can block an app, and can record what an install does.

![Mukhbir's globe, connection list and an Install Watch report, all with made-up data](docs/demo.gif)

## Install it

1. Download the file that ends in `-setup.exe` from [Releases](https://github.com/Ishitbarman/mukhbir/releases).
2. Check that it's the real one. The release page says how.
3. Open it. Windows warns you, because Mukhbir has no paid code signature. Choose **More info** and **Run anyway**.

It needs admin rights once, to install into Program Files. There, other programs can't replace it.

**To update,** download the new version and open it. Your blocks and history stay. Mukhbir never looks for updates by itself, because that would mean contacting a server.

### Remove it

Use **Settings > Apps > Installed apps** in Windows 11, or **Settings > Apps > Apps & features** in Windows 10. This removes Mukhbir and every firewall rule it added. To remove your history too, tick **Delete the application data** when it asks.

## Privacy

- Everything stays on your computer. There is no telemetry, no account, no server and no update check.
- Mukhbir looks at connection details only, never at the contents of your traffic.
- Country and network owner are looked up in a file on your computer, so nobody learns which addresses you contacted.
- History is kept in one file in your local app data folder. Connections are deleted 90 days after they end. A list of which apps, scripts and servers were seen before is kept until you press **Delete everything**, so that Mukhbir can tell what is new.
- Mukhbir reads the command line of programs like `node` and `python` to find the name of the script. It keeps the script's path and package name, never the rest of the command line.
- The globe is drawn from a map inside the app. You choose your home country yourself, so Mukhbir never has to look up where you are.
- To see who made an app, Mukhbir reads the signature in its file. It never contacts certificate servers.
- It runs without admin rights. Only blocking an app, undoing that and recording an install need them, and Windows asks you each time.

[PRIVACY.md](PRIVACY.md) has the details.

## What it can't see

- Connections that open and close in under a second can be missed.
- It shows which apps can use UDP, but not who they talk to. Many browsers use UDP for part of their traffic.
- It shows the network owner, such as "Cloudflare, Inc.", but not the website name.

A recording with Install Watch does show all three.

- Locations are approximate. A server's registered country can differ from where it really is.
- Windows hides the path and script of some system programs unless an app has admin rights.

[PLAN.md](PLAN.md) has the full list of limits.

## The globe

Each line goes from your home country to a country your apps are connected to. The number counts the open connections. Click a line, dot or name to see them. Drag to turn the globe, and scroll to zoom.

Connections without a known country are never drawn. They are counted in the corner instead. Lines end at the middle of a country, not at the real server.

The **Demo** button shows made-up connections, so you can take screenshots without sharing your own.

## Alerts

What is online the first time you start Mukhbir counts as known. Check that list on the **Alerts** page. After that, you get one alert when:

- a new app goes online
- a program like `node` runs a new script or package
- an app you know has a different publisher, or its signature disappears

Closing the window leaves Mukhbir running beside the clock. To stop it, right-click its icon and choose **Quit**. "Start with Windows" is on the Alerts page of an installed copy, and is off until you turn it on.

Alerts can miss apps that are online for less than a second, and apps that use only UDP. The Alerts page lists the other limits.

## Blocking

Click a connection and choose **Block this app**. Mukhbir first shows the exact Windows Firewall rule it would add. Windows then asks for permission. The **Blocked** page lists your blocks, and **Undo** removes one.

- Blocking works only in an installed copy, because other programs can't replace the files in Program Files.
- A block covers one program file. Blocking `node.exe` blocks every Node app, and a new version in another folder isn't covered.
- Mukhbir refuses to block programs that Windows needs, such as `svchost.exe`.
- It only ever removes rules that it added. Uninstalling removes all of them, and updating keeps them.
- If a newer installer offers to uninstall the old version first, and you cancel after that, your blocks stay without Mukhbir. Install it again, or use the command below.
- If a blocked app goes online anyway, Mukhbir tells you.

To remove every block without Mukhbir, open PowerShell as an admin and run:

```
Get-NetFirewallRule -Group Mukhbir | Remove-NetFirewallRule
```

## Install Watch

Installing a package or an extension can run other people's code. **Install Watch** opens a terminal, records everything you install in it, and shows which programs ran and which servers they contacted. New servers come first.

- Windows asks for permission, because only an admin may listen to its live events. The terminal itself has no admin rights.
- Before the terminal opens, Mukhbir tests that it really sees a program start and connect. If it doesn't, nothing is recorded and it says why.
- If anything got lost, the report says **INCOMPLETE** at the top, and never says that nothing was new.
- "New" means never seen by Mukhbir, so your first few recordings will call almost everything new.
- It shows where connections went, never what was sent. It can't see connections that nobody answered, work handed to something that was already running, or what happens after you press **Stop**.
- You can save a report in Downloads, after seeing the exact text. It leaves out your other apps and the name of your home folder.

Reports are deleted after 90 days.

## Run it from source

You need Windows 10 or 11, [Node.js](https://nodejs.org) 26, [Rust](https://rustup.rs), and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```
npm ci
npm run tauri dev
```

The first start downloads two location files (18 MB) from [DB-IP](https://db-ip.com). Without them, everything works except countries and network owners. DB-IP keeps only recent months online, so if the download fails, run `npm run data -- --update`.

To build an installer, run `npm run installer`. It ends up in `target/release/bundle/nsis`. Notifications carry Mukhbir's name only in an installed copy.

## Working on the code

```
npm run lint
npm test
npm run build
cargo clippy --workspace --all-targets
cargo test --workspace
```

The tests that change the real firewall or record real installs are skipped here. They run on GitHub's throwaway computers.

This repo has checks that stop private details, such as real IP addresses, from being committed. To turn them on:

1. Run `git config core.hooksPath .githooks`.
2. Create a file called `.privacy-words.local` with one private word per line, such as your name. Git ignores this file. A line like `allow: YourGitHubName` marks a word as public.

### Making a release

1. Change the version in `Cargo.toml` and `package.json`, run `cargo check` and `npm install --package-lock-only`, and merge that into `main`.
2. Wait until every check on `main` is green.
3. Run `git tag v1.2.3` with that version, and `git push origin v1.2.3`.
4. GitHub builds the installer from nothing, tests that same file, and drafts a release. Read the draft, and press **Publish**.

## Licence

[Apache-2.0](LICENSE). The location data is from DB-IP, and the map is from Natural Earth. See [THIRD_PARTY.md](THIRD_PARTY.md). An installed copy has the licences of all its parts in `licences.txt`.
