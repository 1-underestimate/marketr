//! The user's own browser extensions as the app keeps them: a list of
//! unpacked extension folders, saved with the layout (each folder's path and
//! its switch, nothing else), shown in Settings while Developer mode is on
//! and loaded into the browsing profile (the one Browser panes and SNS
//! columns use; the media profile never loads any).
//!
//! Nothing is bundled, downloaded or installed: a folder is the user's, and
//! stays where it is. What each row says is decided here, from the folder's
//! check, whether the browser runs extensions and its last report, so the
//! list says only what is true (`Takes effect after restart` when the
//! browser started without them). Pure, tested without a window.

use std::path::{Path, PathBuf};

use serde::Serialize;
use web_pane::extension::{ExtensionError, ExtensionManifest, ExtensionReport, WantedExtension};
use web_pane::profile::dir_key;

/// What the user reads and confirms before the first folder is added.
pub const NOTICE: &str = "An extension can read and change every page in this app's browser, including \
pages you are signed in to. The app does not check what an extension does: add only extensions you \
wrote yourself or trust. Some sites' terms restrict tools that change their pages.";

/// The sentence when a folder is added twice.
pub const ALREADY_LISTED: &str = "That folder is already in the list.";

/// What `Remove` says before a folder leaves the list. `loaded`: the
/// browser runs it now, and WebView2 deletes what an extension saved when
/// it is removed from the browser.
pub fn remove_notice(loaded: bool) -> &'static str {
    if loaded {
        "It leaves the list and the app's browser, and the settings it saved in the app's browser are \
         deleted. The folder on your disk stays."
    } else {
        "It leaves the list and no longer loads. The folder on your disk stays, and so do the settings \
         it saved in the app's browser."
    }
}

/// One folder as saved: its path and its switch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SavedExtension {
    pub folder: String,
    pub on: bool,
}

/// One folder of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub folder: PathBuf,
    /// Switched on: it runs (once the browser has loaded it).
    pub on: bool,
    /// Named by `--extension` for this run only: listed, never saved.
    pub run_only: bool,
    /// The folder's check; `None` while it runs.
    pub check: Option<Result<ExtensionManifest, ExtensionError>>,
}

impl Entry {
    fn new(folder: PathBuf, on: bool, run_only: bool) -> Self {
        Self { folder, on, run_only, check: None }
    }

    /// The manifest, once the folder passed its check.
    pub fn manifest(&self) -> Option<&ExtensionManifest> {
        self.check.as_ref()?.as_ref().ok()
    }

    /// The page `Open` shows: the popup, else the options page.
    pub fn page(&self) -> Option<&str> {
        let manifest = self.manifest()?;
        manifest.popup.as_deref().or(manifest.options.as_deref())
    }

    /// The options page, when there is a popup as well (else `page` is it).
    pub fn options_page(&self) -> Option<&str> {
        let manifest = self.manifest()?;
        manifest.popup.as_ref().and(manifest.options.as_deref())
    }
}

/// Where the browsing profile's browser is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Browser {
    /// Not started: it starts with extensions when a page first opens, if
    /// Developer mode is on and a folder of the list is switched on.
    NotStarted,
    /// Started, with extensions on or off; that is fixed until it restarts.
    Running { extensions: bool },
}

/// What a row says about its folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowState {
    Checking,
    /// The folder is gone; it can be removed from the list.
    Missing,
    /// The folder is not an extension the browser can load, and why.
    Broken(String),
    Off,
    Running,
    /// A change is being made in the running browser.
    Applying,
    /// The browser has not started: it loads with the first page.
    AtFirstPage,
    /// The browser started without extensions.
    AfterRestart,
    /// The browser refused it, and why.
    Failed(String),
}

