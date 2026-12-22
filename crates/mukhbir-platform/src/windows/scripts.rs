//! Finds the script that a program like `node.exe` is running.
//!
//! The command line is read, one argument is picked out, and the rest is thrown away. It can
//! hold passwords, so never store, log or show it.

use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf, Prefix};

use mukhbir_core::{Script, ScriptHost, script_argument};
use serde::Deserialize;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::core::HSTRING;

const MAX_PACKAGE_FILE_BYTES: u64 = 1024 * 1024;
const MAX_FOLDERS_UP: usize = 8;
const MAX_LINKS: usize = 32;

/// `started` is the start time we already know, in milliseconds since 1970. `None` means that
/// it couldn't be read this time, so it's worth trying again.
pub fn identify(name: &str, pid: u32, started: i64) -> Option<Script> {
    let Some(host) = ScriptHost::from_name(name) else {
        return Some(Script::NotAHost);
    };
    let pid = Pid::from_u32(pid);
    let mut system = System::new().ok()?;
    let what = ProcessRefreshKind::nothing()
        .with_cmd(UpdateKind::Always)
        .with_cwd(UpdateKind::Always);
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, what);
    let process = system.process(pid)?;
    // The process ID may belong to another program by now.
    if process.start_time() as i64 != started / 1000 {
        return None;
    }
    // Empty when Windows refuses, or when the process has only just started.
    let (_program, args) = process.cmd().split_first()?;
    Some(find(host, args, process.cwd()))
}

fn find(host: ScriptHost, args: &[OsString], folder: Option<&Path>) -> Script {
    let args: Vec<String> = args
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let script = script_argument(host, &args).and_then(|arg| existing_file(arg, folder));
    match script {
        Some(path) => Script::Identified {
            package: package_name(host, &path),
            path: path.to_string_lossy().into_owned(),
        },
        None => Script::NotIdentified,
    }
}

/// The full path, if `arg` is a real file. This is what stops a password from being mistaken
/// for a script.
fn existing_file(arg: &str, folder: Option<&Path>) -> Option<PathBuf> {
    let joined = match folder {
        Some(folder) => folder.join(arg),
        None if Path::new(arg).is_absolute() => PathBuf::from(arg),
        None => return None,
    };
    // `C:a.js` depends on a folder we can't know.
    if !joined.is_absolute() {
        return None;
    }
    // This only rewrites the text, for example to remove `..`. It doesn't touch the disk.
    let path = std::path::absolute(joined).ok()?;
    follow_links(&path)?.is_file().then_some(path)
}

/// Where `path` really is, or `None` if any part of it leads to another computer.
///
/// Opening a path follows its links, and a link can point to a network share. So each link is
/// read, which doesn't visit its target, and the target is checked before going on.
fn follow_links(path: &Path) -> Option<PathBuf> {
    let mut path = path.to_path_buf();
    for _ in 0..MAX_LINKS {
        if !is_on_a_local_drive(&path) {
            return None;
        }
        // From the drive down, so everything above the part we look at is already checked.
        let parts: Vec<&Path> = path.ancestors().collect();
        let mut first_link = None;
        for part in parts.into_iter().rev() {
            // Looks at the link itself. If we can't tell, `?` gives up, which is the safe side.
            if std::fs::symlink_metadata(part).ok()?.is_symlink() {
                first_link = Some(part);
                break;
            }
        }
        let Some(link) = first_link else {
            return Some(path);
        };
        let target = std::fs::read_link(link).ok()?;
        let rest = path.strip_prefix(link).ok()?;
        path = link_target(link, &target)?.join(rest);
    }
    None
}

fn link_target(link: &Path, target: &Path) -> Option<PathBuf> {
    // Windows often writes link targets as `\\?\C:\folder`.
    let text = target.to_str()?;
    let target = match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => Path::new(rest),
        _ => target,
    };
    std::path::absolute(link.parent()?.join(target)).ok()
}

/// Must be checked before touching the path. Just looking at `\\server\share\a.js` would make
/// Mukhbir itself connect to that server and sign in to it.
fn is_on_a_local_drive(path: &Path) -> bool {
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    const RAM_DISK: u32 = 6;
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return false;
    };
    let (Prefix::Disk(letter), Some(Component::RootDir)) = (prefix.kind(), parts.next()) else {
        return false;
    };
    let drive = HSTRING::from(format!("{}:\\", char::from(letter)));
    // SAFETY: `drive` is zero-terminated text that outlives the call.
    let kind = unsafe { GetDriveTypeW(&drive) };
    matches!(kind, REMOVABLE | FIXED | RAM_DISK)
}

#[derive(Deserialize)]
struct PackageFile {
    name: Option<String>,
}

