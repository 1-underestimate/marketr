// Release builds are a GUI app: no console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analytics;
mod applog;
mod asset_library;
mod assets;
mod board_cards;
mod board_io;
mod board_outline;
mod board_tools;
mod board_viewport;
mod branding;
mod clip_actions;
mod clip_io;
mod clip_list;
mod commands;
mod convert;
mod convert_encoder;
mod convert_run;
mod convert_size;
mod developer;
mod docks;
mod extensions;
mod extract_io;
mod fuzzy;
mod graph_layout;
mod guide;
mod motion;
mod nav;
mod note_io;
mod note_view;
mod open_where;
mod pane_state;
mod page_rest;
mod panes;
mod persist;
mod post_flow;
mod post_insight;
mod post_plan;
mod publish;
mod search_all;
mod sections;
mod shell;
mod social;
mod start;
mod store;
mod tabs;
mod thumbnail;
mod tied_child;
mod tree_io;
mod tree_model;
mod ui;
mod viewer;
mod views;

use app_core::RelPath;
use gpui_kit::component::TitleBar;
use gpui_kit::*;

use crate::branding::APP_NAME;
use crate::commands::Command;
use crate::docks::DockSide;
use crate::persist::{Restored, SavedWindow};
use crate::shell::Shell;
use crate::start::StartOptions;
use crate::store::{Saver, StateFile};

