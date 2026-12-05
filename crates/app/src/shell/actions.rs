//! The GPUI side of the command registry (`crate::commands`): one action
//! carries a command, the key bindings and the menus are built from the
//! registry, and running a command calls the shell.

use gpui_kit::component::GlobalState;
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::*;

use super::Shell;
use super::asset_library;
use super::board;
use super::file_tree;
use super::overlays;
use super::search_box;
use crate::commands::{self, Command, Labels, MenuEntry};
use crate::nav::Nav;

/// Runs a command from the registry. Menus, keys, tooltips and the palette
/// all dispatch this one action.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = shell, no_json)]
pub struct RunCommand(pub Command);

/// Opens the file at this path inside the open folder (a row of the note
/// pickers).
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = shell, no_json)]
pub struct OpenPath(pub String);

/// Creates a note with this name and opens it (the quick switcher's last
/// row).
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = shell, no_json)]
pub struct CreateNote(pub String);

/// The action that runs `command`, for a tooltip that shows its key.
pub(super) fn action(command: Command) -> Box<dyn Action> {
    Box::new(RunCommand(command))
}

/// Runs commands on the shell whatever has focus, and binds every key the
/// registry names, in the key context it names (everywhere if none).
pub fn register_actions(shell: &Entity<Shell>, window: AnyWindowHandle, cx: &mut App) {
    cx.on_action({
        let shell = shell.clone();
        move |action: &RunCommand, cx: &mut App| {
        let command = action.0;
        let shell = shell.clone();
        // After the dispatch: the window is busy while it dispatches, and
        // some commands open an overlay in it.
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| {
                shell.update(cx, |shell, cx| shell.run(command, window, cx));
            });
        });
        }
    });

    // The note pickers' rows.
    cx.on_action({
        let shell = shell.clone();
        move |action: &OpenPath, cx: &mut App| {
            let (shell, path) = (shell.clone(), action.0.clone());
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, cx| {
                    shell.update(cx, |shell, cx| shell.open_file(path, window, cx));
                });
            });
        }
    });
    cx.on_action({
        let shell = shell.clone();
        move |action: &CreateNote, cx: &mut App| {
            let (shell, name) = (shell.clone(), action.0.clone());
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, cx| {
                    shell.update(cx, |shell, cx| shell.create_note_named(&name, window, cx));
                });
            });
        }
    });

    cx.bind_keys(key_bindings());
    overlays::bind_keys(cx);
    search_box::bind_keys(cx);
    file_tree::bind_keys(cx);
    board::bind_keys(cx);
    asset_library::bind_keys(cx);
    super::post_doc::results::bind_keys(cx);
}

/// Every key the registry names, in the order it is bound. A command's
/// second key (Alt+Space) comes first: menus, the palette and tooltips
/// show the binding bound last, and that has to be the first key (Ctrl+K),
/// which always reaches the app.
fn key_bindings() -> Vec<KeyBinding> {
    let second = Command::all().into_iter().filter_map(|command| {
        command
            .second_key()
            .map(|key| KeyBinding::new(key, RunCommand(command), command.key_context()))
    });
    let first = Command::all().into_iter().filter_map(|command| {
        command
            .key()
            .map(|key| KeyBinding::new(key, RunCommand(command), command.key_context()))
    });
    second.chain(first).collect()
}

/// Installs the menus; call again when a title that follows state changes.
pub(super) fn install_menus(app_menu_bar: &Entity<AppMenuBar>, nav: Nav, cx: &mut App) {
    cx.set_menus(build_menus(nav));
    let owned = build_menus(nav)
        .into_iter()
        .map(|menu| menu.owned())
        .collect();
    GlobalState::global_mut(cx).set_app_menus(owned);
    app_menu_bar.update(cx, |menu_bar, cx| menu_bar.reload(cx));
}

