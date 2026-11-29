//! The app-wide list of open profiles (a GPUI global): one browser start per
//! data folder, shared by every view of that profile, and the typed refusal
//! when a folder is asked for with other launch arguments.
//!
//! A folder is named by its file identity (volume and file index), so every
//! spelling of one folder (`\\?\C:\...`, a trailing dot, another case) is the
//! same folder. Each view that uses a folder holds a [`ProfileHold`]; a folder
//! is only forgotten when no view holds it.

use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use futures::FutureExt as _;
use futures::future::{LocalBoxFuture, Shared};
use gpui_kit::{App, Global};

use crate::native::{self, Env};
use crate::profile::{Claim, Profile, ProfileError, ProfileTable};

pub(crate) type EnvFuture = Shared<LocalBoxFuture<'static, Result<Env, ProfileError>>>;

struct Entry {
    env: EnvFuture,
    /// One clone per view that uses the folder, plus this one.
    live: Rc<()>,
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
}

impl Global for Registry {}

/// A view's claim on its profile's folder. Dropping it lets the folder go
/// once no other view holds it.
pub(crate) struct ProfileHold {
    key: String,
    _live: Rc<()>,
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
    if claim == Claim::New || !reg.entries.contains_key(&key) {
        let fut = native::start_environment(&dir, &launch)
            .map(move |r| r.map_err(|message| ProfileError::Environment { dir, message }))
            .boxed_local()
            .shared();
        reg.entries.insert(key.clone(), Entry { env: fut, live: Rc::new(()) });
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