impl RowState {
    /// The few words of the row's status line.
    pub fn label(&self) -> &'static str {
        match self {
            RowState::Checking => "Checking the folder...",
            RowState::Missing => "The folder is missing",
            RowState::Broken(_) | RowState::Failed(_) => "Not loaded",
            RowState::Off => "Off",
            RowState::Running => "Running",
            RowState::Applying => "Applying...",
            RowState::AtFirstPage => "Loads with the first page",
            RowState::AfterRestart => "Takes effect after restart",
        }
    }

    /// Why it is not loaded, as a sentence under the status line.
    pub fn detail(&self) -> Option<&str> {
        match self {
            RowState::Broken(why) | RowState::Failed(why) => Some(why),
            _ => None,
        }
    }

    /// Whether `Open` can show its page now.
    pub fn can_open(&self) -> bool {
        *self == RowState::Running
    }

    /// Whether the row says something is wrong.
    pub fn is_problem(&self) -> bool {
        matches!(self, RowState::Missing | RowState::Broken(_) | RowState::Failed(_))
    }
}

/// The list and what the browser last said about it.
#[derive(Clone, Debug, Default)]
pub struct Extensions {
    entries: Vec<Entry>,
    /// The browsing profile's last report; `None` before its first load.
    report: Option<ExtensionReport>,
    /// Changes being made in the running browser.
    applying: usize,
    /// Pages open before a change show it after a reload.
    reload_offered: bool,
    /// Developer mode was turned on by `--extension` for this run only:
    /// it is not saved as on.
    developer_for_run: bool,
}

impl Extensions {
    /// The saved list, then the folders named for this run (a folder in
    /// both is listed once, as saved: the run's argument changes nothing
    /// that is saved).
    pub fn new(saved: Vec<SavedExtension>, run_only: Vec<PathBuf>) -> Self {
        let mut list = Self::default();
        for saved in saved {
            let folder = PathBuf::from(saved.folder);
            if list.position(&folder).is_none() {
                list.entries.push(Entry::new(folder, saved.on, false));
            }
        }
        for folder in run_only {
            if list.position(&folder).is_none() {
                list.entries.push(Entry::new(folder, true, true));
            }
        }
        list
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn position(&self, folder: &Path) -> Option<usize> {
        let key = dir_key(folder);
        self.entries.iter().position(|e| dir_key(&e.folder) == key)
    }

    /// Adds a folder, switched on. The same folder (any spelling) twice is
    /// refused with [`ALREADY_LISTED`]; so is a path that is not absolute.
    pub fn add(&mut self, folder: PathBuf) -> Result<(), &'static str> {
        if !folder.is_absolute() {
            return Err("Choose a folder by its full path.");
        }
        if self.position(&folder).is_some() {
            return Err(ALREADY_LISTED);
        }
        self.entries.push(Entry::new(folder, true, false));
        Ok(())
    }

    /// A folder named for this run only (`--extension`): listed switched
    /// on, never saved. One already listed stays as it is.
    pub fn add_run_only(&mut self, folder: PathBuf) {
        if self.position(&folder).is_none() {
            self.entries.push(Entry::new(folder, true, true));
        }
    }

    /// Every listed folder.
    pub fn folders(&self) -> Vec<PathBuf> {
        self.entries.iter().map(|e| e.folder.clone()).collect()
    }

    /// The entry of a folder (any spelling).
    pub fn entry(&self, folder: &Path) -> Option<&Entry> {
        self.position(folder).map(|index| &self.entries[index])
    }

    /// Takes a folder off the list (never off the disk). False if it was
    /// not listed.
    pub fn remove(&mut self, folder: &Path) -> bool {
        match self.position(folder) {
            Some(index) => {
                self.entries.remove(index);
                true
            }
            None => false,
        }
    }

    /// Switches a folder on or off. False if nothing changed.
    pub fn set_on(&mut self, folder: &Path, on: bool) -> bool {
        match self.position(folder) {
            Some(index) if self.entries[index].on != on => {
                self.entries[index].on = on;
                true
            }
            _ => false,
        }
    }

    /// Records a folder's check. A check for a folder no longer listed is
    /// dropped.
    pub fn set_check(&mut self, folder: &Path, check: Result<ExtensionManifest, ExtensionError>) {
        if let Some(index) = self.position(folder) {
            self.entries[index].check = Some(check);
        }
    }

    /// The folders whose check has not come back.
    pub fn unchecked(&self) -> Vec<PathBuf> {
        self.entries.iter().filter(|e| e.check.is_none()).map(|e| e.folder.clone()).collect()
    }

