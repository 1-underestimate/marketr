//! The user's own browser extensions on screen: the Extensions group of the
//! Settings dialog (only while Developer mode is on), adding a folder (after
//! the notice, before the first one), switching, removing, reloading pages
//! after a change, opening an extension's own page, and telling the
//! browsing profile what to load. The list and what each row says are
//! `crate::extensions`; loading is web-pane's.

use std::path::{Path, PathBuf};

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    switch::Switch,
    v_flex,
};
use gpui_kit::*;
use web_pane::extension::{ExtensionReport, read_manifest};

use super::Shell;
use super::overlays;
use crate::extensions::{self, Browser, Entry, RowState};
use crate::ui;

impl Shell {
    /// At start: checks every listed folder and tells the browsing profile
    /// what to load when its browser starts.
    pub(super) fn init_extensions(&mut self, cx: &mut Context<Self>) {
        self.check_extension_folders(self.extensions.unchecked(), cx);
        self.push_extensions(cx);
    }

    /// `--extension`: folders the browsing profile loads for this run
    /// only, with Developer mode on. Nothing about them is saved.
    pub fn add_run_extensions(&mut self, folders: &[String], cx: &mut Context<Self>) {
        if folders.is_empty() {
            return;
        }
        for folder in folders {
            let path = std::path::absolute(folder).unwrap_or_else(|_| PathBuf::from(folder));
            self.extensions.add_run_only(path);
        }
        // Developer mode for the run, without opening its panel, and not
        // saved as on (`shell/saving.rs`).
        if !self.developer_mode {
            self.developer_mode = true;
            self.extensions.set_developer_for_run(true);
        }
        self.init_extensions(cx);
        cx.notify();
    }