fn main() {
    // `args()` would panic on an argument that is not Unicode; skip those.
    let args = std::env::args_os()
        .skip(1)
        .filter_map(|arg| arg.into_string().ok());
    let start = StartOptions::parse(args);

    // `--fresh` neither loads nor saves: automated runs never touch the
    // user's layout. `--state-file` swaps the file for this run.
    let state_file = if start.fresh {
        None
    } else {
        match &start.state_file {
            Some(path) => Some(StateFile::at(path)),
            None => StateFile::default_location(),
        }
    };
    let (Restored { layout, issues }, unreadable) = state_file
        .as_ref()
        .map(StateFile::load_checked)
        .unwrap_or_default();
    // There but not readable now (another program holds it, no
    // permission): this run starts from the defaults and saves nothing, so
    // the real layout is not replaced by the first change.
    let unreadable = match (unreadable, &state_file) {
        (Some(why), Some(file)) => Some(format!("{} ({why})", file.path().display())),
        _ => None,
    };
    let state_file = if unreadable.is_some() { None } else { state_file };
    if let Some(what) = &unreadable {
        eprintln!("could not read the saved layout {what}; this run saves none");
    }
    if let (Some(file), false) = (&state_file, issues.is_empty()) {
        eprintln!(
            "repaired while loading {}: {issues:?}",
            file.path().display()
        );
    }
    // Only the normal run uses the user's browser profile (cookies and
    // logins). A run that does not save, or saves to a file of its own, is
    // a test: it gets a scratch profile. Two processes cannot share one.
    let scratch_profile = start.fresh || start.state_file.is_some();
    let saver = state_file.map(Saver::spawn);
    let mut layout = layout;
    // The saved open notes are paths inside the saved folder: a start that
    // opens another folder has nothing to open them from.
    if start.folder.is_some() || layout.workspace_folder.is_none() {
        layout.open_notes.clear();
    }
    // Saved absolute, so it means the same folder from any working folder.
    let folder = start.folder.as_ref().map(|folder| {
        std::path::absolute(folder)
            .ok()
            .and_then(|path| path.into_os_string().into_string().ok())
            .unwrap_or_else(|| folder.clone())
    });
    // Development builds open the repository's sample workspace when nothing
    // else names a folder, so there is real content to work against.
    #[cfg(debug_assertions)]
    let folder = folder.or_else(|| match layout.workspace_folder {
        Some(_) => None,
        None => dev_workspace(),
    });

    gpui_kit::application()
        // The full icon catalog (trim to the icons in use before
        // shipping) and the site marks.
        .with_assets(assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            // The first frame already shows the theme this run uses.
            ui::apply_theme(start.theme.unwrap_or(layout.theme), cx);

            let mut options = TitleBar::window_options();
            let saved_window = layout.window.and_then(|saved| {
                let display = display_showing(&saved, cx)?;
                Some((saved, display))
            });
            match saved_window {
                Some((saved, display)) => {
                    options.window_bounds = Some(shell::window_bounds_for(&saved));
                    options.display_id = Some(display);
                }
                None => {
                    options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
                        None,
                        size(px(ui::WINDOW_WIDTH), px(ui::WINDOW_HEIGHT)),
                        cx,
                    )));
                }
            }
            options.window_min_size =
                Some(size(px(ui::WINDOW_MIN_WIDTH), px(ui::WINDOW_MIN_HEIGHT)));
            if let Some(titlebar) = options.titlebar.as_mut() {
                titlebar.title = Some(APP_NAME.into());
            }

            let (window, shell) = gpui_kit::open_window(options, cx, |window, cx| {
                let shell = cx.new(|cx| Shell::new(window, layout, saver, scratch_profile, cx));
                shell.update(cx, |shell, cx| {
                    for issue in &issues {
                        shell.note_layout_repair(&format!("{issue:?}"), cx);
                    }
                    // These flags override the loaded layout for this run
                    // only: they are not saved unless something else changes.
                    if let Some(index) = start.section {
                        // Out of range does nothing.
                        shell.switch_section(index, cx);
                    }
                    if start.nav_expanded {
                        shell.expand_nav(cx);
                    }
                    for (side, shown) in [
                        (DockSide::Bottom, start.dock_bottom),
                        (DockSide::Right, start.dock_right),
                    ] {
                        if shown {
                            shell.show_dock(side, cx);
                        }
                    }
                    if let Some(url) = start.browse.clone() {
                        shell.browse(url, cx);
                    }
                    if start.developer {
                        shell.set_developer_mode(true, cx);
                    }
                    // Extension folders for this run only (Developer mode
                    // on for the run).
                    shell.add_run_extensions(&start.extensions, cx);
                    if let Some(mode) = start.theme {
                        shell.set_theme(mode, window, cx);
                    }
                    if let Some(folder) = folder {
                        let relative = |path: &String| {
                            let parsed = RelPath::new(path).ok();
                            if parsed.is_none() {
                                eprintln!("not a path inside the folder: {path:?}");
                            }
                            parsed
                        };
                        let expand = start.expand.iter().filter_map(relative).collect();
                        let select = start.select.as_ref().and_then(relative);
                        shell.open_folder(folder, expand, select, window, cx);
                        if let Some(file) = start.open_file.clone() {
                            shell.open_file(file, window, cx);
                        }
                    }
                    shell.mark_saved(cx);
                });
                shell::register_actions(&shell, window.window_handle(), cx);
                shell
            })
            .expect("failed to open the main window");
            // After the window's root exists: overlays live there.
            if let Some(what) = unreadable.clone() {
                let _ = window.update(cx, |_, window, cx| {
                    shell.update(cx, |shell, cx| shell.note_layout_unreadable(&what, window, cx));
                });
            }
            let mut launch: Vec<Command> = Vec::new();
            for id in &start.run {
                match Command::from_id(id) {
                    Some(command) => launch.push(command),
                    None => eprintln!("--run: no command with the id {id:?}"),
                }
            }
            if start.palette {
                launch.push(Command::CommandPalette);
            }
            if !launch.is_empty() {
                let _ = window.update(cx, |_, window, cx| {
                    shell.update(cx, |shell, cx| {
                        for command in launch {
                            shell.run(command, window, cx);
                        }
                        // Launch commands, like the flags above, apply to
                        // this run only.
                        shell.mark_saved(cx);
                    });
                });
            }

            cx.activate(true);
        });
}

/// The display that shows the middle of a saved window, if one still does.
/// A window saved on a monitor that is gone opens centred instead.
fn display_showing(saved: &SavedWindow, cx: &App) -> Option<DisplayId> {
    let center = point(
        px(saved.x + saved.width / 2.),
        px(saved.y + saved.height / 2.),
    );
    cx.displays()
        .into_iter()
        .find(|display| display.bounds().contains(&center))
        .map(|display| display.id())
}

/// The sample workspace in the repository root, when it exists.
#[cfg(debug_assertions)]
fn dev_workspace() -> Option<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Dummy-project");
    let path = std::path::absolute(path).ok()?;
    path.is_dir().then(|| path.into_os_string().into_string().ok())?
}