    /// What is saved: the folders not named for this run only.
    pub fn saved(&self) -> Vec<SavedExtension> {
        self.entries
            .iter()
            .filter(|e| !e.run_only)
            .map(|e| SavedExtension { folder: e.folder.to_string_lossy().into_owned(), on: e.on })
            .collect()
    }

    /// What the browsing profile is asked to load. With Developer mode off
    /// every folder is switched off: nothing runs, the list stays.
    pub fn wanted(&self, developer_mode: bool) -> Vec<WantedExtension> {
        self.entries
            .iter()
            .map(|e| WantedExtension { folder: e.folder.clone(), enabled: developer_mode && e.on })
            .collect()
    }

    /// Whether a browsing profile that starts now runs extensions: only
    /// with Developer mode on and a folder switched on. Otherwise its
    /// browser starts as it did before extensions existed.
    pub fn start_with_extensions(&self, developer_mode: bool) -> bool {
        developer_mode && self.entries.iter().any(|e| e.on)
    }

    /// Whether Developer mode is on only because `--extension` turned it
    /// on for this run.
    pub fn developer_for_run(&self) -> bool {
        self.developer_for_run
    }

    pub fn set_developer_for_run(&mut self, on: bool) {
        self.developer_for_run = on;
    }

    pub fn report(&self) -> Option<&ExtensionReport> {
        self.report.as_ref()
    }

    /// The browser's report after a load or a change.
    pub fn set_report(&mut self, report: ExtensionReport) {
        self.report = Some(report);
    }

    pub fn begin_change(&mut self) {
        self.applying += 1;
    }

    /// A change in the running browser is done: open pages need a reload.
    pub fn end_change(&mut self) {
        self.applying = self.applying.saturating_sub(1);
        self.reload_offered = true;
    }

    pub fn is_applying(&self) -> bool {
        self.applying > 0
    }

    pub fn reload_offered(&self) -> bool {
        self.reload_offered
    }

    pub fn pages_reloaded(&mut self) {
        self.reload_offered = false;
    }

    /// What row `entry` says.
    pub fn row_state(&self, entry: &Entry, browser: Browser) -> RowState {
        match &entry.check {
            None => return RowState::Checking,
            Some(Err(ExtensionError::Missing)) => return RowState::Missing,
            Some(Err(e)) => return RowState::Broken(e.to_string()),
            Some(Ok(_)) => {}
        }
        match browser {
            Browser::NotStarted if entry.on => RowState::AtFirstPage,
            Browser::Running { extensions: false } if entry.on => RowState::AfterRestart,
            Browser::NotStarted | Browser::Running { extensions: false } => RowState::Off,
            Browser::Running { extensions: true } => {
                if self.is_applying() {
                    return RowState::Applying;
                }
                let Some(report) = &self.report else {
                    // The first load has not finished.
                    return if entry.on { RowState::AtFirstPage } else { RowState::Off };
                };
                match report.of(&entry.folder) {
                    Some(Ok(info)) if info.enabled == entry.on => {
                        if entry.on { RowState::Running } else { RowState::Off }
                    }
                    Some(Ok(_)) => RowState::Applying,
                    // Switched off but still running is said too.
                    Some(Err(e)) if entry.on || *e == ExtensionError::NotSwitched(false) => {
                        RowState::Failed(e.to_string())
                    }
                    // Switched off: what went wrong when it was on is past.
                    Some(Err(_)) | None if !entry.on => RowState::Off,
                    // Not loaded in this run's browser: listed after its
                    // last change. Starting again loads it.
                    _ => RowState::AfterRestart,
                }
            }
        }
    }

    /// Whether any row waits for a restart.
    pub fn needs_restart(&self, browser: Browser) -> bool {
        self.entries.iter().any(|e| self.row_state(e, browser) == RowState::AfterRestart)
    }
}

/// A folder path cut in the middle to `max` characters, keeping its start
/// (the drive) and its end (the folder's own name): `C:\Users\…\x-score`.
pub fn shorten_middle(path: &str, max: usize) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= max || max < 5 {
        return path.to_string();
    }
    let keep = max - 1;
    let tail = keep * 2 / 3;
    let head = keep - tail;
    let start: String = chars[..head].iter().collect();
    let end: String = chars[chars.len() - tail..].iter().collect();
    format!("{start}…{end}")
}

