//! Keeps the saved layout in step with the shell: restores split sizes from
//! a loaded layout, captures the live layout whenever it may have changed
//! and hands real changes to the `Saver`, and flushes it on quit. What is
//! saved and how it loads is `crate::persist`; the file is `crate::store`.

use std::collections::HashMap;

use futures::StreamExt as _;
use gpui_kit::component::resizable::ResizableState;
use gpui_kit::*;

use super::Shell;
use crate::persist::{self, LayoutView, SavedWindow, WindowMode};
use crate::sections::Sections;
use crate::store::{SaveReport, Saver};

/// Lengths the restored split sizes are written at. Only their ratio
/// matters: the first layout shrinks both in proportion to the space there
/// is, so the very first frame already shows the saved ratio.
const SEED_LENGTH: f32 = 10_000.;

/// Split states for every saved split, sized to its saved ratio. Splits
/// without one start even, as new splits do.
pub(super) fn seed_split_states(
    sections: &Sections,
    ratios: &HashMap<(u32, u32), f32>,
    cx: &mut App,
) -> HashMap<(u32, u32), Entity<ResizableState>> {
    let mut states = HashMap::new();
    for section in sections.items() {
        for split in section.panes.split_ids() {
            let Some(ratio) = ratios.get(&(section.id, split)).copied() else {
                continue;
            };
            states.insert((section.id, split), seed_split(ratio, cx));
        }
    }
    states
}

/// A split state whose first child has `ratio` of the room.
pub(super) fn seed_split(ratio: f32, cx: &mut App) -> Entity<ResizableState> {
    cx.new(|cx| {
        let mut state = ResizableState::default();
        state.insert_panel(Some(px(ratio * SEED_LENGTH)), None, cx);
        state.insert_panel(Some(px((1. - ratio) * SEED_LENGTH)), None, cx);
        state
    })
}

/// The window's place and size as GPUI reports them.
pub(super) fn read_window_bounds(window: &Window) -> Option<SavedWindow> {
    let (mode, bounds) = match window.window_bounds() {
        WindowBounds::Windowed(bounds) => (WindowMode::Windowed, bounds),
        WindowBounds::Maximized(bounds) => (WindowMode::Maximized, bounds),
        WindowBounds::Fullscreen(bounds) => (WindowMode::Fullscreen, bounds),
    };
    let saved = SavedWindow {
        mode,
        x: f32::from(bounds.origin.x),
        y: f32::from(bounds.origin.y),
        width: f32::from(bounds.size.width),
        height: f32::from(bounds.size.height),
    };
    (saved.width > 0. && saved.height > 0.).then_some(saved)
}

/// The window options' bounds for a saved window.
pub fn window_bounds_for(saved: &SavedWindow) -> WindowBounds {
    let bounds = Bounds {
        origin: point(px(saved.x), px(saved.y)),
        size: size(px(saved.width), px(saved.height)),
    };
    match saved.mode {
        WindowMode::Windowed => WindowBounds::Windowed(bounds),
        WindowMode::Maximized => WindowBounds::Maximized(bounds),
        WindowMode::Fullscreen => WindowBounds::Fullscreen(bounds),
    }
}

/// Saves when the window moves or resizes (no redraw follows a move), and
/// writes what is pending when the app quits, by the menu or by closing
/// the window. Writes that fail go to the log.
pub(super) fn watch(window: &mut Window, cx: &mut Context<Shell>) -> Vec<Subscription> {
    log_save_reports(cx);
    vec![
        cx.observe_window_bounds(window, |shell, window, cx| {
            shell.window_bounds = read_window_bounds(window);
            shell.save_if_changed(cx);
        }),
        cx.on_app_quit(|shell, _| {
            if let Some(saver) = &shell.saver {
                if !saver.flush() {
                    // The app is going: the console is all that is left.
                    eprintln!("the layout could not be saved before quitting");
                }
            }
            async {}
        }),
    ]
}

