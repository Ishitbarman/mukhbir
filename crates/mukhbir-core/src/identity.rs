//! Decides when two programs, or two scripts, count as the same one.
//!
//! These keys are kept for good in the `first_seen` table. Changing the rules here would make
//! known apps look new, so a change needs a database upgrade too.

use crate::{ProcessInfo, Script};

/// Ignores version folders, so an update doesn't look like a new app.
pub fn app_key(process: &ProcessInfo) -> String {
    match &process.path {
        Some(path) => path_key(path),
        // A bare name proves much less than a path, so the two never match each other.
        None => format!("name:{}", ignoring_case(&process.name)),
    }
}

pub(crate) fn path_key(path: &str) -> String {
    format!("path:{}", without_versions(path))
}

/// True when Windows treats both as the same file.
pub fn same_file(a: &str, b: &str) -> bool {
    ignoring_case(a) == ignoring_case(b)
}

/// True when an update would move this program to a new folder.
pub(crate) fn has_version_folder(path: &str) -> bool {
    without_versions(path).contains('*')
}

/// The program, the script's place on disk and its package name. The place matters, because
/// any package can call itself "vite".
pub fn script_key(process: &ProcessInfo) -> Option<String> {
    let Script::Identified { path, package } = &process.script else {
        return None;
    };
    // JSON keeps the parts apart, whatever characters a package puts in its name.
    let parts = (app_key(process), without_versions(path), package);
    Some(serde_json::to_string(&parts).expect("text always converts to JSON"))
}

/// Gives the same text for names that Windows treats as the same file.
///
/// Like Windows, it compares other alphabets by their capital letters. It never turns a letter
/// into a plain A to Z, because that would let a lookalike match a known app.
fn ignoring_case(text: &str) -> String {
    text.chars()
        .map(|letter| {
            if letter.is_ascii() {
                return letter.to_ascii_lowercase();
            }
            let mut capital = letter.to_uppercase();
            match (capital.next(), capital.next()) {
                (Some(single), None) if !single.is_ascii() => single,
                _ => letter,
            }
        })
        .collect()
}

/// Replaces version numbers in folder names with `*`, which can't be part of a Windows path.
fn without_versions(path: &str) -> String {
    let path = ignoring_case(path).replace('/', "\\");
    let (folders, file) = path.rsplit_once('\\').unwrap_or(("", &path));
    let mut result = String::new();
    let mut parent = "";
    for folder in folders.split('\\').filter(|_| !folders.is_empty()) {
        result.push_str(&without_version(folder, parent));
        result.push('\\');
        parent = folder;
    }
    result + file
}

fn without_version(folder: &str, parent: &str) -> String {
    // Store apps: `name_1.2.3000.0_x64__publisher`.
    if parent == "windowsapps"
        && let Some((name, rest)) = folder.split_once('_')
        && let Some((version, rest)) = rest.split_once('_')
        && is_version(version)
    {
        return format!("{name}_*_{rest}");
    }
    for prefix in ["app-", "v", ""] {
        if folder.strip_prefix(prefix).is_some_and(is_version) {
            return format!("{prefix}*");
        }
    }
    folder.to_string()
}

/// `1.2` or longer. A single number, such as `2024`, could be part of a name.
fn is_version(text: &str) -> bool {
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    text.contains('.') && text.split('.').all(is_number)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(path: &str) -> ProcessInfo {
        ProcessInfo {
            name: "demo.exe".into(),
            path: Some(path.into()),
            ..Default::default()
        }
    }

    fn same_app(first: &str, second: &str) -> bool {
        app_key(&app(first)) == app_key(&app(second))
    }

    #[test]
    fn an_update_is_the_same_app() {
        for (old, new) in [
            (
                r"C:\Demo\app-1.0.9\demo.exe",
                r"C:\Demo\app-1.0.10\demo.exe",
            ),
            (r"C:\Demo\120.0.1\demo.exe", r"C:\Demo\121.0.0\demo.exe"),
            (r"C:\Demo\v22.1.0\demo.exe", r"C:\Demo\v24.0.0\demo.exe"),
            (
                r"C:\WindowsApps\Demo_1.2.3000.0_x64__abc\demo.exe",
                r"C:\WindowsApps\Demo_2.0.4000.0_x64__abc\demo.exe",
            ),
            (r"C:\Demo\demo.exe", r"c:\demo\DEMO.exe"),
        ] {
            assert!(same_app(old, new), "{old} and {new}");
        }
    }

    #[test]
    fn different_programs_stay_different() {
        for (first, second) in [
            (r"C:\Demo\demo.exe", r"C:\Other\demo.exe"),
            (r"C:\Demo 2024\demo.exe", r"C:\Demo 2025\demo.exe"),
            (r"C:\2024\demo.exe", r"C:\2025\demo.exe"),
            (r"C:\Demo\a-1.0.1\demo.exe", r"C:\Demo\b-1.0.1\demo.exe"),
            (r"C:\Demo\1.0.1\demo.exe", r"C:\Demo\app-1.0.1\demo.exe"),
            (
                r"C:\WindowsApps\Demo_1.0.3000.0_x64__abc\demo.exe",
                r"C:\WindowsApps\Demo_1.0.3000.0_x64__xyz\demo.exe",
            ),
        ] {
            assert!(!same_app(first, second), "{first} and {second}");
        }
    }

    #[test]
    fn a_bare_name_never_matches_a_path() {
        let named = |name: &str| ProcessInfo {
            name: name.into(),
            ..Default::default()
        };
        assert_ne!(app_key(&named("demo.exe")), app_key(&app("demo.exe")));
        assert_eq!(app_key(&named("demo.exe")), app_key(&named("Demo.EXE")));
    }

    #[test]
    fn scripts_differ_by_place_and_package() {
        let key = |path: &str, package: Option<&str>| {
            let mut node = app(r"C:\node\node.exe");
            node.script = Script::Identified {
                path: path.into(),
                package: package.map(Into::into),
            };
            script_key(&node).unwrap()
        };
        let vite = key(r"C:\a\vite.js", Some("vite"));
        assert_eq!(vite, key(r"c:\A\VITE.js", Some("vite")));
        assert_ne!(vite, key(r"C:\b\vite.js", Some("vite")));
        assert_ne!(vite, key(r"C:\a\vite.js", Some("other")));
        assert_ne!(vite, key(r"C:\a\vite.js", None));
        assert_eq!(script_key(&app(r"C:\node\node.exe")), None);
    }

    #[test]
    fn capital_letters_never_matter() {
        // Windows treats these as the same file, in any alphabet.
        assert!(same_app(r"C:\Ä\É.exe", r"c:\ä\é.exe"));
        assert!(same_app(r"C:\Ж\demo.exe", r"C:\ж\demo.exe"));
    }

    #[test]
    fn lookalike_letters_do_not_match_a_known_app() {
        // The same goes for a dotless "i" and an old form of "s".
        assert!(!same_app("C:\\kiss\\demo.exe", "C:\\k\u{131}ss\\demo.exe"));
        assert!(!same_app("C:\\kiss\\demo.exe", "C:\\kis\u{17F}\\demo.exe"));
        // The Kelvin sign turns into an ordinary "k" when lowercased, but Windows treats the
        // two as different files.
        assert!(!same_app("C:\\Kite\\demo.exe", "C:\\\u{212A}ite\\demo.exe"));
    }
}