fn build_menus(nav: Nav) -> Vec<Menu> {
    let labels = Labels {
        nav_expanded: nav.is_expanded(),
        section_names: &[],
    };
    commands::menus()
        .into_iter()
        .map(|menu| Menu {
            name: menu.name.into(),
            items: menu
                .entries
                .into_iter()
                .map(|entry| menu_item(entry, labels))
                .collect(),
            disabled: false,
        })
        .collect()
}

/// One entry of a registry menu as a GPUI menu item; a submenu with its
/// own entries.
fn menu_item(entry: MenuEntry, labels: Labels) -> MenuItem {
    match entry {
        MenuEntry::Separator => MenuItem::separator(),
        MenuEntry::Command(command) => MenuItem::action(command.title(labels), RunCommand(command)),
        MenuEntry::Submenu(name, entries) => MenuItem::submenu(Menu {
            name: name.into(),
            items: entries.iter().map(|entry| menu_item(*entry, labels)).collect(),
            disabled: false,
        }),
    }
}

impl Shell {
    /// Does what `command` names.
    pub fn run(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            // Goes to the view where it is open (`open_where`).
            Command::Open(kind) => self.go_to_view(kind, cx),
            Command::OpenAt(kind, placement) => self.place_view(kind, placement, window, cx),
            Command::NewTab => self.new_tab(window, cx),
            Command::ClosePane => self.close_focused(cx),
            Command::NewBrowserTab => self.new_tab_in_focused(cx),
            Command::ClipPage => self.clip_focused_page(cx),
            Command::Extract(kind) => self.extract_focused_page(kind, cx),
            Command::NextTab => self.step_tab(true, cx),
            Command::PreviousTab => self.step_tab(false, cx),
            Command::Arrange(arrangement) => self.arrange(arrangement, cx),
            Command::TurnSplit => self.turn_split(cx),
            Command::EvenOut => self.even_out(cx),
            Command::AddColumn(site) => self.add_column(site, window, cx),
            Command::NextColumn => self.step_column(true, cx),
            Command::PreviousColumn => self.step_column(false, cx),
            Command::MoveColumnLeft => self.move_selected_column(crate::social::Move::Left, cx),
            Command::MoveColumnRight => self.move_selected_column(crate::social::Move::Right, cx),
            Command::CloseColumn => self.close_selected_column(cx),
            Command::ToggleFileTree => self.toggle_file_tree(cx),
            Command::ToggleNavigation => self.toggle_nav(cx),
            Command::ToggleNotesGraph => self.toggle_notes_graph(cx),
            Command::NewNote => self.new_note(window, cx),
            Command::ToggleNoteMode => self.toggle_note_mode(window, cx),
            Command::SaveNote => self.save_note(cx),
            Command::GoToNote => self.open_palette(overlays::PaletteMode::Notes, window, cx),
            Command::SearchNotes => self.open_palette(overlays::PaletteMode::Search, window, cx),
            Command::SearchEverything => self.open_search_everything(window, cx),
            Command::AddResults => self.add_results_here(window, cx),
            Command::ToggleSectionFill => self.toggle_section_fill(cx),
            Command::ToggleTheme => self.toggle_theme(window, cx),
            Command::ToggleDock(side) => self.toggle_dock(side, cx),
            Command::ShowPanel(id) => self.show_panel(id, cx),
            Command::NextSection => self.next_section(cx),
            Command::PreviousSection => self.previous_section(cx),
            Command::NewSection => self.new_section(cx),
            Command::CloseSection => self.close_section(window, cx),
            Command::SwitchToSection(index) => self.switch_section(index, cx),
            Command::CommandPalette => self.open_palette(overlays::PaletteMode::Commands, window, cx),
            Command::Settings => self.open_settings(window, cx),
            Command::ToggleDeveloperMode => self.toggle_developer_mode(window, cx),
            Command::Guide => self.open_guide(None, cx),
            Command::About => overlays::open_about(window, cx),
            Command::Quit => cx.quit(),
            Command::OpenFolder
            | Command::NewFile
            | Command::NewFolder
            | Command::Rename
            | Command::Duplicate
            | Command::Trash
            | Command::CopyRelativePath
            | Command::RevealInFileManager
            | Command::RefreshFileTree
            | Command::CollapseAllFolders => self.run_file_command(command, window, cx),
            Command::Clip(action) => self.run_clip_action(action, window, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // `gpui_kit::*` also exports GPUI's `test` attribute; keep the built-in one.
    use core::prelude::v1::test;

    #[test]
    fn every_key_in_the_registry_parses() {
        // `KeyBinding::new` panics on a bad key, at start-up.
        for command in Command::all() {
            if let Some(key) = command.key() {
                assert!(Keystroke::parse(key).is_ok(), "{command:?}: {key}");
            }
        }
        assert!(KeyBindingContextPredicate::parse("Palette > Input").is_ok());
        for command in Command::all() {
            if let Some(context) = command.key_context() {
                assert!(
                    KeyBindingContextPredicate::parse(context).is_ok(),
                    "{context}"
                );
            }
        }
    }

    #[test]
    fn every_second_key_parses() {
        for command in Command::all() {
            if let Some(key) = command.second_key() {
                let stroke = Keystroke::parse(key);
                assert!(stroke.is_ok(), "{command:?}: {key}");
            }
        }
        // Alt+Space is the alt modifier with the space key, as GPUI's
        // Windows backend builds it from WM_SYSKEYDOWN (VK_SPACE, and the
        // Alt state the keyboard reports).
        let stroke = Keystroke::parse("alt-space").unwrap();
        assert!(stroke.modifiers.alt && !stroke.modifiers.control);
        assert_eq!(stroke.key, "space");
    }

    #[test]
    fn the_first_key_is_bound_last_so_menus_show_it() {
        let bindings = key_bindings();
        for command in Command::all() {
            let (Some(first), Some(second)) = (command.key(), command.second_key()) else {
                continue;
            };
            let at = |key: &'static str| {
                let stroke = Keystroke::parse(key).unwrap();
                bindings
                    .iter()
                    .rposition(|binding| {
                        binding.action().partial_eq(&RunCommand(command))
                            && binding.match_keystrokes(std::slice::from_ref(&stroke)).is_some()
                    })
                    .unwrap_or_else(|| panic!("{command:?}: {key} is not bound"))
            };
            assert!(at(second) < at(first), "{command:?}: {first} must be bound after {second}");
        }
    }

    #[test]
    fn menus_come_from_the_registry_with_state_titles() {
        let menus = build_menus(Nav::new(false));
        let specs = commands::menus();
        assert_eq!(menus.len(), specs.len());
        for (menu, spec) in menus.iter().zip(&specs) {
            assert_eq!(menu.name.as_ref(), spec.name);
            assert_eq!(menu.items.len(), spec.entries.len());
        }
        let view = |nav| {
            build_menus(nav)[1]
                .items
                .iter()
                .filter_map(|item| match item {
                    MenuItem::Action { name, .. } => Some(name.to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert!(view(Nav::new(false)).contains(&"Expand Navigation".to_string()));
        assert!(view(Nav::new(true)).contains(&"Collapse Navigation".to_string()));
        assert!(view(Nav::new(true)).contains(&"Toggle Bottom Dock".to_string()));
    }

    #[test]
    fn window_has_an_arrange_submenu_with_its_five_commands() {
        let menus = build_menus(Nav::new(false));
        let window = menus.iter().find(|menu| menu.name.as_ref() == "Window").unwrap();
        let arrange = window
            .items
            .iter()
            .find_map(|item| match item {
                MenuItem::Submenu(menu) if menu.name.as_ref() == commands::ARRANGE_HEADING => Some(menu),
                _ => None,
            })
            .unwrap();
        let names: Vec<String> = arrange
            .items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action { name, .. } => Some(name.to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(names, ["Columns", "Rows", "Grid", "Turn Split", "Even Out"]);
        assert_eq!(arrange.items.len(), commands::ARRANGE_MENU.len());
    }
}
