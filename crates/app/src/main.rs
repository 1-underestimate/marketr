// Release builds are a GUI app: no console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod branding;
mod nav;
mod panes;
mod sections;
mod shell;
mod ui;
mod views;

use gpui_kit::component::TitleBar;
use gpui_kit::*;

use crate::branding::APP_NAME;
use crate::shell::Shell;

fn main() {
    // `args()` would panic on an argument that is not Unicode; skip those.
    let args = std::env::args_os()
        .skip(1)
        .filter_map(|arg| arg.into_string().ok());
    let start = StartOptions::parse(args);
    gpui_kit::application()
        // The full icon catalog; trim to the icons in use before shipping.
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            ui::apply_theme(cx);

            let mut options = TitleBar::window_options();
            options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(ui::WINDOW_WIDTH), px(ui::WINDOW_HEIGHT)),
                cx,
            )));
            options.window_min_size =
                Some(size(px(ui::WINDOW_MIN_WIDTH), px(ui::WINDOW_MIN_HEIGHT)));
            if let Some(titlebar) = options.titlebar.as_mut() {
                titlebar.title = Some(APP_NAME.into());
            }

            gpui_kit::open_window(options, cx, |window, cx| {
                let shell = cx.new(|cx| Shell::new(window, start.nav_expanded, cx));
                if let Some(index) = start.section {
                    // Out of range does nothing: the first section stays.
                    shell.update(cx, |shell, cx| shell.switch_section(index, cx));
                }
                shell::register_actions(&shell, cx);
                shell
            })
            .expect("failed to open the main window");

            cx.activate(true);
        });
}

/// What the command line asks for at start-up. Both exist so each state
/// can be captured without input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct StartOptions {
    /// `--section <N>` (1-based), as a position from 0. Only the first
    /// `--section` counts; a bad value leaves the first section.
    section: Option<usize>,
    /// `--nav-expanded`: the navigation rail starts with its names showing.
    nav_expanded: bool,
}

impl StartOptions {
    /// Anything it does not know is ignored.
    fn parse(args: impl IntoIterator<Item = String>) -> Self {
        let mut options = Self::default();
        let mut section_seen = false;
        let mut args = args.into_iter().peekable();
        while let Some(arg) = args.next() {
            if arg == "--nav-expanded" {
                options.nav_expanded = true;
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
            }
        );
        // A flag right after --section is read as a flag, not a value.
        assert_eq!(
            options(&["--section", "--nav-expanded"]),
            StartOptions {
                section: None,
                nav_expanded: true,
            }
        );
    }
}
