//! The app-wide list of open profiles (a GPUI global): one browser start per
//! data folder, shared by every view of that profile, and the typed refusal
//! when a folder is asked for with other launch arguments.
//!
//! A folder is named by its file identity (volume and file index), so every
//! spelling of one folder (`\\?\C:\...`, a trailing dot, another case) is the
//! same folder. Each view that uses a folder holds a [`ProfileHold`]; a folder
//! is only forgotten when no view holds it.
//!
//! A profile whose browser runs extensions also keeps its extension work
//! here: the folders the host wants loaded, the first load (which every
//! view of the profile waits for before its first page, so a content
//! script sees that page from its start), later changes made one after the
//! other, and the last [`ExtensionReport`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use futures::FutureExt as _;
use futures::channel::oneshot;
use futures::future::{LocalBoxFuture, Shared};
use gpui_kit::{App, Global, Task};

use crate::ext_native::{self, ExtProfile};
use crate::extension::{ExtensionError, ExtensionReport, WantedExtension};
use crate::native::{self, Env, NativeWeb};
use crate::profile::{Claim, Profile, ProfileError, ProfileTable, dir_key};

pub(crate) type EnvFuture = Shared<LocalBoxFuture<'static, Result<Env, ProfileError>>>;

struct Entry {
    env: EnvFuture,
    /// One clone per view that uses the folder, plus this one.
    live: Rc<()>,
    /// The extension work, once the first view of a profile that runs
    /// extensions has its page.
    extensions: Option<ExtState>,
}

/// One profile's extensions.
struct ExtState {
    /// The profile's extension calls; an error when the runtime has none.
    profile: Result<ExtProfile, ExtensionError>,
    /// The first load; views wait for it before their first page.
    first: Shared<Task<()>>,
    /// The last of the first load and the changes after it: a new change
    /// starts when it is done, so each one plans from the report before it.
    tail: Shared<Task<()>>,
    report: Rc<RefCell<Option<ExtensionReport>>>,
}

impl Entry {
    fn views(&self) -> usize {
        Rc::strong_count(&self.live) - 1
    }
}

#[derive(Default)]
struct Registry {
    table: ProfileTable,
    entries: HashMap<String, Entry>,
    /// The extension folders each profile loads, by [`dir_key`] of its
    /// data folder (the host names a profile's folder the same way each
    /// time).
    wanted: HashMap<String, Vec<WantedExtension>>,
    /// The key of each started folder by [`dir_key`] of the path it was
    /// started with, so the extension calls find it without the disk.
    started: HashMap<String, String>,
}

impl Global for Registry {}

/// A view's claim on its profile's folder. Dropping it lets the folder go
/// once no other view holds it.
pub(crate) struct ProfileHold {
    key: String,
    _live: Rc<()>,
}

impl ProfileHold {
    /// The registry's name for the folder.
    pub(crate) fn key(&self) -> &str {
        &self.key
    }
}

/// The browser of `profile`'s data folder, started on first use. Creates the
/// folder first and fails at once if that is impossible (for example the path
/// is a file), and with [`ProfileError::LaunchMismatch`] if the folder is
/// already open with other arguments.
pub(crate) fn environment(profile: &Profile, cx: &mut App) -> Result<(EnvFuture, ProfileHold), ProfileError> {
    let launch = profile.launch()?;
    let dir = profile.data_dir.clone();
    let key = native::prepare_data_dir(&dir).map_err(|message| ProfileError::DataDir { dir: dir.clone(), message })?;
    let reg = cx.default_global::<Registry>();
    let claim = reg.table.claim(&key, profile)?;
    reg.started.insert(dir_key(&dir), key.clone());
    if claim == Claim::New || !reg.entries.contains_key(&key) {
        let fut = native::start_environment(&dir, &launch)
            .map(move |r| r.map_err(|message| ProfileError::Environment { dir, message }))
            .boxed_local()
            .shared();
        reg.entries.insert(key.clone(), Entry { env: fut, live: Rc::new(()), extensions: None });
    }
    let entry = &reg.entries[&key];
    Ok((entry.env.clone(), ProfileHold { key, _live: entry.live.clone() }))
}

/// A view gave up creating. When the folder's browser itself did not start
/// and no other view holds the folder, forget it so a later attempt starts
/// the browser again.
pub(crate) fn creation_failed(hold: ProfileHold, browser_failed: bool, cx: &mut App) {
    let key = hold.key.clone();
    drop(hold);
    let reg = cx.default_global::<Registry>();
    if browser_failed && reg.entries.get(&key).is_some_and(|e| e.views() == 0) {
        reg.entries.remove(&key);
        reg.table.release(&key);
    }
}

/// Check a profile against the open ones without starting anything.
pub fn check_profile(profile: &Profile, cx: &mut App) -> Result<(), ProfileError> {
    profile.launch()?;
    let key = native::lookup_key(&profile.data_dir);
    cx.default_global::<Registry>().table.check(&key, profile)
}

/// Forget a data folder so it can start again with other arguments. Refused
/// (returns false) while a view still uses the folder: close those first.
pub fn release_profile(dir: &Path, cx: &mut App) -> bool {
    let key = native::lookup_key(dir);
    let reg = cx.default_global::<Registry>();
    if reg.entries.get(&key).is_some_and(|e| e.views() > 0) {
        return false;
    }
    reg.entries.remove(&key);
    reg.table.release(&key);
    true
}

