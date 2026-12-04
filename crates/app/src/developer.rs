//! Developer mode: an opt-in switch for power-user features that carry risk,
//! such as tools that reach a service outside its official API.
//!
//! It is off until the user turns it on, after reading what can happen. The
//! external tools are never bundled or installed by the app: the user
//! installs and signs in to each one, and the app only finds it here. Pure,
//! tested without a window.

use std::ffi::OsStr;
use std::path::PathBuf;

/// Id of the dock panel that lists the tools.
pub const PANEL_ID: &str = "developer";

/// What the user reads before turning the mode on.
pub const NOTICE: &str = "Developer mode unlocks tools that work outside a service's official API. \
They cost nothing to run, but they can break the service's terms of use, stop working without \
notice, and get an account limited or suspended. Nothing is installed for you: each tool is one \
you install and sign in to yourself. Use an account you can afford to lose.";

/// A program the user installs that a developer feature calls.
#[derive(Debug, PartialEq, Eq)]
pub struct ExternalTool {
    /// Stable and unique.
    pub id: &'static str,
    pub name: &'static str,
    /// The executable's name without an extension, looked up on `PATH`.
    pub program: &'static str,
    /// What the app uses it for.
    pub does: &'static str,
    /// What using it can cost the user.
    pub risk: &'static str,
    /// Where to get it.
    pub url: &'static str,
}

/// Every external tool, in the order the panel lists them. A new tool is one
/// more entry.
pub const TOOLS: &[ExternalTool] = &[ExternalTool {
    id: "xsh",
    name: "xsh",
    program: "xsh",
    does: "Reads X with your own browser session: timeline, search and the numbers of your posts, without the paid API.",
    risk: "Unofficial. It breaks X's terms of use, and X can limit or suspend the account it runs with.",
    url: "https://github.com/benoitpetit/xsh",
}];

/// Where each tool of `TOOLS` was found, in the same order.
pub type Found = Vec<Option<PathBuf>>;

/// The file `program` resolves to in the folders of `path` (a `PATH`
/// value), trying each of `extensions` in order ("" for none). The first
/// folder that has it wins, as in a shell.
pub fn find_in(program: &str, path: &OsStr, extensions: &[String]) -> Option<PathBuf> {
    std::env::split_paths(path)
        .filter(|folder| !folder.as_os_str().is_empty())
        .find_map(|folder| {
            extensions.iter().find_map(|extension| {
                let file = folder.join(format!("{program}{extension}"));
                file.is_file().then_some(file)
            })
        })
}

/// The extensions a program can have here: `PATHEXT` on Windows, none
/// elsewhere.
fn extensions() -> Vec<String> {
    if cfg!(windows) {
        let listed = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        listed
            .split(';')
            .filter(|extension| !extension.is_empty())
            .map(str::to_ascii_lowercase)
            .collect()
    } else {
        vec![String::new()]
    }
}

/// Looks one program up on this process's `PATH`, as `find_all` does a
/// tool. Touches the disk: call it off the UI thread. Nothing is started.
pub fn find_program(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    find_in(program, &path, &extensions())
}

/// Looks every tool up on this process's `PATH`. Touches the disk, so it
/// runs on the background executor. Nothing is started.
pub fn find_all() -> Found {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let extensions = extensions();
    TOOLS
        .iter()
        .map(|tool| find_in(tool.program, &path, &extensions))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fs;

    use super::*;

    fn exts(list: &[&str]) -> Vec<String> {
        list.iter().map(|extension| extension.to_string()).collect()
    }

    #[test]
    fn tools_have_unique_ids_and_say_what_they_cost() {
        let ids: HashSet<&str> = TOOLS.iter().map(|tool| tool.id).collect();
        assert_eq!(ids.len(), TOOLS.len());
        for tool in TOOLS {
            assert!(!tool.program.is_empty() && !tool.program.contains('.'));
            assert!(!tool.does.is_empty() && !tool.risk.is_empty());
            assert!(tool.url.starts_with("https://"), "{}", tool.url);
        }
        assert!(TOOLS.iter().any(|tool| tool.id == "xsh"));
    }

    #[test]
    fn a_program_is_found_in_the_first_folder_that_has_it() {
        let dir = tempfile::tempdir().unwrap();
        let (first, second) = (dir.path().join("a"), dir.path().join("b"));
        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(&second).unwrap();
        fs::write(second.join("tool.exe"), b"").unwrap();
        let path = std::env::join_paths([&first, &second]).unwrap();

        let found = find_in("tool", &path, &exts(&[".com", ".exe"]));
        assert_eq!(found, Some(second.join("tool.exe")));

        // The earlier folder wins once it has the program too.
        fs::write(first.join("tool.exe"), b"").unwrap();
        let found = find_in("tool", &path, &exts(&[".com", ".exe"]));
        assert_eq!(found, Some(first.join("tool.exe")));
    }

    #[test]
    fn what_is_not_a_program_file_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        // A folder with the program's name is not the program.
        fs::create_dir_all(dir.path().join("tool")).unwrap();
        fs::write(dir.path().join("tool.txt"), b"").unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert_eq!(find_in("tool", &path, &exts(&["", ".exe"])), None);
        assert_eq!(find_in("tool", OsStr::new(""), &exts(&[""])), None);

        // Without an extension, as on Unix.
        fs::write(dir.path().join("other"), b"").unwrap();
        assert_eq!(
            find_in("other", &path, &exts(&[""])),
            Some(dir.path().join("other"))
        );
    }

    #[test]
    fn every_tool_gets_an_answer() {
        assert_eq!(find_all().len(), TOOLS.len());
    }
}
