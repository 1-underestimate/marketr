//! What the command line asks for at start-up. Every flag exists so a state
//! can be captured without input; none is needed in normal use. Anything
//! unknown is ignored. Pure, tested without a window.

use gpui_kit::component::ThemeMode;

use crate::ui;

/// The parsed command line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartOptions {
    /// `--section <N>` (1-based), as a position from 0. Only the first
    /// `--section` counts; a bad value leaves the first section.
    pub section: Option<usize>,
    /// `--nav-expanded`: the navigation rail starts with its names showing.
    pub nav_expanded: bool,
    /// `--dock-bottom`: the bottom dock starts shown.
    pub dock_bottom: bool,
    /// `--dock-right`: the right dock starts shown.
    pub dock_right: bool,
    /// `--fresh`: start from the default layout and never save it. Every
    /// automated run uses it, so the user's saved layout is never touched.
    pub fresh: bool,
    /// `--state-file <path>`: load and save this file instead of the
    /// default one. `--fresh` wins over it.
    pub state_file: Option<String>,
    /// `--palette`: the command palette opens at launch.
    pub palette: bool,
    /// `--run <command id>`, repeatable: commands from the registry to run
    /// at launch, in order (`--run app.about` opens the About box).
    pub run: Vec<String>,
    /// `--folder <path>`: the file tree opens this folder for this run.
    /// The first one counts.
    pub folder: Option<String>,
    /// `--expand <relative path>`, repeatable: folders the file tree opens
    /// once its folder is listed (with the folders above them).
    pub expand: Vec<String>,
    /// `--select <relative path>`: the entry the file tree selects once it
    /// is listed (the folders above it open). The first one counts.
    pub select: Option<String>,
    /// `--open-file <relative path>`: the file shown in a pane at launch, as
    /// if it had been opened from the tree. The first one counts.
    pub open_file: Option<String>,
    /// `--browse <url>`: a Browser pane opens at this address at launch.
    /// The first one counts.
    pub browse: Option<String>,
    /// `--developer`: Developer mode is on for this run, without the notice.
    pub developer: bool,
    /// `--theme <light|dark>`: the orange theme this run shows; not saved
    /// by itself. The first one counts; other values are ignored.
    pub theme: Option<ThemeMode>,
    /// `--extension <folder>`, repeatable: an unpacked extension folder the
    /// browsing profile loads for this run only, switched on, with
    /// Developer mode on. Nothing about it is saved; a `--fresh` run loads
    /// these and no others.
    pub extensions: Vec<String>,
}

