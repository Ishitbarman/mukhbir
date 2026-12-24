# Privacy

Mukhbir shows you what your computer does online. So it has to be clear about what it does itself.

**Mukhbir sends nothing to anyone.** It has no telemetry, no account, no server, no crash reports and no update check.

## What it reads

- Which programs have network connections open, and to which addresses.
- The names, paths and signatures of those programs.
- For programs that run scripts, such as `node` and `python`, the command line. It keeps the script's path and package name, and throws the rest away, because command lines can contain passwords.
- During an Install Watch recording only: which programs start, where they connect, and which names they look up. This covers your whole computer until you press **Stop**.

It never reads the contents of your traffic.

## What it keeps

Everything is in one folder on your computer: `%LOCALAPPDATA%\io.github.ishitbarman.mukhbir`.

| What | How long |
|---|---|
| Connections | 90 days after they end |
| Install Watch reports | 90 days |
| Which apps, scripts and servers were seen before, and when first | Until you press **Delete everything** |
| Alerts, your settings, and a log of your blocks | Until you press **Delete everything**. Dismissed alerts go after 90 days. |

Any program that runs as you can read this folder, just like your browser history.

A saved report is an ordinary file in Downloads. Mukhbir shows you the exact text before it saves it, and doesn't delete it later.

## When something does go online

- **Downloading Mukhbir** from GitHub shows GitHub your IP address, like any download.
- **Installing it** on a computer without Microsoft's WebView2 downloads that from Microsoft. Windows 11 has it already.
- **Its self-test** before a recording connects to your own computer only.
- **Location lookups** use a file that comes with Mukhbir. Nobody learns which addresses you looked up.

## Removing everything

Uninstalling removes the program and its firewall rules. Your history stays, unless you tick **Delete the application data** while uninstalling, or press **Delete everything** first.