/// Puts what the layout writer reports in the log, for as long as the
/// shell lives. Started while the shell is made: the task first runs once
/// the shell is in place, and takes the reports from its saver.
fn log_save_reports(cx: &mut Context<Shell>) {
    cx.spawn(async move |shell, cx| {
        let Ok(Some(mut reports)) = shell.update(cx, |shell, _| shell.saver.as_mut().and_then(Saver::reports)) else {
            return;
        };
        while let Some(report) = reports.next().await {
            let logged = shell.update(cx, |shell, cx| match report {
                SaveReport::Failed {
                    error,
                    retry_in: Some(pause),
                } => shell.log_warning(
                    format!(
                        "Could not save the window layout ({error}). Trying again in {} s.",
                        pause.as_secs().max(1)
                    ),
                    cx,
                ),
                SaveReport::Failed { error, retry_in: None } => shell.log_error(
                    format!("Could not save the window layout ({error}). The next change tries again."),
                    cx,
                ),
                SaveReport::Recovered => shell.log_info("Saved the window layout again", cx),
            });
            if logged.is_err() {
                break;
            }
        }
    })
    .detach();
}

impl Shell {
    /// Share of a split's first child, from its live sizes.
    pub(super) fn split_ratio(&self, section: u32, split: u32, cx: &App) -> Option<f32> {
        let state = self.split_states.get(&(section, split))?;
        match state.read(cx).sizes().as_slice() {
            [first, second] => {
                let (first, second) = (f32::from(*first), f32::from(*second));
                (first + second > 0.).then(|| first / (first + second))
            }
            _ => None,
        }
    }

    /// The live layout as it would be saved.
    fn capture(&self, cx: &App) -> persist::SavedState {
        let ratio = |section: u32, split: u32| self.split_ratio(section, split, cx);
        let tree = self.file_tree.read(cx);
        persist::capture(&LayoutView {
            sections: &self.sections,
            ratio: &ratio,
            nav_expanded: self.nav.is_expanded(),
            rail_views: self.rail_views,
            sections_fill: self.sections_fill,
            // On for this run only by `--extension`: saved as it was.
            developer_mode: self.developer_mode && !self.extensions.developer_for_run(),
            posts_need_approval: self.posts.need_approval,
            post_clip_buttons: self.post_clip_buttons,
            post_hide_ads: self.post_hide_ads,
            post_scores: self.post_scores,
            theme: self.theme,
            guide_language: self.guide_language,
            animations: self.motion.setting,
            panes_per_section: self.open_where.limit,
            file_tree_visible: self.file_tree_visible,
            file_tree_width: self.file_tree_width(cx),
            docks: &self.docks,
            window: self.window_bounds,
            workspace_folder: tree.folder(),
            social: &self.social,
            social_runs: self.saved_column_runs(),
            open_notes: self.saved_notes(cx),
            open_pages: self.saved_pages(cx),
            extensions: self.extensions.saved(),
        })
    }

    /// Hands the layout to the saver when it differs from the last one
    /// handed over. Cheap: a few small strings per section.
    pub(super) fn save_if_changed(&mut self, cx: &App) {
        // Before the first frame the layout is not all restored yet (the
        // saved pages open with it): nothing is a change of the user's.
        if self.saver.is_none() || self.first_frame {
            return;
        }
        let state = self.capture(cx);
        if self.last_saved.as_ref() == Some(&state) {
            return;
        }
        if let Some(saver) = &self.saver {
            saver.save(state.clone());
        }
        self.last_saved = Some(state);
    }

    /// Takes the layout as it is now as already saved: what was loaded, and
    /// the start-up flags that only apply to this run.
    pub fn mark_saved(&mut self, cx: &App) {
        if self.saver.is_some() {
            self.last_saved = Some(self.capture(cx));
        }
    }

    /// Whether the layout is as last saved (or marked so), with nothing of
    /// the user's waiting to be written.
    pub(super) fn layout_unchanged(&self, cx: &App) -> bool {
        self.saver.is_none() || self.last_saved.as_ref() == Some(&self.capture(cx))
    }

    /// The saved layout's file is there but could not be read (`what`: its
    /// path and why): this run started from the default layout and saves
    /// none, so the file stays as it was. Said in the log and once on
    /// screen, since the arrangement made in this run will not come back.
    pub fn note_layout_unreadable(&mut self, what: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = format!(
            "Could not read the saved layout {what}. This run starts from the default layout and does not \
             save it, so the saved one is left as it was."
        );
        self.log_warning(&text, cx);
        super::overlays::notify_warning(text, window, cx);
    }
}