/// The folder to list for one the user picked: itself when it has a
/// `manifest.json`, else its only subfolder that has one (a downloaded
/// archive often unpacks to `name/name/manifest.json`), else itself, so its
/// check says what is missing. Touches the disk: call it off the UI thread.
pub fn resolve_folder(picked: &Path) -> PathBuf {
    if picked.join("manifest.json").is_file() {
        return picked.to_path_buf();
    }
    let Ok(read) = std::fs::read_dir(picked) else { return picked.to_path_buf() };
    let inner: Vec<PathBuf> = read
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && path.join("manifest.json").is_file())
        .take(2)
        .collect();
    match inner.as_slice() {
        [only] => only.clone(),
        _ => picked.to_path_buf(),
    }
}

/// A folder's own name, for messages.
pub fn folder_name(folder: &Path) -> String {
    folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| folder.display().to_string())
}

#[cfg(test)]
mod tests {
    use web_pane::extension::{ExtensionInfo, LoadedExtension};

    use super::*;

    fn abs(name: &str) -> PathBuf {
        if cfg!(windows) { PathBuf::from(format!("C:\\ext\\{name}")) } else { PathBuf::from(format!("/ext/{name}")) }
    }

    fn manifest(name: &str) -> ExtensionManifest {
        ExtensionManifest { manifest_version: 3, name: name.into(), version: "1.0".into(), ..Default::default() }
    }

    fn checked(list: &mut Extensions) {
        for folder in list.unchecked() {
            let name = folder_name(&folder);
            list.set_check(&folder, Ok(manifest(&name)));
        }
    }

    fn loaded(folder: PathBuf, id: &str, enabled: bool) -> LoadedExtension {
        LoadedExtension { folder, result: Ok(ExtensionInfo { id: id.into(), name: "n".into(), enabled }) }
    }

    #[test]
    fn the_same_folder_is_listed_once() {
        let mut list = Extensions::default();
        assert_eq!(list.add(abs("x-score")), Ok(()));
        assert_eq!(list.add(abs("x-score")), Err(ALREADY_LISTED));
        if cfg!(windows) {
            // Another spelling of the same folder.
            for spelling in ["c:\\EXT\\X-Score", "C:/ext/x-score/", "C:\\ext\\.\\x-score"] {
                assert_eq!(list.add(PathBuf::from(spelling)), Err(ALREADY_LISTED), "{spelling}");
            }
        }
        assert!(list.add(PathBuf::from("relative")).is_err());
        assert_eq!(list.add(abs("other")), Ok(()));
        assert_eq!(list.entries().len(), 2);
        // Added switched on, unchecked.
        assert!(list.entries().iter().all(|e| e.on && e.check.is_none() && !e.run_only));
    }

    #[test]
    fn remove_and_switch() {
        let mut list = Extensions::new(
            vec![SavedExtension { folder: abs("a").display().to_string(), on: true }],
            Vec::new(),
        );
        assert!(list.set_on(&abs("a"), false));
        assert!(!list.set_on(&abs("a"), false));
        assert!(!list.set_on(&abs("gone"), true));
        assert!(list.remove(&abs("a")));
        assert!(!list.remove(&abs("a")));
        assert!(list.is_empty());
    }

    #[test]
    fn the_saved_list_round_trips_and_run_only_folders_are_not_saved() {
        let saved = vec![
            SavedExtension { folder: abs("a").display().to_string(), on: true },
            SavedExtension { folder: abs("b").display().to_string(), on: false },
            // Listed twice in the file: once.
            SavedExtension { folder: abs("a").display().to_string(), on: false },
        ];
        let list = Extensions::new(saved.clone(), vec![abs("run"), abs("b")]);
        let folders: Vec<_> = list.entries().iter().map(|e| (folder_name(&e.folder), e.on, e.run_only)).collect();
        assert_eq!(
            folders,
            vec![("a".into(), true, false), ("b".into(), false, false), ("run".into(), true, true)]
        );
        // The run's folder is not saved, and the saved ones are as they were.
        assert_eq!(list.saved(), saved[..2].to_vec());
        let again = Extensions::new(list.saved(), Vec::new());
        assert_eq!(again.saved(), list.saved());
    }

