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

/// `started` is the start time we already know, in milliseconds since 1970.
pub fn identify(name: &str, pid: u32, started: i64) -> Script {
    let Some(host) = ScriptHost::from_name(name) else {
        return Script::NotAHost;
    };
    let pid = Pid::from_u32(pid);
    let Ok(mut system) = System::new() else {
        return Script::NotIdentified;
    };
    let what = ProcessRefreshKind::nothing()
        .with_cmd(UpdateKind::Always)
        .with_cwd(UpdateKind::Always);
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, what);
    let Some(process) = system.process(pid) else {
        return Script::NotIdentified;
    };
    // The process ID may belong to another program by now.
    if process.start_time() as i64 != started / 1000 {
        return Script::NotIdentified;
    }
    let Some((_program, args)) = process.cmd().split_first() else {
        return Script::NeedsAdmin;
    };
    find(host, args, process.cwd())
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
    // This only rewrites the text, for example to remove `..`. It doesn't touch the disk.
    let path = std::path::absolute(joined).ok()?;
    (is_on_a_local_drive(&path) && path.is_file()).then_some(path)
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
    script
        .ancestors()
        .skip(1)
        .take(MAX_FOLDERS_UP)
        // Above this folder is a different package: the one that installed this one.
        .take_while(|folder| !folder.ends_with("node_modules"))
        .find_map(|folder| {
            let path = folder.join("package.json");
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
        assert_eq!(identified(&["-e", "folder/a.js"], folder.path()), None);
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
