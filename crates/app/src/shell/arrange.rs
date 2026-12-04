//! Arranging the panes by hand, in the shell: runs Columns, Rows, Grid,
//! Turn Split and Even Out on the active section (the tree's side is
//! `panes::arrange`), gives the splits they change their new sizes, says in
//! the status bar why a choice was refused, and draws the status bar's
//! pane count as the button that opens the Arrange menu.
//!
//! Only the tree's shape changes: each pane keeps its id, and with it its
//! view, its tabs and its pages (a Browser or SNS Columns pane's page is a
//! native window that follows the pane's place, so it does not reload).

use gpui_kit::component::{
    Sizable as _,
    button::{Button, ButtonVariants as _},
    menu::{DropdownMenu as _, PopupMenu},
};
use gpui_kit::*;

use super::Shell;
use super::actions;
use super::saving;
use crate::commands::{self, Command, Labels, MenuEntry};
use crate::panes::{Arrangement, Refusal};

impl Shell {
    /// Lays every pane of the active section out as `arrangement`.
    pub(super) fn arrange(&mut self, arrangement: Arrangement, cx: &mut Context<Self>) {
        let space = self.space(self.sections.active_index(), cx);
        let result = self.sections.active_mut().panes.arrange(arrangement, &space);
        self.take_shares(result, cx);
    }

    /// Turns the split that holds the focused pane, keeping its share.
    pub(super) fn turn_split(&mut self, cx: &mut Context<Self>) {
        let space = self.space(self.sections.active_index(), cx);
        let result = self.sections.active_mut().panes.turn_split(&space);
        self.take_shares(result.map(|turned| vec![turned]), cx);
    }

    /// Gives every split of the active section equal shares.
    pub(super) fn even_out(&mut self, cx: &mut Context<Self>) {
        let result = self.sections.active().panes.even_shares();
        self.take_shares(result, cx);
    }

    /// Sizes the active section's splits by the shares an arrangement gave
    /// them (a split whose sizes ran along the other axis starts over at
    /// its share), or says in the status bar and the log why it was
    /// refused. A refusal changed nothing, so no notification covers the
    /// pages.
    fn take_shares(&mut self, result: Result<Vec<(u32, f32)>, Refusal>, cx: &mut Context<Self>) {
        match result {
            Ok(shares) => {
                let section = self.sections.active().id;
                for (split, share) in shares {
                    self.split_states
                        .insert((section, split), saving::seed_split(share, cx));
                }
                // Each pane glides from where it was to its new place.
                self.begin_rearrange(cx);
                cx.notify();
            }
            Err(refusal) => {
                let sentence = refusal.sentence();
                self.log_info(&sentence, cx);
                self.show_status(sentence, cx);
            }
        }
    }

    /// The section's name and how many panes it has, at the left of the
    /// status bar: a button that opens the Arrange menu above it.
    pub(super) fn render_pane_count(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let section = self.sections.active();
        let panes = match section.panes.leaf_count() {
            1 => "1 pane".to_string(),
            count => format!("{count} panes"),
        };
        let shell = cx.entity().downgrade();
        Button::new("arrange-panes")
            .ghost()
            .xsmall()
            .label(format!("{} · {panes}", section.name))
            .tooltip("Arrange the panes of this section")
            // Opens upward: the bar is at the bottom of the window.
            .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, cx| {
                // Read when the menu opens, so its mark is the section's
                // arrangement now.
                let current = shell
                    .upgrade()
                    .and_then(|shell| shell.read(cx).sections.active().panes.arrangement());
                arrange_menu(menu, current)
            })
    }
}

/// The Arrange menu from the registry, under its heading: the layout the
/// section has, if it is one of the three, is marked.
fn arrange_menu(menu: PopupMenu, current: Option<Arrangement>) -> PopupMenu {
    let labels = Labels::default();
    commands::ARRANGE_MENU
        .iter()
        .fold(menu.label(commands::ARRANGE_HEADING), |menu, entry| match entry {
            MenuEntry::Separator => menu.separator(),
            MenuEntry::Command(command @ Command::Arrange(arrangement)) => menu.menu_with_check(
                command.title(labels),
                current == Some(*arrangement),
                actions::action(*command),
            ),
            MenuEntry::Command(command) => menu.menu(command.title(labels), actions::action(*command)),
            // The Arrange menu has none.
            MenuEntry::Submenu(..) => menu,
        })
}
