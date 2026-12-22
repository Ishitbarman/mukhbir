# Manual checklist: M1b, details and history

Record only pass or fail here. Never paste real IP addresses, app names or paths into this repo.

Run the commands in a second PowerShell window while Mukhbir is open. Each connection lasts up to 20 seconds.

- [x] Rows show a country and a network owner.
- [x] A `svchost` row shows the name of its Windows service. The UDP tab usually has several.
- [x] A script appears as `node: hello-mukhbir.js`. The file goes in the temporary folder, because inside a project Mukhbir shows the project's package name instead.
      `cd $env:TEMP`
      `Set-Content hello-mukhbir.js "require('net').connect(443,'example.com'); setTimeout(process.exit,20000)"`
      `node hello-mukhbir.js`
- [x] Typed-in code appears as `node: script not identified`.
      `node -e "require('net').connect(443,'example.com'); setTimeout(process.exit,20000)"`
- [x] After closing and reopening Mukhbir, earlier connections are still under History.
- [x] Search, sorting, "Group by app" and the details panel work.
- [x] "Delete everything" empties the history, apart from connections that are open right now. Try this last.
