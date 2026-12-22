//! Finds which script a program like `node.exe` was asked to run.
//!
//! Command lines can hold passwords and tokens. So this only ever picks out one argument, and
//! only when its position says that it must be the script. The caller then checks that it is a
//! real file. Anything uncertain is "not identified".

/// Programs that run other people's scripts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptHost {
    Node,
    Bun,
    Deno,
    Python,
    WindowsPowerShell,
    PowerShell7,
    Cmd,
    WindowsScript,
    Java,
}

impl ScriptHost {
    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.to_lowercase();
        let name = name.strip_suffix(".exe").unwrap_or(&name);
        Some(match name {
            "node" => Self::Node,
            "bun" => Self::Bun,
            "deno" => Self::Deno,
            "py" | "pyw" => Self::Python,
            "powershell" => Self::WindowsPowerShell,
            "pwsh" => Self::PowerShell7,
            "cmd" => Self::Cmd,
            "wscript" | "cscript" => Self::WindowsScript,
            "java" | "javaw" => Self::Java,
            // Covers python, pythonw, python3 and python3.13.
            _ => {
                let version = name.strip_prefix("python")?;
                let version = version.strip_prefix('w').unwrap_or(version);
                let is_version = version.bytes().all(|b| b.is_ascii_digit() || b == b'.');
                return is_version.then_some(Self::Python);
            }
        })
    }

    /// True when its scripts usually belong to an npm package.
    pub fn uses_npm_packages(self) -> bool {
        matches!(self, Self::Node | Self::Bun | Self::Deno)
    }
}

/// The argument that names the script. `args` doesn't include the program itself.
pub fn script_argument(host: ScriptHost, args: &[String]) -> Option<&str> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match host {
        ScriptHost::Node => node(&args),
        // The word `run` is optional, and flags can come before it.
        ScriptHost::Bun => match plain_first(&args)? {
            "run" => {
                let run = args.iter().position(|arg| *arg == "run")?;
                plain_first(&args[run + 1..])
            }
            script => Some(script),
        },
        ScriptHost::Deno => plain_first(args.strip_prefix(&["run"])?),
        ScriptHost::Python => python(&args),
        ScriptHost::WindowsPowerShell => powershell(&args, false),
        ScriptHost::PowerShell7 => powershell(&args, true),
        ScriptHost::Cmd => cmd(&args),
        ScriptHost::WindowsScript => args.iter().find(|arg| !arg.starts_with('/')).copied(),
        ScriptHost::Java => java(&args),
    }
}

/// Skips flags like `--watch` and `--name=value`. A flag we don't know might take the next
/// argument as its value, so then we give up.
fn after_flags<'a>(args: &[&'a str], with_value: &[&str], alone: &[&str]) -> Option<&'a str> {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if !arg.starts_with('-') {
            return Some(arg);
        }
        if arg.starts_with("--eval=") || arg.starts_with("--print=") {
            return None; // Typed-in code, so what follows isn't the script.
        }
        if with_value.contains(arg) {
            args.next()?;
        } else if !(alone.contains(arg) || arg.starts_with("--") && arg.contains('=')) {
            return None;
        }
    }
    None
}

fn plain_first<'a>(args: &[&'a str]) -> Option<&'a str> {
    const ALONE: &[&str] = &[
        "--allow-all",
        "-A",
        "--allow-net",
        "--allow-read",
        "--allow-write",
        "--allow-env",
        "--allow-run",
        "--watch",
        "--hot",
        "--quiet",
        "-q",
        "--no-check",
        "--bun",
        "-b",
    ];
    after_flags(args, &[], ALONE)
}

fn node<'a>(args: &[&'a str]) -> Option<&'a str> {
    const WITH_VALUE: &[&str] = &[
        "-r",
        "--require",
        "--import",
        "--loader",
        "--experimental-loader",
        "-C",
        "--conditions",
        "--title",
        "--env-file",
        "--env-file-if-exists",
        "--max-old-space-size",
    ];
    const ALONE: &[&str] = &[
        "--inspect",
        "--inspect-brk",
        "--watch",
        "--no-warnings",
        "--enable-source-maps",
        "--trace-warnings",
        "--trace-deprecation",
        "--no-deprecation",
        "--expose-gc",
        "--expose_gc",
        "--preserve-symlinks",
        "--experimental-strip-types",
        "--experimental-transform-types",
        "--experimental-vm-modules",
        "--use-system-ca",
        "--",
    ];
    after_flags(args, WITH_VALUE, ALONE)
}

fn python<'a>(args: &[&'a str]) -> Option<&'a str> {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let Some(flags) = arg.strip_prefix('-') else {
            return Some(arg);
        };
        if flags.is_empty() || flags.starts_with('-') {
            return None; // `-` reads the code from a pipe.
        }
        // Short flags can be joined, as in `-Bu`. The launcher `py` also has `-3.13`.
        let is_launcher_version = flags.bytes().all(|b| b.is_ascii_digit() || b == b'.');
        if is_launcher_version {
            continue;
        }
        match flags.find(|flag| "cmWX".contains(flag)) {
            None if flags.bytes().all(|b| b"bBdEiIOPqsSuvx".contains(&b)) => {}
            // `-W` and `-X` take a value, either joined on or as the next argument.
            Some(at) if "WX".contains(&flags[at..=at]) => {
                if at + 1 == flags.len() {
                    args.next()?;
                }
            }
            _ => return None, // `-c` is typed-in code, and `-m` names a module, not a file.
        }
    }
    None
}