/// Whether a data folder has a started (or starting) browser.
pub fn is_profile_open(dir: &Path, cx: &mut App) -> bool {
    let key = native::lookup_key(dir);
    cx.default_global::<Registry>().table.is_open(&key)
}

/// How many views use a data folder now.
pub fn profile_views(dir: &Path, cx: &mut App) -> usize {
    let key = native::lookup_key(dir);
    cx.default_global::<Registry>().entries.get(&key).map_or(0, Entry::views)
}

// ------------------------------------------------------------------ extensions

/// What became of a change to a profile's extension folders.
pub enum ExtensionChange {
    /// The profile's browser has not started, or has not opened its first
    /// page: it loads the folders when it does.
    AtStart,
    /// The browser runs extensions: the change is being made now. The new
    /// report follows (`None` if the work was dropped). Pages already open
    /// show the change after a reload.
    Live(LocalBoxFuture<'static, Option<ExtensionReport>>),
    /// The browser started with extensions off: the folders load after the
    /// app (the profile's browser) restarts.
    AfterRestart,
}

impl Registry {
    /// The key of a folder started under this spelling (no disk access).
    fn started_key(&self, dir: &Path) -> Option<String> {
        self.started.get(&dir_key(dir)).cloned()
    }
}

/// Whether a data folder's browser runs extensions: `None` until it starts.
/// Cheap: it does not touch the disk.
pub fn profile_runs_extensions(dir: &Path, cx: &mut App) -> Option<bool> {
    let reg = cx.default_global::<Registry>();
    let key = reg.started_key(dir)?;
    reg.table.launch_of(&key).map(|launch| launch.extensions)
}

/// The last report of a profile's extensions: `None` before its first load
/// is done.
pub fn extension_report(dir: &Path, cx: &mut App) -> Option<ExtensionReport> {
    let reg = cx.default_global::<Registry>();
    let key = reg.started_key(dir)?;
    reg.entries.get(&key)?.extensions.as_ref()?.report.borrow().clone()
}

/// Sets the extension folders the profile of data folder `dir` loads, and
/// says when that happens. Only a profile whose browser runs extensions
/// ([`crate::Profile::extensions`]) loads any. Folders switched off stay
/// known to the profile (with their settings) but do not run; a folder that
/// is no longer listed is removed from the profile (never from the disk).
/// To unload everything and keep the list, pass every folder switched off.
pub fn set_profile_extensions(dir: &Path, wanted: Vec<WantedExtension>, cx: &mut App) -> ExtensionChange {
    let exec = cx.background_executor().clone();
    let reg = cx.default_global::<Registry>();
    reg.wanted.insert(dir_key(dir), wanted.clone());
    let Some(key) = reg.started_key(dir) else { return ExtensionChange::AtStart };
    let Some(launch) = reg.table.launch_of(&key) else { return ExtensionChange::AtStart };
    if !launch.extensions {
        return ExtensionChange::AfterRestart;
    }
    let Some(state) = reg.entries.get_mut(&key).and_then(|e| e.extensions.as_mut()) else {
        return ExtensionChange::AtStart;
    };
    let profile = match &state.profile {
        Ok(profile) => profile.clone(),
        // Nothing can load here; the first load's report already says why.
        Err(_) => return ExtensionChange::Live(futures::future::ready(state.report.borrow().clone()).boxed_local()),
    };
    let (tx, rx) = oneshot::channel();
    let before = state.tail.clone();
    let report = state.report.clone();
    let work = cx.foreground_executor().spawn(async move {
        before.await;
        let last = report.borrow().clone().unwrap_or_default();
        let next = ext_native::apply_live(exec, profile, wanted, last).await;
        *report.borrow_mut() = Some(next.clone());
        let _ = tx.send(next);
    });
    let tail = work.shared();
    if let Some(state) = cx.default_global::<Registry>().entries.get_mut(&key).and_then(|e| e.extensions.as_mut()) {
        state.tail = tail.clone();
    }
    // Driven whether or not the host waits for the report.
    cx.foreground_executor().spawn(tail).detach();
    ExtensionChange::Live(async move { rx.await.ok() }.boxed_local())
}

/// Called by a view of a profile that runs extensions once it has its
/// native page and before it opens its first address: starts the profile's
/// first load if no view has, and gives what to wait for. `key` is the
/// view's [`ProfileHold::key`], `dir` its profile's data folder.
pub(crate) fn extensions_ready(key: &str, dir: &PathBuf, web: &NativeWeb, cx: &mut App) -> Option<Shared<Task<()>>> {
    let exec = cx.background_executor().clone();
    let reg = cx.default_global::<Registry>();
    let wanted = reg.wanted.get(&dir_key(dir)).cloned().unwrap_or_default();
    let entry = reg.entries.get_mut(key)?;
    if let Some(state) = &entry.extensions {
        return Some(state.first.clone());
    }
    let profile = web.extension_profile();
    let report = Rc::new(RefCell::new(None));
    let (for_load, cell) = (profile.clone(), report.clone());
    let first = cx
        .foreground_executor()
        .spawn(async move {
            let done = ext_native::first_load(exec, for_load, wanted).await;
            *cell.borrow_mut() = Some(done);
        })
        .shared();
    // Driven whether or not a view still waits for it.
    cx.foreground_executor().spawn(first.clone()).detach();
    let entry = cx.default_global::<Registry>().entries.get_mut(key)?;
    entry.extensions = Some(ExtState { profile, first: first.clone(), tail: first.clone(), report });
    Some(first)
}
