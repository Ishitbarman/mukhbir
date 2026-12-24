//! Records real installs with the real helper. It needs admin rights and changes nothing for
//! good, but it installs packages. So it runs only on throwaway computers, through
//! `scripts/test-record.ps1`. It prints pass or fail and counts, never what the computer did.
//!
//! It isn't an ordinary test, because Mukhbir also has to start itself as its own self-test.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    if mukhbir_platform::ran_self_test() {
        return std::process::ExitCode::SUCCESS;
    }
    if std::env::var("MUKHBIR_RECORD").as_deref() != Ok("1") {
        println!("SKIPPED: real recordings run only through scripts/test-record.ps1");
        return std::process::ExitCode::SUCCESS;
    }
    match windows::run() {
        Ok(0) => {
            println!("\nAll checks passed.");
            std::process::ExitCode::SUCCESS
        }
        Ok(failed) => {
            println!("\n{failed} check(s) FAILED");
            std::process::ExitCode::FAILURE
        }
        Err(problem) => {
            println!("STOPPED: {problem}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    use mukhbir_core::{History, Locations, Recording, Report, Server};
    use mukhbir_ipc::EventKind;
    use mukhbir_platform::WindowsRecorder;

    type Result<T> = std::result::Result<T, String>;

    /// Reserved for documentation, so nothing ever answers.
    const NOWHERE: &str = "192.0.2.1";

    fn text(error: impl std::fmt::Display) -> String {
        error.to_string()
    }

    /// A PowerShell single-quoted string literal.
    fn quoted(path: &Path) -> String {
        format!("'{}'", path.display().to_string().replace('\'', "''"))
    }

    #[derive(Default)]
    struct Checks {
        failed: u32,
    }

    impl Checks {
        fn check(&mut self, passed: bool, what: &str) {
            println!("{}  {what}", if passed { "PASS" } else { "FAIL" });
            self.failed += u32::from(!passed);
        }
    }

    pub fn run() -> Result<u32> {
        let folder = PathBuf::from(std::env::var("MUKHBIR_RECORD_FOLDER").map_err(text)?);
        let mut history = History::open(&folder.join("history.db")).map_err(text)?;
        let mut checks = Checks::default();
        installs(&folder, &mut history, &mut checks)?;
        crash(&folder, &mut checks)?;
        limits(&folder, &mut checks)?;
        stress(&folder, &mut history, &mut checks)?;
        checks.check(is_session_gone(), "no trace session is left behind");
        Ok(checks.failed)
    }

    /// Runs one command in the recording terminal, and waits until it's done.
    fn record(folder: &Path, command: &str, patience: Duration) -> Result<Recording> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let done = folder.join(format!("done-{}.txt", NEXT.fetch_add(1, Ordering::Relaxed)));
        let script = format!("{command}\nSet-Content -LiteralPath {} done", quoted(&done));
        let args = [
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
        ];
        let mut terminal_args: Vec<String> = args.map(String::from).to_vec();
        terminal_args.push(script);
        let live = WindowsRecorder { terminal_args }
            .start_unchecked(None, 0)
            .map_err(text)?;
        let until = Instant::now() + patience;
        while !done.exists() && !live.has_ended() {
            if Instant::now() > until {
                return Err("the command in the terminal took too long".into());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        live.stop().map_err(text)
    }

    fn server<'a>(report: &'a Report, name: &str) -> Option<&'a Server> {
        report.servers.iter().find(|server| server.name == name)
    }

    /// The titles from the terminal down to the first program that contacted this server.
    fn chain<'a>(report: &'a Report, server: &Server) -> Vec<&'a str> {
        let mut next = server.processes.first().copied();
        let mut chain = Vec::new();
        while let Some(index) = next {
            chain.push(report.processes[index].title.as_str());
            next = report.processes[index].parent;
        }
        chain.reverse();
        chain
    }

    fn installs(folder: &Path, history: &mut History, checks: &mut Checks) -> Result<()> {
        let project = folder.join("project");
        let install = format!(
            "Set-Location {}; Remove-Item -Recurse -Force node_modules -ErrorAction Ignore; \
             npm.cmd install --no-audit --no-fund",
            quoted(&project)
        );
        let one = |history: &mut History| -> Result<Report> {
            let recording = record(folder, &install, Duration::from_secs(120))?;
            let linked = recording.link(&Locations::default());
            Ok(history.save_recording(&linked).map_err(text)?.1)
        };

        let first = one(history)?;
        checks.check(
            first.incomplete.is_empty(),
            "the first recording is complete",
        );
        first
            .incomplete
            .iter()
            .for_each(|reason| println!("      {reason}"));
        let found = server(&first, "example.com");
        checks.check(
            found.is_some(),
            "it names the server that a short child contacted",
        );
        if let Some(found) = found {
            checks.check(found.is_new, "that server is new");
            checks.check(
                found.domain_source.as_deref() == Some("dns"),
                "its name came from DNS",
            );
            let chain = chain(&first, found);
            println!("      {}", chain.join(" > "));
            let terminal = chain.first() == Some(&"powershell.exe");
            let ends = chain.last().is_some_and(|last| last.starts_with("node"));
            checks.check(
                terminal && ends && chain.len() >= 4,
                "the whole chain is there",
            );
        }
        let registry = server(&first, "registry.npmjs.org");
        checks.check(
            registry.is_some_and(|r| r.is_new),
            "a normal package shows the npm registry",
        );
        println!("      {} programs in the recording", first.processes.len());

        let second = one(history)?;
        checks.check(
            second.incomplete.is_empty(),
            "the second recording is complete",
        );
        let again = server(&second, "example.com");
        checks.check(
            again.is_some_and(|s| !s.is_new),
            "the second time, the server isn't new",
        );
        Ok(())
    }

    /// The helper ends without cleaning up. `limits` then records again, right after this.
    fn crash(folder: &Path, checks: &mut Checks) -> Result<()> {
        let kill = "Stop-Process -Name mukhbir-helper -Force; Start-Sleep 5";
        let recording = record(folder, kill, Duration::from_secs(60))?;
        let report = recording
            .link(&Locations::default())
            .report(&Default::default());
        checks.check(
            report
                .incomplete
                .first()
                .is_some_and(|reason| reason.contains("ended before")),
            "a crashed helper makes the report incomplete",
        );
        checks.check(
            !is_session_gone(),
            "a crash really leaves a trace session behind",
        );
        Ok(())
    }

    /// What the plan needs to know about the edges of what Windows reports.
    fn limits(folder: &Path, checks: &mut Checks) -> Result<()> {
        let fake_parent = include_str!("fake-parent.ps1");
        let script = folder.join("fake-parent.ps1");
        std::fs::write(&script, fake_parent).map_err(text)?;
        let command = format!(
            "$c = [Net.Sockets.TcpClient]::new(); try {{ $c.ConnectAsync('{NOWHERE}', 443).Wait(3000) }} catch {{}}; \
             try {{ $c.ConnectAsync('127.0.0.1', 1).Wait(3000) }} catch {{}}; \
             & {}",
            quoted(&script)
        );
        let recording = record(folder, &command, Duration::from_secs(60))?;
        let seen = recording.events.iter().any(|event| {
            matches!(&event.kind, EventKind::Connected { to, .. } if to.ip().to_string() == NOWHERE)
        });
        println!(
            "      A connection that nobody answers is reported: {}",
            if seen { "yes" } else { "no" }
        );
        let report = recording
            .link(&Locations::default())
            .report(&Default::default());
        let faked = report.processes.iter().find(|p| p.parent_differs);
        checks.check(
            faked.is_some_and(|p| p.title == "PING.EXE" && p.depth == 1),
            "a program that names another parent is still found",
        );
        Ok(())
    }

    fn stress(folder: &Path, history: &mut History, checks: &mut Checks) -> Result<()> {
        let project = folder.join("stress");
        std::fs::create_dir_all(&project).map_err(text)?;
        std::fs::write(
            project.join("package.json"),
            r#"{"name":"stress","private":true}"#,
        )
        .map_err(text)?;
        let install = format!(
            "Set-Location {}; npm.cmd install --ignore-scripts --no-audit --no-fund jest webpack \
             webpack-dev-server eslint typescript vite react react-dom next express @babel/preset-env",
            quoted(&project)
        );
        let started = Instant::now();
        // GitHub's computers vary a lot. This took from 216 to over 300 seconds.
        let recording = record(folder, &install, Duration::from_secs(600))?;
        let took = started.elapsed().as_secs();
        let packages = count_packages(&project.join("node_modules"));
        let (events, losses) = (recording.events.len(), recording.losses.clone());
        println!("      {packages} packages, {events} events, {took} seconds");
        println!("      Lost: {losses:?}");
        checks.check(packages > 300, "the large install has hundreds of packages");
        checks.check(
            losses == Default::default(),
            "a large install loses nothing",
        );
        let linked = recording.link(&Locations::default());
        let report = history.save_recording(&linked).map_err(text)?.1;
        report
            .incomplete
            .iter()
            .for_each(|reason| println!("      {reason}"));
        checks.check(report.incomplete.is_empty(), "its report is complete");
        Ok(())
    }

    fn count_packages(folder: &Path) -> usize {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return 0;
        };
        let one = |entry: std::fs::DirEntry| match entry.file_name().to_string_lossy() {
            name if name.starts_with('.') => 0,
            name if name.starts_with('@') => count_packages(&entry.path()),
            _ => 1,
        };
        entries.flatten().map(one).sum()
    }

    fn is_session_gone() -> bool {
        let list = Command::new("logman").args(["query", "-ets"]).output();
        list.is_ok_and(|list| {
            list.status.success()
                && !String::from_utf8_lossy(&list.stdout).contains("MukhbirInstallWatch")
        })
    }
}