fn powershell<'a>(args: &[&'a str], first_is_file: bool) -> Option<&'a str> {
    const ALONE: &[&str] = &[
        "noprofile",
        "nop",
        "nologo",
        "nol",
        "noninteractive",
        "noni",
        "noexit",
        "noe",
        "sta",
        "mta",
    ];
    const WITH_VALUE: &[&str] = &[
        "executionpolicy",
        "ep",
        "ex",
        "exec",
        "windowstyle",
        "w",
        "version",
        "v",
        "workingdirectory",
        "wd",
    ];
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let Some(name) = arg.strip_prefix(['-', '/']) else {
            return first_is_file.then_some(arg);
        };
        let name = name.to_lowercase();
        if name == "file" || name == "f" {
            return args.next().copied();
        } else if WITH_VALUE.contains(&name.as_str()) {
            args.next()?;
        } else if !ALONE.contains(&name.as_str()) {
            return None; // Includes typed-in and encoded commands.
        }
    }
    None
}

fn cmd<'a>(args: &[&'a str]) -> Option<&'a str> {
    let mut args = args.iter().skip_while(|arg| {
        matches!(
            arg.to_lowercase().as_str(),
            "/d" | "/s" | "/q" | "/v:on" | "/v:off"
        )
    });
    let run = args.next()?.to_lowercase();
    let script = args.next()?;
    let lower = script.to_lowercase();
    let is_batch_file = lower.ends_with(".bat") || lower.ends_with(".cmd");
    (matches!(run.as_str(), "/c" | "/k") && is_batch_file).then_some(script)
}

fn java<'a>(args: &[&'a str]) -> Option<&'a str> {
    const WITH_VALUE: &[&str] = &[
        "-cp",
        "-classpath",
        "--class-path",
        "-p",
        "--module-path",
        "--add-modules",
        "--add-opens",
        "--add-exports",
    ];
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if *arg == "-jar" {
            return args.next().copied();
        }
        if WITH_VALUE.contains(arg) {
            args.next()?;
        } else if !arg.starts_with('-') {
            return None; // The name of a class, not a file.
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(name: &str, args: &[&str]) -> Option<String> {
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        script_argument(ScriptHost::from_name(name).unwrap(), &args).map(Into::into)
    }

    #[test]
    fn recognises_script_hosts() {
        for name in [
            "node.exe",
            "NODE.EXE",
            "python.exe",
            "pythonw.exe",
            "python3.13.exe",
            "py.exe",
            "pwsh.exe",
            "javaw.exe",
        ] {
            assert!(ScriptHost::from_name(name).is_some(), "{name}");
        }
        for name in [
            "demo.exe",
            "nodepad.exe",
            "python-helper.exe",
            "svchost.exe",
            "",
        ] {
            assert_eq!(ScriptHost::from_name(name), None, "{name}");
        }
    }

    #[test]
    fn finds_the_script() {
        for (name, args, script) in [
            ("node.exe", &["a.js", "--port", "80"][..], "a.js"),
            (
                "node.exe",
                &["--require", "setup.js", "--watch", "a.js"],
                "a.js",
            ),
            ("node.exe", &["--max-old-space-size=4096", "a.js"], "a.js"),
            ("bun.exe", &["run", "a.ts"], "a.ts"),
            ("bun.exe", &["a.ts", "run"], "a.ts"),
            ("bun.exe", &["--watch", "run", "a.ts"], "a.ts"),
            ("deno.exe", &["run", "--allow-net", "a.ts"], "a.ts"),
            (
                "python.exe",
                &["-Bu", "-X", "utf8", "-Wignore", "a.py", "-c"],
                "a.py",
            ),
            ("py.exe", &["-3.13", "a.py"], "a.py"),
            (
                "powershell.exe",
                &["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "a.ps1"],
                "a.ps1",
            ),
            ("pwsh.exe", &["-nop", "a.ps1"], "a.ps1"),
            ("cmd.exe", &["/d", "/s", "/c", "a.cmd", "x"], "a.cmd"),
            ("wscript.exe", &["//B", "a.vbs"], "a.vbs"),
            (
                "java.exe",
                &["-Xmx1g", "-cp", "lib", "-jar", "a.jar"],
                "a.jar",
            ),
        ] {
            assert_eq!(find(name, args).as_deref(), Some(script), "{name} {args:?}");
        }
    }

    #[test]
    fn typed_in_code_is_not_a_script() {
        for (name, args) in [
            ("node.exe", &["-e", "secret"][..]),
            ("node.exe", &["--eval", "secret"]),
            ("node.exe", &["-p", "secret"]),
            ("node.exe", &["--eval=secret", "a.js"]),
            ("node.exe", &["--print=secret", "a.js"]),
            ("bun.exe", &["--eval=secret", "a.js"]),
            ("node.exe", &["-"]),
            ("node.exe", &[]),
            ("deno.exe", &["eval", "secret"]),
            ("python.exe", &["-c", "secret"]),
            ("python.exe", &["-Bc", "secret"]),
            ("python.exe", &["-m", "module"]),
            ("python.exe", &["-"]),
            ("powershell.exe", &["secret"]),
            ("powershell.exe", &["-Command", "secret"]),
            ("powershell.exe", &["-enc", "secret"]),
            ("powershell.exe", &["-EncodedCommand", "secret"]),
            ("pwsh.exe", &["-c", "secret"]),
            ("cmd.exe", &["/c", "echo", "secret"]),
            ("java.exe", &["com.example.Main", "secret"]),
        ] {
            assert_eq!(find(name, args), None, "{name} {args:?}");
        }
    }

    /// A flag we don't know could be followed by a password.
    #[test]
    fn gives_up_after_an_unknown_flag() {
        assert_eq!(find("node.exe", &["--new-flag", "secret", "a.js"]), None);
        assert_eq!(find("python.exe", &["--new-flag", "secret"]), None);
        assert_eq!(
            find("powershell.exe", &["-NewFlag", "secret", "-File", "a.ps1"]),
            None
        );
    }
}
