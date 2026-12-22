# Manual checklist: M1a, live list

Record only pass or fail here. Never paste real IP addresses, app names or paths into this repo.

- [x] `npm run tauri dev`, run without admin, shows the apps I have open.
- [x] Three rows match the process ID and address shown by `netstat -ano`.
- [x] This command makes PowerShell appear within 2 seconds, and disappear after it ends:
      `$c=[Net.Sockets.TcpClient]::new('example.com',443); sleep 20; $c.Close()`
- [x] With Wi-Fi off, the app keeps running and the old rows clear.