    #[test]
    fn developer_mode_off_wants_nothing_running() {
        let mut list = Extensions::new(Vec::new(), vec![abs("a")]);
        list.add(abs("b")).unwrap();
        list.set_on(&abs("b"), false);
        assert_eq!(list.wanted(true).iter().map(|w| w.enabled).collect::<Vec<_>>(), vec![true, false]);
        assert!(list.wanted(false).iter().all(|w| !w.enabled));
        assert_eq!(list.wanted(false).len(), 2);
        assert!(list.start_with_extensions(true));
        assert!(!list.start_with_extensions(false));
        assert!(!Extensions::default().start_with_extensions(true));
        // Every folder switched off: the browser starts as without the list.
        list.set_on(&abs("a"), false);
        assert!(!list.start_with_extensions(true));
    }

    #[test]
    fn remove_says_whether_the_extension_s_settings_go_with_it() {
        assert!(remove_notice(true).contains("are deleted"));
        assert!(remove_notice(false).contains("so do the settings"));
        for loaded in [true, false] {
            assert!(remove_notice(loaded).contains("The folder on your disk stays"));
        }
    }

    #[test]
    fn rows_say_what_is_true() {
        let mut list = Extensions::new(Vec::new(), Vec::new());
        list.add(abs("good")).unwrap();
        assert_eq!(list.row_state(&list.entries()[0], Browser::NotStarted), RowState::Checking);
        checked(&mut list);
        let good = list.entries()[0].clone();
        assert_eq!(list.row_state(&good, Browser::NotStarted), RowState::AtFirstPage);
        // The browser started without extensions: only a restart loads it.
        assert_eq!(list.row_state(&good, Browser::Running { extensions: false }), RowState::AfterRestart);
        assert!(list.needs_restart(Browser::Running { extensions: false }));
        let on = Browser::Running { extensions: true };
        // Running with extensions, first load not done yet.
        assert_eq!(list.row_state(&good, on), RowState::AtFirstPage);
        list.set_report(ExtensionReport { folders: vec![loaded(abs("good"), "a", true)], error: None });
        assert_eq!(list.row_state(&good, on), RowState::Running);
        assert!(list.row_state(&good, on).can_open());
        assert!(!list.needs_restart(on));
        // Switched off: applying until the report says so.
        list.set_on(&abs("good"), false);
        let off = list.entries()[0].clone();
        list.begin_change();
        assert_eq!(list.row_state(&off, on), RowState::Applying);
        list.end_change();
        assert!(list.reload_offered());
        assert_eq!(list.row_state(&off, on), RowState::Applying);
        list.set_report(ExtensionReport { folders: vec![loaded(abs("good"), "a", false)], error: None });
        assert_eq!(list.row_state(&off, on), RowState::Off);
        // The browser would not switch it off: said, not hidden.
        let stuck = ExtensionError::NotSwitched(false);
        list.set_report(ExtensionReport {
            folders: vec![LoadedExtension { folder: abs("good"), result: Err(stuck.clone()) }],
            error: None,
        });
        assert_eq!(list.row_state(&off, on), RowState::Failed(stuck.to_string()));
        list.set_report(ExtensionReport { folders: vec![loaded(abs("good"), "a", false)], error: None });
        assert!(!list.row_state(&off, on).can_open());
        list.pages_reloaded();
        assert!(!list.reload_offered());
    }