    /// Checks folders off the UI thread (the manifest, and that this
    /// machine's WebView2 is new enough for it), then shows the result.
    fn check_extension_folders(&mut self, folders: Vec<PathBuf>, cx: &mut Context<Self>) {
        if folders.is_empty() {
            return;
        }
        let task = cx.background_spawn(async move {
            let runtime = runtime_version();
            folders
                .into_iter()
                .map(|folder| {
                    let checked = read_manifest(&folder).and_then(|manifest| {
                        manifest.check_runtime(runtime.as_deref())?;
                        Ok(manifest)
                    });
                    (folder, checked)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let checked = task.await;
            let _ = this.update(cx, |shell, cx| {
                for (folder, result) in checked {
                    shell.extensions.set_check(&folder, result);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Checks every folder again (the Settings dialog opened: a folder may
    /// have gone or changed since).
    pub(super) fn recheck_extensions(&mut self, cx: &mut Context<Self>) {
        if self.developer_mode {
            self.check_extension_folders(self.extensions.folders(), cx);
        }
    }

    /// Tells the browsing profile what to load now: at once when its
    /// browser runs extensions, when it starts if it has not, after a
    /// restart if it started without them.
    fn push_extensions(&mut self, cx: &mut Context<Self>) {
        let wanted = self.extensions.wanted(self.developer_mode);
        let Some(report) = browser_side::push(self, wanted, cx) else {
            cx.notify();
            return;
        };
        self.extensions.begin_change();
        cx.spawn(async move |this, cx| {
            let report = report.await;
            let _ = this.update(cx, |shell, cx| {
                if let Some(report) = report {
                    shell.note_extension_failures(&report, cx);
                    shell.extensions.set_report(report);
                }
                shell.extensions.end_change();
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The browsing profile finished its first load of extensions (each of
    /// its views that waited says so; the first one counts).
    pub(super) fn extensions_loaded(&mut self, report: Option<ExtensionReport>, cx: &mut Context<Self>) {
        let Some(report) = report else { return };
        if self.extensions.report() == Some(&report) {
            return;
        }
        self.note_extension_failures(&report, cx);
        let loaded = report.folders.iter().filter(|l| l.result.as_ref().is_ok_and(|i| i.enabled)).count();
        if loaded > 0 {
            self.log_info(format!("Loaded {loaded} extension(s) into the browser"), cx);
        }
        self.extensions.set_report(report);
        cx.notify();
    }

    /// Writes to the log why a folder did not load.
    fn note_extension_failures(&mut self, report: &ExtensionReport, cx: &mut Context<Self>) {
        for loaded in &report.folders {
            if let Err(why) = &loaded.result {
                let name = extensions::folder_name(&loaded.folder);
                self.log_warning(format!("The extension in {name} did not load: {why}"), cx);
            }
        }
    }

    /// Where the browsing profile's browser is.
    pub(super) fn extension_browser(&self, cx: &mut App) -> Browser {
        browser_side::state(self, cx)
    }

    /// Whether the browsing profile starts its browser with extensions:
    /// as it already runs, or, before it starts, whether Developer mode is
    /// on and a folder is switched on.
    pub(super) fn browsing_starts_with_extensions(&self, cx: &mut App) -> bool {
        match self.extension_browser(cx) {
            Browser::Running { extensions } => extensions,
            Browser::NotStarted => self.extensions.start_with_extensions(self.developer_mode),
        }
    }

    /// Developer mode went on or off: on checks the folders again, and
    /// both tell the browser (off switches every extension off and keeps
    /// the list). Says what happened when it is turned off.
    pub(super) fn extensions_developer_mode_changed(&mut self, cx: &mut Context<Self>) {
        if self.developer_mode {
            self.check_extension_folders(self.extensions.folders(), cx);
        }
        self.push_extensions(cx);
    }

    /// Whether any extension runs in the browser now.
    pub(super) fn extensions_running(&self) -> bool {
        self.extensions
            .report()
            .is_some_and(|report| report.folders.iter().any(|l| l.result.as_ref().is_ok_and(|i| i.enabled)))
    }

    /// `Add folder...`: the notice first while the list is empty, then the
    /// system's folder chooser.
    fn choose_extension_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.extensions.is_empty() {
            self.prompt_extension_folder(window, cx);
            return;
        }
        let shell = cx.weak_entity();
        overlays::confirm(
            "Before you add an extension",
            extensions::NOTICE,
            "Choose a Folder...",
            move |window, cx| {
                let _ = shell.update(cx, |shell, cx| shell.prompt_extension_folder(window, cx));
            },
            window,
            cx,
        );
    }

    fn prompt_extension_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Add Extension".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let picked = match answer.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(error)) => {
                    let _ = this.update_in(cx, |_, window, cx| {
                        overlays::notify_error(format!("The folder chooser failed: {error}"), window, cx);
                    });
                    None
                }
                // Cancelled.
                _ => None,
            };
            let Some(picked) = picked else { return };
            // A folder that wraps the extension's own folder lists that one.
            let folder = cx.background_spawn(async move { extensions::resolve_folder(&picked) }).await;
            let _ = this.update_in(cx, |shell, window, cx| shell.add_extension_folder(folder, window, cx));
        })
        .detach();
    }

    fn add_extension_folder(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(why) = self.extensions.add(folder.clone()) {
            overlays::notify_warning(why.to_string(), window, cx);
            return;
        }
        self.log_info(format!("Added the extension folder {}", folder.display()), cx);
        self.check_extension_folders(vec![folder], cx);
        self.push_extensions(cx);
    }

    /// `Remove`: asks first, saying whether the settings the extension saved
    /// in the app's browser go with it (they do when the browser runs it).
    fn confirm_remove_extension(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let name = self
            .extensions
            .entry(&folder)
            .and_then(|entry| entry.manifest().map(|m| m.name.clone()))
            .unwrap_or_else(|| extensions::folder_name(&folder));
        let loaded = self.extension_browser(cx) == (Browser::Running { extensions: true })
            && self.extensions.report().and_then(|report| report.of(&folder)).is_some_and(|loaded| loaded.is_ok());
        let shell = cx.weak_entity();
        overlays::confirm(
            format!("Remove {name}?"),
            extensions::remove_notice(loaded),
            "Remove",
            move |_, cx| {
                let _ = shell.update(cx, |shell, cx| shell.remove_extension_folder(&folder, cx));
            },
            window,
            cx,
        );
    }

    fn remove_extension_folder(&mut self, folder: &Path, cx: &mut Context<Self>) {
        if self.extensions.remove(folder) {
            self.log_info(format!("Removed the extension folder {} from the list", folder.display()), cx);
            self.push_extensions(cx);
        }
    }

    fn switch_extension(&mut self, folder: &Path, on: bool, cx: &mut Context<Self>) {
        if self.extensions.set_on(folder, on) {
            self.push_extensions(cx);
        }
    }

    /// Reloads every page of the browsing profile, so a change of the
    /// extensions shows on pages that were already open.
    fn reload_extension_pages(&mut self, cx: &mut Context<Self>) {
        browser_side::reload_pages(self, cx);
        self.extensions.pages_reloaded();
        cx.notify();
    }

    /// `Open`: the extension's popup (or its options page) in a small
    /// window of the browsing profile.
    fn open_extension_page(&mut self, folder: &Path, options: bool, cx: &mut Context<Self>) {
        let Some(entry) = self.extensions.entry(folder) else { return };
        let page = if options { entry.options_page() } else { entry.page() };
        let name = entry.manifest().map(|m| m.name.clone()).unwrap_or_else(|| extensions::folder_name(folder));
        let id = self
            .extensions
            .report()
            .and_then(|report| report.of(folder))
            .and_then(|loaded| loaded.as_ref().ok())
            .map(|info| info.id.clone());
        let (Some(page), Some(id)) = (page.map(str::to_string), id) else { return };
        let title = if options { format!("{name}: options") } else { name };
        browser_side::open_page(self, &id, &page, title, cx);
    }
}

/// The installed WebView2's version, when there is one to ask.
fn runtime_version() -> Option<String> {
    #[cfg(windows)]
    {
        web_pane::runtime_version().ok()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// The browser's side of it; on Windows only (elsewhere no browser runs).
#[cfg(windows)]
mod browser_side {
    use futures::future::LocalBoxFuture;
    use gpui_kit::*;
    use web_pane::{ExtensionChange, ExtensionReport, WantedExtension};

    use super::super::Shell;
    use crate::extensions::Browser;

    pub fn state(shell: &Shell, cx: &mut App) -> Browser {
        match shell.browsing_profile_dir().and_then(|dir| web_pane::profile_runs_extensions(&dir, cx)) {
            Some(extensions) => Browser::Running { extensions },
            None => Browser::NotStarted,
        }
    }

    /// Hands the wanted folders to the browsing profile; the report to wait
    /// for when the change is made now.
    pub fn push(
        shell: &Shell,
        wanted: Vec<WantedExtension>,
        cx: &mut App,
    ) -> Option<LocalBoxFuture<'static, Option<ExtensionReport>>> {
        let dir = shell.browsing_profile_dir()?;
        match web_pane::set_profile_extensions(&dir, wanted, cx) {
            ExtensionChange::Live(report) => Some(report),
            ExtensionChange::AtStart | ExtensionChange::AfterRestart => None,
        }
    }

    pub fn reload_pages(shell: &Shell, cx: &mut App) {
        for view in shell.browsing_views() {
            view.update(cx, |view, cx| view.reload(cx));
        }
    }

    pub fn open_page(shell: &Shell, id: &str, page: &str, title: String, cx: &mut Context<Shell>) {
        // The manifest's pages are plain paths (see `parse_manifest`).
        let Some(url) = web_pane::extension::extension_page_url(id, page) else { return };
        let Some(profile) = shell.browsing_profile(cx) else { return };
        let weak = cx.weak_entity();
        super::super::extension_page::open(profile, url, id.to_string(), title, weak, cx);
    }
}

#[cfg(not(windows))]
mod browser_side {
    use futures::future::LocalBoxFuture;
    use gpui_kit::*;
    use web_pane::{ExtensionReport, WantedExtension};

    use super::super::Shell;
    use crate::extensions::Browser;

    pub fn state(_shell: &Shell, _cx: &mut App) -> Browser {
        Browser::NotStarted
    }

    pub fn push(
        _shell: &Shell,
        _wanted: Vec<WantedExtension>,
        _cx: &mut App,
    ) -> Option<LocalBoxFuture<'static, Option<ExtensionReport>>> {
        None
    }

    pub fn reload_pages(_shell: &Shell, _cx: &mut App) {}

    pub fn open_page(_shell: &Shell, _id: &str, _page: &str, _title: String, _cx: &mut Context<Shell>) {}
}

// ------------------------------------------------------------------ the group

/// What the group shows, read from the shell at each draw.
struct Shown {
    entries: Vec<(Entry, RowState)>,
    browser: Browser,
    needs_restart: bool,
    reload_offered: bool,
    /// Why nothing at all can load (no extension support).
    error: Option<String>,
}

/// The Extensions group of the Settings dialog: `None` while Developer mode
/// is off (the list is kept).
pub(super) fn extensions_group(shell: &Entity<Shell>, cx: &mut App) -> Option<AnyElement> {
    let shown = {
        if !shell.read(cx).developer_mode {
            return None;
        }
        let browser = shell.update(cx, |shell, cx| shell.extension_browser(cx));
        let shell = shell.read(cx);
        let list = &shell.extensions;
        Shown {
            entries: list.entries().iter().map(|e| (e.clone(), list.row_state(e, browser))).collect(),
            browser,
            needs_restart: list.needs_restart(browser),
            reload_offered: list.reload_offered() && browser == (Browser::Running { extensions: true }),
            error: list.report().and_then(|r| r.error.as_ref()).map(ToString::to_string),
        }
    };
    let weak = shell.downgrade();
    let theme = cx.theme();
    let (muted, warning) = (theme.muted_foreground, theme.warning);
    let note = |text: String| div().text_xs().text_color(muted).child(text);

    let mut rows: Vec<AnyElement> = vec![
        note("Unpacked extensions of your own, loaded into the app's browser (Browser tabs and SNS columns).".into())
            .into_any_element(),
    ];
    if shown.entries.is_empty() {
        rows.push(note("No extensions yet. Add the folder that holds an extension's manifest.json.".into()).into_any_element());
    }
    for (index, (entry, state)) in shown.entries.iter().enumerate() {
        rows.push(extension_row(index, entry, state, weak.clone(), cx));
    }
    if let Some(error) = shown.error {
        rows.push(div().text_xs().text_color(warning).child(error).into_any_element());
    }
    if shown.needs_restart {
        let why = match shown.browser {
            Browser::Running { extensions: false } => {
                "Takes effect after restart: the browser started without extensions. Close the app and open it again."
            }
            _ => "Takes effect after restart. Close the app and open it again.",
        };
        rows.push(div().text_xs().text_color(warning).child(why).into_any_element());
    }

    let add = {
        let weak = weak.clone();
        Button::new("extensions-add")
            .outline()
            .small()
            .label("Add Folder...")
            .on_click(move |_, window, cx| {
                let _ = weak.update(cx, |shell, cx| shell.choose_extension_folder(window, cx));
            })
    };
    let reload = shown.reload_offered.then(|| {
        let weak = weak.clone();
        h_flex()
            .gap(px(ui::EXTENSION_ROW_GAP))
            .items_center()
            .child(
                Button::new("extensions-reload")
                    .ghost()
                    .small()
                    .label("Reload Pages")
                    .on_click(move |_, _, cx| {
                        let _ = weak.update(cx, |shell, cx| shell.reload_extension_pages(cx));
                    }),
            )
            .child(note("Open pages show the change after a reload.".into()))
    });
    rows.push(
        h_flex()
            .gap(px(ui::EXTENSION_LIST_GAP))
            .items_center()
            .flex_wrap()
            .child(add)
            .children(reload)
            .into_any_element(),
    );
    Some(super::settings::group("Extensions", rows, cx).into_any_element())
}

/// One folder: its name and version and its switch, the folder, then its
/// state and its buttons.
fn extension_row(index: usize, entry: &Entry, state: &RowState, shell: WeakEntity<Shell>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (muted, border) = (theme.muted_foreground, theme.border);
    let colour = match state {
        RowState::Running => theme.success,
        RowState::Off => muted,
        RowState::Missing | RowState::Broken(_) | RowState::Failed(_) => theme.danger,
        RowState::Checking | RowState::Applying | RowState::AtFirstPage | RowState::AfterRestart => theme.warning,
    };
    let manifest = entry.manifest();
    let name = manifest.map(|m| m.name.clone()).unwrap_or_else(|| extensions::folder_name(&entry.folder));
    let version = manifest.map(|m| m.version.clone());
    let folder = entry.folder.display().to_string();
    let short = extensions::shorten_middle(&folder, ui::EXTENSION_PATH_CHARS);

    let switch = {
        let (shell, path) = (shell.clone(), entry.folder.clone());
        Switch::new(("extension-switch", index))
            .checked(entry.on)
            .small()
            .accessibility_label(format!("Run {name}"))
            .on_click(move |on: &bool, _, cx| {
                let _ = shell.update(cx, |shell, cx| shell.switch_extension(&path, *on, cx));
            })
    };
    let open = state.can_open().then(|| entry.page()).flatten().map(|_| {
        let (shell, path) = (shell.clone(), entry.folder.clone());
        Button::new(("extension-open", index)).outline().xsmall().label("Open").on_click(move |_, _, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_extension_page(&path, false, cx));
        })
    });
    let options = state.can_open().then(|| entry.options_page()).flatten().map(|_| {
        let (shell, path) = (shell.clone(), entry.folder.clone());
        Button::new(("extension-options", index)).ghost().xsmall().label("Options").on_click(move |_, _, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_extension_page(&path, true, cx));
        })
    });
    let remove = {
        let path = entry.folder.clone();
        Button::new(("extension-remove", index)).ghost().xsmall().label("Remove").on_click(move |_, window, cx| {
            let _ = shell.update(cx, |shell, cx| shell.confirm_remove_extension(path.clone(), window, cx));
        })
    };
    // Running, but with nothing of its own to show here.
    let no_page = (state.can_open() && entry.page().is_none()).then(|| "No popup or options page");
    let run_only = entry.run_only.then(|| "For this run only");
    let detail = state.detail().map(|why| div().w_full().text_xs().text_color(colour).child(why.to_string()));

    v_flex()
        .id(("extension-row", index))
        .w_full()
        .gap(px(ui::EXTENSION_ROW_GAP))
        .p(px(ui::EXTENSION_ROW_PADDING))
        .rounded(px(ui::EXTENSION_ROW_RADIUS))
        .border_1()
        .border_color(border)
        .child(
            h_flex()
                .w_full()
                .gap(px(ui::EXTENSION_ROW_GAP))
                .items_center()
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(ui::EXTENSION_ROW_GAP))
                        .items_baseline()
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name),
                        )
                        .children(version.map(|v| div().flex_none().text_xs().text_color(muted).child(v))),
                )
                .child(div().flex_none().child(switch)),
        )
        .child(
            div()
                .id(("extension-folder", index))
                .text_xs()
                .text_color(muted)
                .whitespace_nowrap()
                .overflow_hidden()
                .child(short)
                .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(folder.clone()).build(window, cx)),
        )
        .child(
            h_flex()
                .w_full()
                .gap(px(ui::EXTENSION_ROW_GAP))
                .items_center()
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(ui::EXTENSION_ROW_GAP))
                        .items_center()
                        .text_xs()
                        .text_color(if state.is_problem() { colour } else { muted })
                        .child(div().flex_none().size(px(ui::STATUS_DOT)).rounded_full().bg(colour))
                        .child(div().flex_none().child(state.label()))
                        .children(no_page.map(|text| div().flex_none().text_color(muted).child(format!("· {text}"))))
                        .children(run_only.map(|text| div().flex_none().text_color(muted).child(format!("· {text}")))),
                )
                .child(h_flex().flex_none().gap(px(ui::EXTENSION_BUTTON_GAP)).children(open).children(options).child(remove)),
        )
        .children(detail)
        .into_any_element()
}