impl StartOptions {
    /// Anything it does not know is ignored.
    pub fn parse(args: impl IntoIterator<Item = String>) -> Self {
        let mut options = Self::default();
        let mut section_seen = false;
        let mut args = args.into_iter().peekable();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--nav-expanded" => {
                    options.nav_expanded = true;
                    continue;
                }
                "--dock-bottom" => {
                    options.dock_bottom = true;
                    continue;
                }
                "--dock-right" => {
                    options.dock_right = true;
                    continue;
                }
                "--fresh" => {
                    options.fresh = true;
                    continue;
                }
                "--developer" => {
                    options.developer = true;
                    continue;
                }
                "--palette" => {
                    options.palette = true;
                    continue;
                }
                _ => {}
            }
            let state_file = if arg == "--state-file" {
                Some(args.next_if(|next| !next.starts_with("--")))
            } else {
                arg.strip_prefix("--state-file=")
                    .map(|path| Some(path.to_string()))
            };
            if let Some(path) = state_file {
                // The first one counts; an empty or missing path is ignored.
                if options.state_file.is_none() {
                    options.state_file = path.filter(|path| !path.is_empty());
                }
                continue;
            }
            let folder = if arg == "--folder" {
                Some(args.next_if(|next| !next.starts_with("--")))
            } else {
                arg.strip_prefix("--folder=")
                    .map(|path| Some(path.to_string()))
            };
            if let Some(path) = folder {
                if options.folder.is_none() {
                    options.folder = path.filter(|path| !path.is_empty());
                }
                continue;
            }
            let expand = if arg == "--expand" {
                Some(args.next_if(|next| !next.starts_with("--")))
            } else {
                arg.strip_prefix("--expand=")
                    .map(|path| Some(path.to_string()))
            };
            if let Some(path) = expand {
                options.expand.extend(path.filter(|path| !path.is_empty()));
                continue;
            }
            let browse = if arg == "--browse" {
                Some(args.next_if(|next| !next.starts_with("--")))
            } else {
                arg.strip_prefix("--browse=").map(|url| Some(url.to_string()))
            };
            if let Some(url) = browse {
                if options.browse.is_none() {
                    options.browse = url.filter(|url| !url.is_empty());
                }
                continue;
            }
            let open_file = if arg == "--open-file" {
                Some(args.next_if(|next| !next.starts_with("--")))
            } else {
                arg.strip_prefix("--open-file=")
                    .map(|path| Some(path.to_string()))
            };
            if let Some(path) = open_file {
                if options.open_file.is_none() {
                    options.open_file = path.filter(|path| !path.is_empty());
                }
                continue;
            }
            let select = if arg == "--select" {
                Some(args.next_if(|next| !next.starts_with("--")))
            } else {
                arg.strip_prefix("--select=")
                    .map(|path| Some(path.to_string()))
            };
            if let Some(path) = select {
                if options.select.is_none() {
                    options.select = path.filter(|path| !path.is_empty());
                }
                continue;
            }
            let theme = if arg == "--theme" {
                Some(args.next_if(|next| !next.starts_with("--")))
            } else {
                arg.strip_prefix("--theme=").map(|name| Some(name.to_string()))
            };
            if let Some(name) = theme {
                if options.theme.is_none() {
                    options.theme = name.as_deref().and_then(ui::theme_mode_named);
                }
                continue;
            }
            let extension = if arg == "--extension" {
                Some(args.next_if(|next| !next.starts_with("--")))
            } else {
                arg.strip_prefix("--extension=")
                    .map(|path| Some(path.to_string()))
            };
            if let Some(path) = extension {
                options.extensions.extend(path.filter(|path| !path.is_empty()));
                continue;
            }
            let run = if arg == "--run" {
                Some(args.next_if(|next| !next.starts_with("--")))
            } else {
                arg.strip_prefix("--run=").map(|id| Some(id.to_string()))
            };
            if let Some(id) = run {
                options.run.extend(id.filter(|id| !id.is_empty()));
                continue;
            }
            let value = if arg == "--section" {
                // A following flag is not a value; leave it to be read.
                args.next_if(|next| !next.starts_with("--"))
            } else if let Some(value) = arg.strip_prefix("--section=") {
                Some(value.to_string())
            } else {
                continue;
            };
            if !section_seen {
                section_seen = true;
                options.section = value
                    .and_then(|value| value.parse::<usize>().ok())
                    .and_then(|number| number.checked_sub(1));
            }
        }
        options
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::ThemeMode;

    use super::StartOptions;

    fn options(args: &[&str]) -> StartOptions {
        StartOptions::parse(args.iter().map(|arg| arg.to_string()))
    }

    fn parse(args: &[&str]) -> Option<usize> {
        options(args).section
    }

    #[test]
    fn section_argument_is_one_based() {
        assert_eq!(parse(&["--section", "1"]), Some(0));
        assert_eq!(parse(&["--section", "3"]), Some(2));
        assert_eq!(parse(&["--section=2"]), Some(1));
        assert_eq!(parse(&["--other", "--section", "4"]), Some(3));
    }

    #[test]
    fn bad_section_arguments_are_ignored() {
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&["--section"]), None);
        assert_eq!(parse(&["--section", "0"]), None);
        assert_eq!(parse(&["--section", "-1"]), None);
        assert_eq!(parse(&["--section", "two"]), None);
        assert_eq!(parse(&["--sections", "2"]), None);
        assert_eq!(parse(&["2"]), None);
        assert_eq!(parse(&["--sections", "2", "--section", "3"]), Some(2));
        // Only the first --section counts, even when it is bad.
        assert_eq!(parse(&["--section", "x", "--section", "3"]), None);
    }

    #[test]
    fn the_rail_starts_expanded_only_when_asked() {
        assert!(!options(&[]).nav_expanded);
        assert!(!options(&["--section", "2"]).nav_expanded);
        assert!(!options(&["--nav-expanded=1"]).nav_expanded);
        assert!(options(&["--nav-expanded"]).nav_expanded);
        assert_eq!(
            options(&["--nav-expanded", "--section", "3"]),
            StartOptions {
                section: Some(2),
                nav_expanded: true,
                ..StartOptions::default()
            }
        );
        // A flag right after --section is read as a flag, not a value.
        assert_eq!(
            options(&["--section", "--nav-expanded"]),
            StartOptions {
                section: None,
                nav_expanded: true,
                ..StartOptions::default()
            }
        );
    }

    #[test]
    fn fresh_and_state_file_are_read() {
        let none = options(&["--section", "2"]);
        assert!(!none.fresh);
        assert_eq!(none.state_file, None);
        assert!(options(&["--fresh"]).fresh);
        assert!(!options(&["--fresh=1"]).fresh);

        let file = options(&["--state-file", "C:/tmp/a b/state.json", "--fresh"]);
        assert_eq!(file.state_file.as_deref(), Some("C:/tmp/a b/state.json"));
        assert!(file.fresh);
        assert_eq!(
            options(&["--state-file=x.json"]).state_file.as_deref(),
            Some("x.json")
        );
        // Missing or empty paths are ignored; a flag is not a path.
        assert_eq!(options(&["--state-file"]).state_file, None);
        assert_eq!(options(&["--state-file="]).state_file, None);
        let flagged = options(&["--state-file", "--dock-right"]);
        assert_eq!(flagged.state_file, None);
        assert!(flagged.dock_right);
        // The first one counts, and its value is not read as a section.
        let twice = options(&["--state-file", "a.json", "--state-file", "b.json"]);
        assert_eq!(twice.state_file.as_deref(), Some("a.json"));
        assert_eq!(
            options(&["--state-file", "2", "--section", "3"]).section,
            Some(2)
        );
    }

    #[test]
    fn extension_folders_are_collected_in_order() {
        assert!(options(&[]).extensions.is_empty());
        let both = options(&["--extension", "C:/a b", "--fresh", "--extension=D:/c", "--extension", "--developer"]);
        assert_eq!(both.extensions, vec!["C:/a b".to_string(), "D:/c".to_string()]);
        // A flag after it is a flag, not a folder.
        assert!(both.fresh && both.developer);
        assert!(options(&["--extension="]).extensions.is_empty());
    }

    #[test]
    fn run_collects_command_ids_in_order() {
        assert!(options(&[]).run.is_empty());
        let run = options(&[
            "--run",
            "app.about",
            "--fresh",
            "--run=dock.show.log",
            "--run",
        ]);
        assert_eq!(run.run, ["app.about", "dock.show.log"]);
        assert!(run.fresh);
        assert!(options(&["--run", "--palette"]).run.is_empty());
    }

    #[test]
    fn folder_is_read_once_and_never_from_a_flag() {
        assert_eq!(options(&[]).folder, None);
        let folder = options(&["--fresh", "--folder", r"C:\work\my vault", "--section", "2"]);
        assert_eq!(folder.folder.as_deref(), Some(r"C:\work\my vault"));
        assert!(folder.fresh);
        assert_eq!(folder.section, Some(1));
        assert_eq!(
            options(&["--folder=target/tree-fixture"]).folder.as_deref(),
            Some("target/tree-fixture")
        );
        assert_eq!(options(&["--folder"]).folder, None);
        assert_eq!(options(&["--folder="]).folder, None);
        let flagged = options(&["--folder", "--palette"]);
        assert_eq!(flagged.folder, None);
        assert!(flagged.palette);
        let twice = options(&["--folder", "a", "--folder", "b"]);
        assert_eq!(twice.folder.as_deref(), Some("a"));
    }

    #[test]
    fn expand_collects_folders_and_select_takes_the_first() {
        let tree = options(&[
            "--expand",
            "notes",
            "--select",
            "notes/idea.md",
            "--expand=projects/launch video",
            "--select",
            "other.md",
            "--expand",
        ]);
        assert_eq!(tree.expand, ["notes", "projects/launch video"]);
        assert_eq!(tree.select.as_deref(), Some("notes/idea.md"));
        let flagged = options(&["--select", "--fresh", "--expand", "--run", "x.y"]);
        assert_eq!(flagged.select, None);
        assert!(flagged.expand.is_empty());
        assert!(flagged.fresh);
        assert_eq!(flagged.run, ["x.y"]);
    }

    #[test]
    fn theme_names_light_or_dark_and_ignores_the_rest() {
        assert_eq!(options(&[]).theme, None);
        assert_eq!(options(&["--theme", "light"]).theme, Some(ThemeMode::Light));
        assert_eq!(options(&["--theme=dark"]).theme, Some(ThemeMode::Dark));
        // Unknown, missing and empty values are ignored; a flag is not one.
        for args in [
            &["--theme", "sepia"][..],
            &["--theme", "Light"],
            &["--theme"],
            &["--theme="],
            &["--themes", "light"],
        ] {
            assert_eq!(options(args).theme, None, "{args:?}");
        }
        let flagged = options(&["--theme", "--fresh"]);
        assert_eq!(flagged.theme, None);
        assert!(flagged.fresh);
        // The first name that is one counts; its value is not a section.
        assert_eq!(
            options(&["--theme", "light", "--theme", "dark"]).theme,
            Some(ThemeMode::Light)
        );
        assert_eq!(
            options(&["--theme", "bad", "--theme=light"]).theme,
            Some(ThemeMode::Light)
        );
        let with_section = options(&["--theme", "dark", "--section", "2"]);
        assert_eq!(with_section.theme, Some(ThemeMode::Dark));
        assert_eq!(with_section.section, Some(1));
    }

    #[test]
    fn docks_start_shown_only_when_asked() {
        let none = options(&["--section", "2"]);
        assert!(!none.dock_bottom && !none.dock_right);
        let both = options(&["--dock-bottom", "--dock-right"]);
        assert!(both.dock_bottom && both.dock_right);
        assert!(!both.palette);
        assert!(options(&["--fresh", "--palette"]).palette);
        let right = options(&["--dock-right", "--dock-left"]);
        assert!(right.dock_right && !right.dock_bottom);
        // A dock flag after --section is a flag, not the section's value.
        let flagged = options(&["--section", "--dock-bottom"]);
        assert_eq!(flagged.section, None);
        assert!(flagged.dock_bottom);
    }
}
