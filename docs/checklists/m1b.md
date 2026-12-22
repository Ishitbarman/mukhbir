# Manual checklist: M1b, details and history

Record only pass or fail here. Never paste real IP addresses, app names or paths into this repo.

- [ ] Rows show a country and a network owner.
- [ ] A `svchost` row shows the name of its Windows service. The UDP tab usually has several.
- [ ] A small script run with `node` appears under the script's name. For example, save this as `hello-mukhbir.js`:
      `require("net").connect(443, "example.com"); setTimeout(process.exit, 20000);`
- [ ] The same code run with `node -e` says "script not identified".
- [ ] After closing and reopening Mukhbir, earlier connections are still under History.
- [ ] Search, sorting, "Group by app" and the details panel work.
- [ ] "Delete everything" empties the history, apart from connections that are open right now.
