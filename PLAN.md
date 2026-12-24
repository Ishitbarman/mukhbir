# Mukhbir plan

*Know who your laptop is talking to.*

## Status: finished

**The project ended with M6 on 24 December 2026.** Everything planned for Windows is built (M1 to M6), except the automatic updater, which M6 explains. The Linux and Mac versions (M7 and M8) weren't started, and there are no plans to. Their sections stay as notes for anyone who wants to continue.

A few checks were never done by hand. They are the open boxes in `docs/checklists`.

## Context

People install packages, editor extensions, installers and random repos, and any of them could send data out unnoticed. Mukhbir shows which apps are online and where they connect, alerts on new ones, blocks them, and reports what an install contacted.

**Facts that shape the design**
- Reading the Windows DNS cache can need admin rights, so milestone 1 shows the network owner instead of a domain.
- [npm 12 blocks dependency install scripts by default](https://docs.npmjs.com/cli/v12/commands/npm-install-scripts), so many `npm install` reports will be quiet.
- Third-party firewalls may interfere with Windows Firewall rules, so blocking is tested with one active.

---

## 1. How the app works

**Mukhbir is a normal desktop app, not an npm package.** People download an installer and open Mukhbir from the Start menu. They don't need npm, Node or a terminal. We use npm only while building the interface, and `npm run tauri dev` is how we run the unfinished app until the installer arrives in milestone 3. The interface and the Rust code ship together as one app.

1. Windows keeps a table of open connections and the process that owns each one. Mukhbir reads it about once a second.
2. It looks up each IP address in a file stored on your laptop to get an approximate country and the network owner.
3. It saves the app, destination and time in a local database, then shows them as a list and as lines on a globe.
4. The first time an app goes online, you get one alert.
5. **Block** asks Windows for admin permission, then adds one Windows Firewall rule that you've already seen. **Undo** removes it.
6. **Install Watch** asks for admin permission and listens to live Windows events while you record. This catches processes and connections that last only milliseconds.

Mukhbir never reads the contents of traffic, and nothing it records leaves your laptop.

---

## 2. Recommended stack

**Tauri 2 + Rust, with TypeScript, React and our own canvas drawing for the globe, and SQLite for storage.**

| | **Tauri + Rust (recommended)** | Electron + Node | Python + psutil + pywebview |
|---|---|---|---|
| Ships on all three systems | Yes | Yes | Yes, but packaging is fiddlier |
| App size | Small. It [uses the system's web view](https://v2.tauri.app/start/). | Large. It [embeds Chromium and Node.js](https://www.electronjs.org/docs/latest/). | Medium to large, as it bundles Python |
| Live Windows events (ETW) | Good: [`ferrisetw`](https://github.com/n4r1b/ferrisetw), or Windows APIs directly | Needs a native add-on | Possible, but awkward |
| Small admin helper | A natural fit: one small program | Needs a second language | Bundles a second Python runtime |
| Globe | Web view drawing. Linux is the [weak spot](https://v2.tauri.app/develop/debug/linux-graphics/). | Most consistent | Same limits as Tauri |
| Antivirus false alarms | Possible while unsigned | Possible while unsigned | A [known PyInstaller problem](https://github.com/pyinstaller/pyinstaller/blob/develop/.github/ISSUE_TEMPLATE/antivirus.md) |
| Your learning curve | Highest | Lowest | Low |

**Is psutil a bad base?** It's fine for step 1. For the later steps, yes: it only takes snapshots, so it misses short connections, and you'd need something else for ETW and the admin helper. Starting with it would mean rewriting the backend around milestone 4.

**Evidence that this works:** [RustNet](https://github.com/domcyrus/rustnet) (Apache-2.0) already links connections to processes in Rust, using ETW on Windows, eBPF on Linux and PKTAP on macOS.

**Main weak spot:** `ferrisetw` was last released in June 2024 and calls itself a work in progress. I'll keep it behind our own interface so we can replace it with direct Windows calls.

**Data and licences**

| Item | Licence | Use |
|---|---|---|
| [DB-IP Country Lite](https://db-ip.com/db/download/ip-to-country-lite) (8 MB) | CC BY 4.0, credit required | Country |
| [DB-IP ASN Lite](https://db-ip.com/db/download/ip-to-asn-lite) (9.3 MB) | CC BY 4.0, credit required | Network owner |
| [Natural Earth](https://www.naturalearthdata.com/about/terms-of-use/) map shapes | Public domain | Globe and country centre points |
| Tauri, React, `ferrisetw` | MIT, or MIT/Apache-2.0 | App |

- Country Lite has no coordinates, so lines end at the **centre of a country**. City Lite has approximate ones but is 119.5 MB, so it's a possible later download.
- CI will check every dependency's licence with `cargo-deny` and an npm licence check.
- **Mukhbir's own licence: Apache-2.0.** It's permissive, includes a patent grant and matches RustNet. [OpenSnitch](https://github.com/evilsocket/opensnitch) is GPL-3.0, so we learn from its design but don't copy its code.
- **IP data files aren't stored in git.** The build downloads a fixed monthly version and checks its checksum. Users get newer data with app updates.

---

## Research answers

### Short connections: polling or ETW

| | Polling the connection table | ETW live events |
|---|---|---|
| Catches connections under a second | Often misses them | Yes, unless events are dropped |
| Admin rights | No | Yes, in practice |
| UDP and QUIC destinations | **No.** Windows lists only the local side. | Yes |
| Process start and exit | No | Yes, including the parent process |
| Difficulty | Low | Medium to high |

- **Decision:** poll by default, and use ETW only when you allow admin rights.
- **Admin is enough.** The sources disagreed, so we tested it. Microsoft allows [admins and the Performance Log Users group](https://learn.microsoft.com/en-us/windows/win32/api/evntrace/nf-evntrace-starttracea) to control trace sessions. [Velociraptor](https://docs.velociraptor.app/artifact_references/pages/windows.etw.kernelnetwork) says this network provider works only as SYSTEM, while RustNet says admin may be enough. Our test (below) worked as an ordinary admin.
- ETW [can lose events](https://learn.microsoft.com/en-us/windows/win32/etw/about-event-tracing) under load. Any loss marks the report "incomplete".

### Install Watch: linking connections to an install

The order matters, so that nothing can start unseen in a gap:

1. **Start listening** for process, network and DNS events.
2. **Confirm that events are arriving.** The app starts a tiny test process of its own that makes one connection inside your laptop, and the helper must see both. If it doesn't within 10 seconds, the recording doesn't start and you're told why.
3. **Take the snapshot** of running processes. Anything that appears in both the snapshot and the events is merged, not counted twice.
4. **Open a fresh terminal for you.** That terminal is the root, and everything it starts belongs to the recording.
5. When you press stop, keep listening for a few seconds to collect late events, then read the lost-event counters.

How the links are made:
- Each Windows process-start event includes the process and its parent. Your Windows version also gives each process a **unique sequence number**, so a reused process ID can't confuse the tree.
- Exited processes stay in the tree, so a script that lived 50 ms still gets credit for its connections.
- For VS Code extensions, you can pick an already running app as an extra root.
- Other activity during the recording appears separately as "Also happened, probably unrelated".

**If any event is lost, or the helper stops early, the report says "INCOMPLETE" at the top**, before the summary. An incomplete report never says "nothing new".

I considered Windows job objects, but their [messages aren't guaranteed to arrive](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_associate_completion_port).

**What it will still miss**
- Work handed to something already running: a Windows service, a scheduled task, Docker or WSL.
- Anything that happens after you press stop, including code that runs only when you first use the package.
- What was sent. It shows the destination, not the data.
- Connections that nobody answers. Windows doesn't report them. If the program looked up a name first, the report shows that name.
- The script name of a program that lives only a few milliseconds. The program itself is always listed.
- Bad traffic to a normal-looking server, such as GitHub or the npm registry.

"Never seen before" means **never seen by Mukhbir**. Until you've made a few recordings, it will overstate what's new, and the report will say so.

### Domains

| Method | Admin | Reliability | Decision |
|---|---|---|---|
| Windows DNS events (ETW), matching the answer's IP to the connection | Yes | Good for normal apps. Can miss apps that do their own encrypted DNS, such as browsers. | **Main method, milestone 5** |
| Windows DNS cache | Yes, on recent Windows builds | Medium | Backup, inside the helper |
| Reverse DNS | No | Poor. It often returns a hosting name. | **Not used.** It would send your contacted IPs to a DNS server. |
| Reading the name from the TLS handshake | Yes | Falling, because of [Encrypted Client Hello](https://support.mozilla.org/kb/understand-encrypted-client-hello) | **Not used.** It needs packet capture. |
| Offline network owner | No | Good for the owner, but doesn't name the site | **Used from milestone 1** |

One IP can serve thousands of sites, and its domain can change from one minute to the next. So the domain, and how we know it, is saved **on each connection**, never as a fact about the IP. Each one is labelled "seen in DNS" or "likely", never as certain.

### Shared processes

| Process | What Mukhbir shows |
|---|---|
| `svchost.exe` | The service name, such as "Windows Update (svchost)". A few processes host several services, and then it lists all of them. |
| Browsers | One entry for the browser with its connections grouped. It can't tell which tab or extension made one. |
| Script hosts: `node`, `python`, `powershell`, `cmd`, `wscript`, `java`, `deno`, `bun` | The program **and** the script or package, such as "node: vite". If we can't tell, it says "node: script not identified". |
| Electron apps | The app's own name, with its child processes grouped |

**How a script is identified**
- Mukhbir reads the command line to find the script file, then the nearest `package.json` for a package name.
- The script's identity is the program, plus the script's location, plus the package name. Location matters because any package can call itself "vite". Version folders are ignored, as they are for apps.
- Code typed inline (`node -e`, `python -c`, encoded PowerShell) or piped in has no file, so it's "not identified".

Command lines can contain passwords or tokens. Mukhbir keeps only the script's location and label, and **never stores the full command line**.

### Other systems

| Method | What it gives | Rights | Verdict |
|---|---|---|---|
| Linux `/proc` | Snapshots, like polling on Windows | None for your own apps, root for others | Default view |
| Linux eBPF | Live events with process details. RustNet uses [Linux 5.8+ capabilities](https://github.com/domcyrus/rustnet/blob/main/ARCHITECTURE.md). | `CAP_BPF` and `CAP_PERFMON` | Install Watch. Use [Aya](https://github.com/aya-rs/aya) (Rust). |
| Linux nfqueue | Our program [allows or drops each packet](https://netfilter.org/projects/libnetfilter_queue/doxygen/html/) | Root or network admin | Can block per app, but if our program hangs, networking can too. Later. |
| Linux nftables | Kernel rules. Can match a [cgroup](https://manpages.debian.org/testing/nftables/nft.8.en.html), not a program path. | Root | Not enough by itself |
| macOS `lsof`/`libproc` | Snapshots | None for your own apps | View-only launch |
| macOS Network Extension | Live view and real blocking | [Restricted Apple entitlement](https://developer.apple.com/forums/thread/835776), plus signing and notarization outside the App Store | Only if you later pay Apple |

---

## 3. Architecture, folders and data

```
            NORMAL RIGHTS                                ADMIN RIGHTS
┌────────────────────────────────────┐         (only when needed, after a UAC prompt)
│ Interface: React + canvas globe    │
│ list · globe · alerts · reports    │
└──────────────┬─────────────────────┘
               │ Tauri commands (no web server, no open port)
┌──────────────▼─────────────────────┐        ┌──────────────────────────────┐
│ mukhbir-core (shared code)         │        │ mukhbir-helper.exe           │
│ app identity · history · alerts    │ named  │  • add/remove OUR rules only │
│ IP lookup · Install Watch reports  │ pipe   │  • record live ETW events    │
├────────────────────────────────────┤◄──────►│ Fixed command list. Exits    │
│ Interfaces: Capture · Firewall     │        │ when the job is done.        │
│             · Permissions          │        └──────┬────────────────┬──────┘
└──────┬──────────────────────┬──────┘               │                │
┌──────▼──────┐        ┌──────▼──────┐      ┌────────▼───────┐ ┌──────▼─────┐
│ Windows     │        │ SQLite +    │      │ Windows        │ │ ETW        │
│ IP Helper   │        │ DB-IP files │      │ Firewall (COM) │ │            │
└─────────────┘        └─────────────┘      └────────────────┘ └────────────┘
```

**Decisions**
- **No local web server.** Websites and other programs have nothing to connect to.
- **No always-running admin service.** The helper starts on demand, so you'll see a UAC prompt for each block, undo or recording.
- **Installed in Program Files.** Tauri's default is a [folder your account can write to](https://v2.tauri.app/reference/config/), where malware could swap the helper before you approve it. The cost is a UAC prompt for installs and updates.

```
mukhbir/
├─ PLAN.md  README.md  LICENSE  SECURITY.md  THIRD_PARTY.md
├─ .github/workflows/          ci.yml, security.yml, release.yml (later)
├─ crates/
│  ├─ mukhbir-core/            shared: identity, history, geo, alerts, reports
│  ├─ mukhbir-platform/        the three interfaces
│  │  └─ src/windows/          the only implementation for now
│  ├─ mukhbir-ipc/             messages between app and helper (M5)
│  ├─ mukhbir-firewall/        our rules, and the checks before each change (M4)
│  └─ mukhbir-helper/          admin program (M4)
├─ src-tauri/                  desktop window, tray, commands
├─ ui/                         React + TypeScript
├─ assets/                     map shapes, DB-IP files
└─ tests/fixtures/             fake processes, test npm package
```

**Data model (SQLite, in your user folder)**

| Table | Main fields |
|---|---|
| `apps` | identity key, name, path, publisher, signature state, kind |
| `scripts` | host app, script location, package name |
| `connections` | app, script (if any), service label, process ID and start time, IP, port, protocol, **domain, how we know the domain**, country, network owner, started, ended, source (poll or ETW) |
| `first_seen` | kind (app, script, domain or IP), key, first seen, how it was seen. **Permanent.** |
| `alerts` | app, time, state (baseline, shown, dismissed, muted) |
| `firewall_rules` | rule ID, app path, created, removed. A log only: **Windows Firewall is the source of truth**. |
| `recordings`, `recording_processes` | start, stop, lost events, process tree |
| `settings` | home location, history length, start with Windows |

**App identity** ignores version folders, so `app-1.0.9` and `app-1.0.10` count as one app. The publisher is saved beside it and compared whenever the file changes (see M3).

**What the 90-day cleanup deletes**

| Deleted after 90 days | Kept until you press "Delete everything" |
|---|---|
| `connections`, `recordings`, old dismissed alerts | `first_seen`, `apps`, `scripts`, `firewall_rules`, mute choices, settings |

- `first_seen` doesn't depend on any other table, so deleting old connections can't remove its rows.
- Without this, an app you use twice a year would look new each time.
- The privacy page will say that this list of apps, scripts and servers is kept long term.
- "Delete everything" doesn't remove active firewall blocks. It lists them and offers to undo them.

---

## 4. Features on each system

| Feature | Windows | Linux | macOS |
|---|---|---|---|
| **Connection list** | IP Helper table. No admin. Easy. *No UDP destinations, and misses short connections.* | `/proc`. No root for your own apps. Easy. *Other users' apps lack names.* | `lsof`/`libproc`. No root for your own apps. Medium. *Same limits.* |
| **Domains** | ETW DNS events. Admin. Medium. *Misses browser encrypted DNS.* | eBPF. Capabilities. Hard. *Same.* | Hidden at launch: needs a Network Extension |
| **Globe** | 2D canvas, with a flat map as an option. No admin. Medium. | Same. *Still to be tested with different graphics drivers.* | Same. |
| **First alerts** | Shared code. No admin. Easy. *Misses apps that polling misses.* | Shared code. Easy. | Shared code. Easy. |
| **Block and undo** | Windows Firewall. Admin. Medium. *Applies to a whole program.* | Hidden at launch: no simple per-app rule. nfqueue later, hard. | Hidden: needs a Network Extension and a paid Apple account |
| **Install Watch** | ETW. Admin. Hard. | eBPF. Capabilities. Hard. | Hidden at launch: snapshots miss too much |

Hidden features leave a short note that explains why. Data sent per app is **not in version 1**.

---

## 5. Milestones 1 to 5 (Windows)

**How each part ends.** After M1a, M1b and every later milestone, I run the quality gate, show you the results, explain the main files in simple language, and give you **one small change to make yourself**. I help if you get stuck, and check it with you. Then I stop until you say to continue.

### M1: Connection list, in two pull requests

#### M1a: Live list

**Tasks**
1. Install Rust, create the project and the public repo, and set up CI, including the privacy check from section 7.
2. Define the capture interface, plus a fake version for tests.
3. Read the TCP tables (IPv4 and IPv6) once a second.
4. Look up the app name for each process ID.
5. Show a live list with **app name, process ID, IP and port**. Nothing is saved yet.

**Done when**
- You run `npm run tauri dev` without admin and see your open apps in the list.
- You pick three rows and find the same process IDs and addresses in `netstat -ano`.
- You run this, and PowerShell appears within 2 seconds, then disappears after it ends:
  `$c=[Net.Sockets.TcpClient]::new('example.com',443); sleep 20; $c.Close()`
- You turn off Wi-Fi, and the app keeps running with old rows cleared.

**You'll learn:** processes, ports and TCP states, Rust ownership and errors, calling Windows APIs, Tauri commands, CI.
**Your change:** add a column showing the connection's TCP state.
**Main risk:** Rust and Windows API code is hard to read at first. I'll keep it in small files.

**I stop here so you can try it.**

#### M1b: Details and history

**Tasks**
1. Add the full path, service names, and script or package labels.
2. Add offline country and network owner lookup.
3. Create the database from section 3, with the domain stored on each connection and the permanent `first_seen` table.
4. Add the 90-day cleanup and "Delete everything".
5. Add UDP listeners, search, sort, group by app, hide local traffic, and a details panel.
6. Show clear states for "needs admin", "domain unknown", "script not identified" and "UDP destination not visible".

**Done when**
- Rows show country and owner, and a `svchost.exe` row shows its service name.
- `node` running a small script shows that script's name.
- After a restart, earlier connections are still in the history.
- Automated tests prove these, and I show you the output:
  - A 91-day-old connection is deleted, but the first-seen records for its app, script and server remain.
  - "Delete everything" does clear them.
  - Two connections to the same IP can have different domains.

**You'll learn:** database design, migrations, how Windows services work.
**Your change:** add a filter that shows only one country.
**Main risk:** a poor database design is painful to change later, so its tests come first.

### Between M1b and M2: a one-evening ETW test (done)

A small throwaway program, run as admin. All 16 checks passed, including on GitHub's Windows machine:

| Question | Answer |
|---|---|
| Do network, process and DNS events arrive as admin? | Yes, even for a process that lives a few milliseconds |
| Does a connection inside the laptop produce an event? | Yes, IPv4 and IPv6, so the Install Watch self-test can work |
| Are the process ID and sequence number right, and can we turn Windows device paths into normal ones? | Yes, but only the process ID **inside** a network event. The one in its header sometimes names another process. |
| Do the lost-event counters work when we overload it on purpose? | Yes. Received plus lost added up to exactly what was sent. |

Not tested: a long, busy recording. M5 covers that. The code stays on the `etw-test` branch as a reference.

### M2: Live globe

**Tasks**
1. Draw a dark globe from bundled map shapes, with no online images.
2. Let you choose your home location, since finding it automatically would mean asking an outside service.
3. Animate a line for each new connection, and merge lines to the same place.
4. Click a line to open the details panel from M1.
5. Limit the number of lines (one for each country), pause when hidden, and add a reduced-motion setting.
6. Add a flat map as an option.
7. Add a demo mode with made-up connections, clearly labelled "Demo", for screenshots and the README GIF.

**Changed while building:** we draw the globe ourselves instead of using globe.gl. globe.gl adds styles in a way that our security rules block, needs WebGL, and is a large library. The land is a grid of dots, so there are no borders on the map.

**Done when**
- The PowerShell test command from M1 draws a line within 2 seconds. A browser isn't a fair test, because it may use QUIC, which needs admin recording to see.
- Clicking a line shows the same details as the list.
- With the window minimised, CPU use in Task Manager stays near zero.
- With Wi-Fi off, the globe still loads.

**You'll learn:** canvas drawing, coordinates, rendering performance.
**Your change:** choose the line colours and how long each line stays.
**Main risk:** slow drawing on integrated graphics. Task 5 deals with that. Locations can also mislead: a "US" address may be served from another country, so the interface says "approximate".

### M3: First-time alerts

**Tasks**
1. Build a basic unsigned installer. Tauri's Windows notifications [work only for installed apps](https://v2.tauri.app/plugin/notification/), and you get a proper app for daily use.
2. Finish the app identity rules and read each app's publisher and signature. Check signatures offline, so Mukhbir doesn't contact certificate servers.
   An app counts as known only if we could read its path. A name alone, such as `svchost.exe`, proves nothing, because any program can use it. A new version folder beside a known app also counts as the same app, so its publisher must be checked too.
3. Start with a baseline: every app and script in your history, plus those online at first launch. Show this list so you can check it. Everything after that triggers an alert, with no silent learning period.
4. Alert once per new app, and once per new script or package, even when its program is already known.
5. Alert again when a known app looks different:

   | What changed | Alert? |
   |---|---|
   | Normal update, same publisher (even with a renewed certificate) | No |
   | Publisher changed | **Yes** |
   | Signature disappeared or is no longer valid | **Yes** |
   | An unsigned app is now signed | **Yes**, once |
   | We couldn't read the file | No alert, but it's marked "couldn't check" |

6. Keep it quiet. New scripts from one program within a few minutes become one alert, such as "node ran 6 new scripts". Unidentified scripts can't be told apart, so they never become "known". They get at most one combined alert an hour for each program.
7. Add an alerts page with dismiss and mute.
8. Add a tray icon, and an optional "start with Windows" setting that's off by default.
   Closing the window keeps Mukhbir running beside the clock, or there would be no alerts. It says so the first time.

**Decided while building it**
- An alert is listed in Mukhbir at once. Its Windows notification waits 5 seconds, so that several new apps can share one. After that, the next notification waits up to 1 minute for apps, and 3 minutes for the scripts of one program.
- A signature that Windows doesn't trust counts as "no longer valid". Otherwise, someone could replace an app with one they signed themselves.
- If a file can't be read, the last good answer about its publisher is kept, so a later change is still noticed.
- Muting stops notifications about an app's scripts, but never about a changed publisher or signature.
- An app that uses only UDP causes no alert, because Mukhbir sees no destination for it.

**Done when**
- You install Mukhbir and open it from the Start menu.
- You copy `curl.exe` to a new name, run the copy with a slow download, and get exactly one alert.
- You run it again and get none.
- Five new programs at once produce one combined alert.
- Restarting Mukhbir doesn't repeat old alerts.
- **Scripts:** with `node.exe` already known, you run `a.js` (I'll supply it, and it holds a connection for 20 seconds) and get an alert naming it. Running it again gives none. Running `b.js` gives a new alert.
- **Unidentified scripts:** running the same code with `node -e` says "script not identified".
- **Signatures:** you run a copy of `node.exe`, then replace it with my unsigned test program at the same path. You get a "signature disappeared" alert.
- Automated tests cover a same-publisher update (no alert) and a changed publisher (alert).

**You'll learn:** state machines, code signatures, background apps.
**Your change:** reword one alert and update its test.
**Main risk:** too many alerts, or missing a very quick app. The alerts page explains the second limit.

### M4: Block button

**Tasks**
1. Build the helper with three commands: `block`, `unblock` and `remove-all`.
   It gets one command when it starts and answers with a number when it ends, so nothing can talk to it while it runs. The pipe waits for M5, where the helper has to send events.
2. Use the [Windows Firewall API](https://learn.microsoft.com/en-us/windows/win32/api/netfw/nn-netfw-inetfwrule) directly, never built-up command text.
3. Name each rule with a random ID and put it in a "Mukhbir" group. Remove a rule only if both match.
4. Show the exact rule first: name, program, direction, action and profiles.
5. Add undo, a "Blocked apps" page, and removal of all Mukhbir rules on uninstall (but not on update).
6. Refuse to block `svchost.exe` and core Windows programs. Warn that blocking `node.exe` blocks **every** Node app.
7. Watch for a blocked app that still connects, and say "This block isn't working".
8. Add the helper to the installer.

**Done when**
- You block a **copy** of `curl.exe`. The copy fails and the real `curl.exe` still works.
- One click on undo, plus UAC, makes the copy work again.
- Saying No to UAC changes nothing.
- After uninstall, `Get-NetFirewallRule -Group Mukhbir` finds nothing.

**Third-party firewalls.** Run the test with any third-party firewall on first. If the block doesn't work, turn off only that firewall, check that Windows Firewall is on, and repeat. If that fixes it, Mukhbir will say that blocking doesn't work alongside that product.

**You'll learn:** Windows permissions and UAC, firewalls, safe communication between programs.
**Your change:** add one more program to the "refuse to block" list, with a test.
**Main risk:** a third-party firewall gets in the way. Also, [existing connections are rechecked only on their next packet](https://learn.microsoft.com/en-us/windows/win32/fwp/ale-re-authorization), and a rule can stop matching when an app updates into a new folder. Mukhbir will warn about both.

### M5: Install Watch

**Tasks**
1. Add a `record` command to the helper, in the strict order from the research section: listen, confirm events, snapshot, then open the terminal.
2. Build the process tree, merge the snapshot with the events, and link connections to the tree.
   Use the process ID **inside** each network event, never the one in the header. The header can name another process.
3. Add DNS events, so real domain names appear.
4. Open the recording terminal **without** admin rights. Start `powershell.exe` directly, because Windows Terminal may hand the work to a window that's already open and break the tree.
5. Build the report: an "INCOMPLETE" banner first if anything was lost, then summary, new servers, process tree, unrelated activity and limits.
6. Compare servers by domain. If there's no domain, any unseen IP counts as new, with context such as "new address on a network you've used before (Amazon)". A familiar owner **never** hides a new server, because attackers rent space on Amazon and Cloudflare too.
7. Export the report as a file, after showing you what's in it.
8. Clean up leftover trace sessions after a crash.
9. Stress test: record a large `npm install` with hundreds of packages and report the lost events. If any are lost, tune the ETW buffer sizes and repeat.

**How the helper and the app talk:** two one-way pipes, one for events and one for orders, because one Windows pipe can't easily do both at the same moment. The only two orders are "list what is running" and "stop", each one byte. The app checks that it talks to the helper it started. The helper checks that it talks to the `mukhbir.exe` installed beside it.

**Done when**
- You record an install of our test package, whose approved script starts a child process that contacts one known server and exits immediately. The report names that server and shows the full chain.
- A second recording no longer calls it new.
- An automated test proves that a new server on an already seen network owner is still reported as new.
- A normal `npm install` shows the npm registry.
- The stress test's lost-event count is written down, along with the buffer sizes that gave it.
- Browsing during a recording lands under "probably unrelated".
- Automated tests prove three things: the terminal never opens if the event check fails, a process that starts during the snapshot is counted once, and one lost event puts "INCOMPLETE" at the top.

**You'll learn:** event tracing, process trees, matching events by time.
**Your change:** add one line to the report summary, such as how long the recording lasted.
**Main risk:** missed or wrongly linked events. This is the hardest milestone, so tasks 1 to 3 come before any interface work.

---

## 6. Launch milestones

### M6: Windows launch
- **Installer:** polish the NSIS installer from M3 and M4.
- **Automated builds:** pushing a version tag makes GitHub Actions build, test and draft a release with checksums. You publish it by hand. GitHub also signs a proof of which code the file was built from, without any key of ours.
- **Updates:** by hand. You download the new installer and open it, and it keeps blocks and history. Mukhbir never contacts a server. An automatic updater was planned, but it needs a private key that someone keeps safe for as long as anyone uses Mukhbir, and that was too much for a small project.
- **Repo pages:** README with a demo GIF recorded **in demo mode**, a privacy page, limits, licence, credits for DB-IP and `SECURITY.md`.

**Code signing**

| Option | Cost | Fits this project? |
|---|---|---|
| Unsigned | Free | **First release.** Windows shows a SmartScreen warning. |
| [SignPath Foundation](https://signpath.org/terms) | Free | **Apply after the first release.** It needs an open-source licence, an existing release and some reputation. Approval isn't guaranteed. |
| [Microsoft Store, MSIX package](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options) | Free signing | Maybe later. It needs different packaging, and our helper may not be accepted. |
| Azure Artifact Signing | About $9.99 a month | **No.** Individuals must be in the US or Canada. |
| Standard (OV) certificate | $150 to $300 a year | Only if you decide to pay |

Even a paid certificate [doesn't remove SmartScreen warnings straight away](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation).

**Done when:** one of GitHub's throwaway Windows computers can install, use, update and uninstall Mukhbir, with no rules left behind. The plan was a clean virtual machine with normal Windows, but that is skipped. So a first install on Windows 10 or 11 Home, with SmartScreen and without WebView2, stays untested.
**You'll learn:** release engineering. **Main risk:** antivirus false alarms. We publish checksums and report them to the vendors.

**Found in M5:** a virus scanner can keep a new program's files open for a while. Tauri's own installer check took the scanner for Mukhbir, tried to close it, and gave up. Ours looks only for Mukhbir, by its file name, so it also closes a copy that runs from another folder.

### M7: Linux launch (not started)
- Add `/proc` capture, then an eBPF helper for Install Watch and domains.
- Ship `.deb` and AppImage, starting with Ubuntu. No signing cost.
- Hide blocking and say why. nfqueue is a later project.

**Done when:** the M1, M2, M3 and M5 checks pass in an Ubuntu virtual machine.
**You'll learn:** `/proc`, eBPF and Linux capabilities. **Main risk:** the globe on some graphics drivers.

### M8: macOS, view-only (not started)
- Add connection capture for your own apps. Keep the list, globe and alerts.
- GitHub's free macOS machines can build it and run automated tests.
- Notarization needs the paid programme at [$99 a year](https://v2.tauri.app/distribute/sign/macos/). Without it, users must go to [System Settings and choose Open Anyway](https://developer.apple.com/news/?id=saqachfa).

**Done when:** you've run the M1 to M3 checks on a real Mac. Until then, it's published only as an untested preview, or not at all.
**You'll learn:** macOS permissions and packaging. **Main risk:** no Mac for daily testing.

### Where each thing can be tested

| Place | What to test there |
|---|---|
| A real Windows laptop | Everything on Windows, including real UAC prompts |
| GitHub's throwaway Windows computers | Install, update, uninstall, and blocking without a third-party firewall |
| Ubuntu virtual machine | All of Linux except real graphics drivers. WSL isn't a good stand-in for eBPF. |
| GitHub's Mac machines | Builds and automated tests |
| **A real Mac** | Security prompts, notifications, globe speed, menu bar and any Network Extension |

---

## 7. Testing plan

| Level | What | Where |
|---|---|---|
| Unit | Identity, geo lookup, alert rules, process trees, rule checks, database upgrades | Every push |
| Interface | Vitest component tests, including hostile names | Every push |
| Windows integration | Open a real local connection and find it in the table | Every push, on GitHub's Windows machine |
| Firewall and ETW | Real add, block, undo and remove-all | GitHub's throwaway Windows machine, **then** your laptop |
| Manual | Checklist for each milestone | You |

**Testing blocks safely**
1. Tests that change the firewall run only when a special setting is on, and it's off on your laptop.
2. We only ever block a copied test program, never a real app.
3. We save a list of your firewall rules before and after. The only differences allowed are Mukhbir's.
4. **Emergency undo**, from an admin PowerShell: `Get-NetFirewallRule -Group Mukhbir | Remove-NetFirewallRule`

**Keeping your data out of the public repo**

Nothing real from your laptop goes into commits, commit messages, test files, pull requests, CI logs or screenshots. That covers IPs, app lists, your Windows username, file paths and databases.

- **Made-up data only.** Tests use addresses reserved for documentation (`192.0.2.x`, `198.51.100.x`, `203.0.113.x`, `2001:db8::`), `example.com`, invented apps and a small fake location file.
- **Real results stay in this terminal.** Pull requests say only whether each manual check passed.
- **CI prints no connection lists.** Even on GitHub's machines, tests report counts and pass or fail.
- **An automatic check before each commit and push** looks for your username, computer name, home folder and database files. The private words it looks for stay in a file that git ignores. CI runs a second check for any IP outside the approved ranges.
- **Screenshots and the demo GIF** come from demo mode, which shows only made-up connections.
- CodeRabbit receives the code changes it reviews, so this check runs before it too.

**Quality gate for every milestone, and for both M1 pull requests**

| Your requirement | Tools |
|---|---|
| Tests, linting, types | `cargo test`, `clippy`, `rustfmt`, Vitest, ESLint, `tsc` in GitHub Actions ([free for public repos](https://docs.github.com/en/billing/concepts/product-billing/github-actions)) |
| Reviews | CodeRabbit CLI ([3 per hour on the free plan](https://docs.coderabbit.ai/management/plans)), so one batched review per pull request and one after fixes. Then `/security-review`. |
| Dependency audit | `cargo-deny`, `npm audit` |
| Security scan | CodeQL, which [supports Rust](https://github.blog/changelog/2025-10-14-codeql-scanning-rust-and-c-c-without-builds-is-now-generally-available/) and TypeScript |
| Secret scan | Gitleaks, plus GitHub's push protection |
| Manual checklist | A file in the repo that you tick off |

Every bug gets a test that fails before the fix. I'll show you the real output, including failures and any finding I reject, with my reason.

---

## 8. Threat model

| Threat | Protection |
|---|---|
| **Command injection** through app names or paths | No shell or built-up command text. The helper calls the firewall API with typed values, and accepts only a full path to an existing local `.exe`. Tests use names with quotes, `&`, `;` and odd Unicode. |
| **Misuse of admin rights** | The helper has a short fixed command list, checks every request itself, and exits when done. It can't run programs or edit other rules. It lives in Program Files, and loads libraries only from Windows itself. The uninstaller starts it only from the folder where Mukhbir was installed. |
| **Another program talking to the helper** | In M4 there is no way to talk to it: it takes one command at the start, checks it, and ends. From M5, the pipe has a random name, allows only your account, rejects remote computers and checks that the caller is Mukhbir. Windows' [default pipe settings let everyone read](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights), so we set our own. |
| **Websites reaching a local server** | There isn't one. The interface also blocks all outside pages and requests. |
| **Malicious names in the interface** | Names appear as plain text, never as HTML. Long names are cut and hidden direction-changing characters are made visible. Globe labels get the same treatment. |
| **Fake app or package names** | The path and publisher appear beside the name, and unsigned apps are marked. Scripts are identified by location as well as package name. |
| **A trusted app swapped for another** | A changed publisher or missing signature triggers a new alert (M3). |
| **Database tampering** | The database is never trusted for admin actions. Undo checks the real firewall rule first. Malware running as you could still edit history, and we say so. |
| **Fake installers** | Checksums, and a proof from GitHub of which code each file was built from. Releases start from an empty computer, with GitHub Actions pinned to exact versions. There is no updater that could be misused. |
| **Poisoned dependencies** | Lockfiles, few dependencies, npm scripts blocked, GitHub Actions pinned to exact versions, audits on every push |
| **Your history leaking** | Local only, no full command lines, no crash uploads, and a preview before any export |

---

## 9. Honest limits

Mukhbir **cannot**:
- See what was sent, or prove that something is malicious.
- Catch every short connection without admin recording.
- Show UDP or QUIC destinations without admin recording. Much browser traffic uses QUIC.
- Tell which browser tab or VS Code extension made a connection.
- See inside a VPN or proxy. It shows the VPN's server.
- Reliably see traffic from Docker, WSL or virtual machines.
- Resist malware that has admin rights, or that hides inside a trusted app.
- Know a server's true location or always know its domain.
- See anything from when it wasn't running.

**Script and app alerts will miss:**
- **A bad dependency inside a known script.** If `vite` is known and one of its plugins starts sending data, it still looks like `vite`. Install Watch or the connection list may show the new server, but there's no new-script alert.
- A known script whose contents change at the same location.
- Which inline or piped script ran. It can only say "not identified".
- Scripts that finish between two checks, since alerts use polling.
- Scripts run by another user or as admin, when Windows won't let us read their command line.
- A script that disguises its own command line.
- An unsigned app replaced by another unsigned app at the same path.
- An app that uses only UDP.
- A replaced app whose file can't be read. It's only marked "couldn't check".
- A replaced app that hides itself from other programs, renames its own file and puts the real one back.
- Harmful software that runs as you and adds its own certificate to the ones Windows trusts.
- A revoked certificate, because checking that would mean asking an outside server.

It's a visibility tool, not an antivirus.

**Not confirmed yet**
- ~~Whether a long, busy recording loses events.~~ On GitHub's Windows computer, an `npm install` of 570 packages lost none, with up to 256 buffers of 64 KB. Windows sends only the seven kinds of events we use, which keeps the load small.
- Whether SignPath accepts our bundled CC BY data. *Asked in M6.*
- Whether Apple's Network Extension strictly needs the paid programme. I expect so, but the page I read didn't state it clearly.