    #[test]
    fn folders_that_fail_say_why() {
        let mut list = Extensions::new(Vec::new(), Vec::new());
        list.add(abs("gone")).unwrap();
        list.add(abs("broken")).unwrap();
        list.add(abs("refused")).unwrap();
        list.set_check(&abs("gone"), Err(ExtensionError::Missing));
        list.set_check(&abs("broken"), Err(ExtensionError::NoManifest));
        list.set_check(&abs("refused"), Ok(manifest("Refused")));
        // A check for a folder no longer listed is dropped.
        list.set_check(&abs("other"), Ok(manifest("Other")));
        let on = Browser::Running { extensions: true };
        list.set_report(ExtensionReport {
            folders: vec![LoadedExtension { folder: abs("refused"), result: Err(ExtensionError::NoExtensionSupport) }],
            error: Some(ExtensionError::NoExtensionSupport),
        });
        let states: Vec<RowState> = list.entries().iter().map(|e| list.row_state(e, on)).collect();
        assert_eq!(states[0], RowState::Missing);
        assert_eq!(states[1], RowState::Broken(ExtensionError::NoManifest.to_string()));
        assert_eq!(states[2], RowState::Failed(ExtensionError::NoExtensionSupport.to_string()));
        assert!(states.iter().all(RowState::is_problem));
        assert_eq!(states.iter().map(RowState::label).collect::<Vec<_>>(), ["The folder is missing", "Not loaded", "Not loaded"]);
        assert_eq!(states[1].detail(), Some(ExtensionError::NoManifest.to_string().as_str()));
        assert_eq!(states[0].detail(), None);
        // A missing folder can still be removed.
        assert!(list.remove(&abs("gone")));
    }

    #[test]
    fn pages_to_open() {
        let mut entry = Entry::new(abs("a"), true, false);
        assert_eq!(entry.page(), None);
        entry.check = Some(Ok(ExtensionManifest { popup: Some("popup.html".into()), ..manifest("A") }));
        assert_eq!((entry.page(), entry.options_page()), (Some("popup.html"), None));
        entry.check = Some(Ok(ExtensionManifest { options: Some("o.html".into()), ..manifest("A") }));
        assert_eq!((entry.page(), entry.options_page()), (Some("o.html"), None));
        entry.check = Some(Ok(ExtensionManifest { popup: Some("p.html".into()), options: Some("o.html".into()), ..manifest("A") }));
        assert_eq!((entry.page(), entry.options_page()), (Some("p.html"), Some("o.html")));
    }

    #[test]
    fn a_picked_folder_that_wraps_the_extension_lists_the_inner_one() {
        let root = std::env::temp_dir().join(format!("marktr-ext-resolve-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let outer = root.join("x-score-extension-master");
        let inner = outer.join("x-score-extension-master");
        std::fs::create_dir_all(&inner).unwrap();
        // No manifest anywhere: the picked folder, so its check says so.
        assert_eq!(resolve_folder(&outer), outer);
        std::fs::write(inner.join("manifest.json"), "{}").unwrap();
        assert_eq!(resolve_folder(&outer), inner);
        assert_eq!(resolve_folder(&inner), inner);
        // Two candidates: no guessing.
        let second = outer.join("other");
        std::fs::create_dir_all(&second).unwrap();
        std::fs::write(second.join("manifest.json"), "{}").unwrap();
        assert_eq!(resolve_folder(&outer), outer);
        // The picked folder's own manifest wins.
        std::fs::write(outer.join("manifest.json"), "{}").unwrap();
        assert_eq!(resolve_folder(&outer), outer);
        assert_eq!(resolve_folder(&root.join("gone")), root.join("gone"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn run_only_folders_are_added_once() {
        let mut list = Extensions::new(vec![SavedExtension { folder: abs("a").display().to_string(), on: false }], Vec::new());
        list.add_run_only(abs("a"));
        list.add_run_only(abs("b"));
        list.add_run_only(abs("b"));
        assert_eq!(list.folders(), vec![abs("a"), abs("b")]);
        assert!(!list.entry(&abs("a")).unwrap().on);
        assert!(list.entry(&abs("b")).unwrap().run_only);
        assert_eq!(list.saved().len(), 1);
    }

    #[test]
    fn long_folders_are_cut_in_the_middle() {
        let path = r"C:\Users\Someone\OneDrive\BACKUP\Downloads\x-score-extension-master\x-score-extension-master";
        let short = shorten_middle(path, 48);
        assert_eq!(short.chars().count(), 48);
        assert!(short.starts_with(r"C:\Users\"), "{short}");
        assert!(short.ends_with(r"\x-score-extension-master"), "{short}");
        assert!(short.contains('…'));
        assert_eq!(shorten_middle(r"C:\short", 48), r"C:\short");
        // Characters, not bytes.
        let japanese = "C:\\".to_string() + &"名前".repeat(40);
        assert_eq!(shorten_middle(&japanese, 20).chars().count(), 20);
    }
}