/// The name in the nearest `package.json` that has one.
fn package_name(host: ScriptHost, script: &Path) -> Option<String> {
    if !host.uses_npm_packages() {
        return None;
    }
    // npm and pnpm link packages into place, so look around the real file.
    follow_links(script)?
        .ancestors()
        .skip(1)
        .take(MAX_FOLDERS_UP)
        // Above this folder is a different package: the one that installed this one.
        .take_while(|folder| !folder.ends_with("node_modules"))
        .find_map(|folder| {
            let path = follow_links(&folder.join("package.json"))?;
            // A pipe or a device could make us wait for ever.
            if !path.is_file() {
                return None;
            }
            let mut text = String::new();
            let file = File::open(path).ok()?;
            file.take(MAX_PACKAGE_FILE_BYTES)
                .read_to_string(&mut text)
                .ok()?;
            let package: PackageFile = serde_json::from_str(&text).ok()?;
            package.name.filter(|name| !name.is_empty())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identified(args: &[&str], folder: &Path) -> Option<(String, Option<String>)> {
        let args: Vec<OsString> = args.iter().map(Into::into).collect();
        match find(ScriptHost::Node, &args, Some(folder)) {
            Script::Identified { path, package } => {
                let file = Path::new(&path).file_name().unwrap();
                Some((file.to_string_lossy().into_owned(), package))
            }
            _ => None,
        }
    }

    fn write(folder: &Path, name: &str, text: &str) {
        let path = folder.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn names_the_script_and_its_package() {
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), "package.json", r#"{"name": "my-app"}"#);
        write(folder.path(), "a.js", "");
        write(
            folder.path(),
            "node_modules/vite/package.json",
            r#"{"name": "vite"}"#,
        );
        write(
            folder.path(),
            "node_modules/vite/dist/package.json",
            r#"{"type": "module"}"#,
        );
        write(folder.path(), "node_modules/vite/dist/cli.js", "");
        write(folder.path(), "node_modules/nameless/b.js", "");

        let found = |args| identified(args, folder.path());
        let some = |file: &str, package: Option<&str>| {
            Some((file.to_string(), package.map(str::to_string)))
        };
        assert_eq!(found(&["a.js"]), some("a.js", Some("my-app")));
        assert_eq!(
            found(&["node_modules/vite/dist/cli.js"]),
            some("cli.js", Some("vite"))
        );
        // It must not borrow the name of the app that installed it.
        assert_eq!(found(&["node_modules/nameless/b.js"]), some("b.js", None));
    }

    #[test]
    fn only_real_files_count_as_scripts() {
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), "folder/a.js", "");
        assert_eq!(identified(&["my-secret-token"], folder.path()), None);
        assert_eq!(identified(&["folder"], folder.path()), None);
        assert_eq!(identified(&["C:Cargo.toml"], folder.path()), None);
        assert_eq!(identified(&["-e", "folder/a.js"], folder.path()), None);
    }

    #[test]
    fn follows_links_on_this_computer() {
        let folder = tempfile::tempdir().unwrap();
        write(
            folder.path(),
            "store/vite/package.json",
            r#"{"name": "vite"}"#,
        );
        write(folder.path(), "store/vite/cli.js", "");
        // A junction, which is what npm and pnpm create. It needs no admin rights.
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J", "linked", r"store\vite"])
            .current_dir(folder.path())
            .output()
            .unwrap();
        assert!(made.status.success());
        let found = identified(&["linked/cli.js"], folder.path());
        assert_eq!(found, Some(("cli.js".into(), Some("vite".into()))));
    }

    #[test]
    fn a_link_that_cannot_be_read_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), "store/a.js", "");
        let run = |program: &str, args: &[&str]| {
            let mut command = std::process::Command::new(program);
            let output = command.args(args).current_dir(folder.path()).output();
            assert!(output.unwrap().status.success(), "{program} {args:?}");
        };
        run("cmd", &["/c", "mklink", "/J", "linked", "store"]);
        assert!(identified(&["linked/a.js"], folder.path()).is_some());
        // Nobody may open the link itself. Windows still lets everyone pass through it.
        run(
            "icacls",
            &["linked", "/deny", "*S-1-1-0:(S,RA,REA,RD)", "/L"],
        );
        let found = identified(&["linked/a.js"], folder.path());
        run("icacls", &["linked", "/remove:d", "*S-1-1-0", "/L"]);
        assert_eq!(found, None);
    }

    #[test]
    fn a_link_to_another_computer_is_refused() {
        let link = Path::new(r"C:\demo\link");
        let leads_to_local =
            |target: &str| is_on_a_local_drive(&link_target(link, Path::new(target)).unwrap());
        assert!(leads_to_local(r"\\?\C:\other"));
        assert!(leads_to_local(r"..\other"));
        for target in [r"\\server\share", r"\\?\UNC\server\share", r"\\.\pipe\demo"] {
            assert!(!leads_to_local(target), "{target}");
        }
    }

    #[test]
    fn never_looks_at_other_computers_or_devices() {
        for path in [
            r"\\server\share\a.js",
            "//server/share/a.js",
            r"\\?\UNC\server\share\a.js",
            r"\\.\pipe\demo",
            r"C:a.js",
            "a.js",
            "NUL",
        ] {
            assert!(!is_on_a_local_drive(Path::new(path)), "{path}");
        }
        assert!(is_on_a_local_drive(&std::env::temp_dir()));
    }
}
