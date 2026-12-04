//! The WebView2 side of the user's extensions (Windows): adding a folder to
//! a profile, listing, switching and removing what it holds, and the two
//! passes the registry runs (the first load before a profile's first page,
//! and a later change). The rules are in [`crate::extension`].
//!
//! Every call is WebView2's asynchronous one; its completion handler sends
//! the answer through a channel, errors included, and a call that does not
//! answer within [`CALL_LIMIT`] is reported as [`ExtensionError::NoAnswer`].

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures::channel::oneshot;
use futures::future::{Either, select};
use gpui_kit::BackgroundExecutor;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler,
    ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler, take_pwstr,
};
use windows::core::{HSTRING, Interface as _, PWSTR};

use crate::extension::{
    ExtensionError, ExtensionInfo, ExtensionReport, LoadedExtension, WantedExtension, error_of_hresult, is_builtin,
    plan_live, read_manifest, unclaimed_running,
};
use crate::profile::dir_key;

/// A profile's extension calls.
pub(crate) type ExtProfile = ICoreWebView2Profile7;
type Ext = ICoreWebView2BrowserExtension;

/// The longest one WebView2 extension call may take.
const CALL_LIMIT: Duration = Duration::from_secs(20);

/// The extension calls of `core`'s profile; a runtime without them (older
/// than about 118) has no extension support at all.
pub(crate) fn profile_of(core: &ICoreWebView2) -> Result<ExtProfile, ExtensionError> {
    // SAFETY: COM casts and a getter on a live view, on the UI thread.
    unsafe { core.cast::<ICoreWebView2_13>().and_then(|c| c.Profile()).and_then(|p| p.cast::<ICoreWebView2Profile7>()) }
        .map_err(|_| ExtensionError::NoExtensionSupport)
}

fn platform(e: &windows::core::Error, folder: Option<&Path>) -> ExtensionError {
    error_of_hresult(e.code().0 as u32, &e.message(), folder)
}

/// Waits for `fut`, at most [`CALL_LIMIT`].
async fn bounded<T>(exec: &BackgroundExecutor, fut: impl Future<Output = Result<T, ExtensionError>>) -> Result<T, ExtensionError> {
    let timer = exec.timer(CALL_LIMIT);
    match select(Box::pin(fut), timer).await {
        Either::Left((result, _)) => result,
        Either::Right(_) => Err(ExtensionError::NoAnswer),
    }
}

fn info_of(ext: &Ext) -> Result<ExtensionInfo, ExtensionError> {
    // SAFETY: getters on a live extension object; strings freed by take_pwstr.
    unsafe {
        let (mut id, mut name) = (PWSTR::null(), PWSTR::null());
        let mut enabled = windows::core::BOOL::default();
        ext.Id(&mut id).map_err(|e| platform(&e, None))?;
        let id = take_pwstr(id);
        ext.Name(&mut name).map_err(|e| platform(&e, None))?;
        ext.IsEnabled(&mut enabled).map_err(|e| platform(&e, None))?;
        Ok(ExtensionInfo { id, name: crate::extension::shown(&take_pwstr(name)), enabled: enabled.as_bool() })
    }
}

/// AddBrowserExtension: the profile remembers the folder and reads the
/// files from there. Adding a folder it already holds loads it again.
fn add(profile: &ExtProfile, folder: &Path) -> impl Future<Output = Result<(ExtensionInfo, Ext), ExtensionError>> + use<> {
    let (tx, rx) = oneshot::channel::<Result<(ExtensionInfo, Ext), ExtensionError>>();
    let for_handler = folder.to_path_buf();
    let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |result, ext| {
        let out = match result {
            Err(e) => Err(platform(&e, Some(&for_handler))),
            Ok(()) => ext.ok_or(ExtensionError::NoAnswer).and_then(|ext| Ok((info_of(&ext)?, ext))),
        };
        let _ = tx.send(out);
        Ok(())
    }));
    let path = HSTRING::from(folder.as_os_str());
    // SAFETY: the arguments outlive the call; the handler is reference counted.
    let started = unsafe { profile.AddBrowserExtension(&path, &handler) };
    let folder = folder.to_path_buf();
    async move {
        started.map_err(|e| platform(&e, Some(&folder)))?;
        rx.await.map_err(|_| ExtensionError::NoAnswer)?
    }
}

/// GetBrowserExtensions, with each extension's object.
fn installed(profile: &ExtProfile) -> impl Future<Output = Result<Vec<(ExtensionInfo, Ext)>, ExtensionError>> + use<> {
    let (tx, rx) = oneshot::channel::<Result<Vec<(ExtensionInfo, Ext)>, ExtensionError>>();
    let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |result, list| {
        let out = result.map_err(|e| platform(&e, None)).and_then(|()| match list {
            // SAFETY: getters on the list WebView2 handed to this handler.
            Some(list) => unsafe {
                let mut count = 0u32;
                list.Count(&mut count).map_err(|e| platform(&e, None))?;
                (0..count)
                    .map(|i| {
                        let ext = list.GetValueAtIndex(i).map_err(|e| platform(&e, None))?;
                        Ok((info_of(&ext)?, ext))
                    })
                    .collect()
            },
            None => Ok(Vec::new()),
        });
        let _ = tx.send(out);
        Ok(())
    }));
    // SAFETY: the handler is reference counted.
    let started = unsafe { profile.GetBrowserExtensions(&handler) };
    async move {
        started.map_err(|e| platform(&e, None))?;
        rx.await.map_err(|_| ExtensionError::NoAnswer)?
    }
}

fn enable(ext: &Ext, on: bool) -> impl Future<Output = Result<(), ExtensionError>> + use<> {
    let (tx, rx) = oneshot::channel();
    let handler = BrowserExtensionEnableCompletedHandler::create(Box::new(move |r| {
        let _ = tx.send(r.map_err(|e| platform(&e, None)));
        Ok(())
    }));
    // SAFETY: the handler is reference counted.
    let started = unsafe { ext.Enable(on, &handler) };
    async move {
        started.map_err(|e| platform(&e, None))?;
        rx.await.map_err(|_| ExtensionError::NoAnswer)?
    }
}

fn remove(ext: &Ext) -> impl Future<Output = Result<(), ExtensionError>> + use<> {
    let (tx, rx) = oneshot::channel();
    let handler = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |r| {
        let _ = tx.send(r.map_err(|e| platform(&e, None)));
        Ok(())
    }));
    // SAFETY: the handler is reference counted.
    let started = unsafe { ext.Remove(&handler) };
    async move {
        started.map_err(|e| platform(&e, None))?;
        rx.await.map_err(|_| ExtensionError::NoAnswer)?
    }
}

/// Checks folders off the UI thread: the manifest, and that the runtime is
/// new enough for it.
pub(crate) async fn check_folders(exec: &BackgroundExecutor, folders: Vec<PathBuf>) -> HashMap<String, Result<(), ExtensionError>> {
    exec.spawn(async move {
        let runtime = crate::runtime_version().ok();
        folders
            .into_iter()
            .map(|f| {
                let checked = read_manifest(&f).and_then(|m| m.check_runtime(runtime.as_deref()));
                (dir_key(&f), checked)
            })
            .collect()
    })
    .await
}

/// Adds a checked folder; its id. The answer's "enabled" is not trusted:
/// adding a folder the profile holds switched off loads it again but leaves
/// it off while the answer says on (seen in WebView2 158), so [`settle`]
/// reads the state back.
async fn add_one(
    exec: &BackgroundExecutor,
    profile: &ExtProfile,
    folder: &Path,
    check: Result<(), ExtensionError>,
) -> Result<String, ExtensionError> {
    check?;
    let (info, _) = bounded(exec, add(profile, folder)).await?;
    Ok(info.id)
}

/// Switches each `(id, on)` as wanted from what the profile says now,
/// switches off (with `others_off`) every other installed extension that
/// runs (so only the user's current list runs; the runtime's own are left
/// alone), and gives what the profile then says of each wanted id: its
/// info when it is as wanted, else why not.
async fn settle(
    exec: &BackgroundExecutor,
    profile: &ExtProfile,
    wanted: &[(String, bool)],
    others_off: bool,
) -> HashMap<String, Result<ExtensionInfo, ExtensionError>> {
    let mut out = HashMap::new();
    let list = match bounded(exec, installed(profile)).await {
        Ok(list) => list,
        Err(e) => {
            for (id, _) in wanted {
                out.insert(id.clone(), Err(e.clone()));
            }
            return out;
        }
    };
    let mut failed: HashMap<String, ExtensionError> = HashMap::new();
    for (id, on) in wanted {
        if let Some((info, ext)) = list.iter().find(|(i, _)| &i.id == id)
            && info.enabled != *on
            && let Err(e) = bounded(exec, enable(ext, *on)).await
        {
            failed.insert(id.clone(), e);
        }
    }
    if others_off {
        let infos: Vec<ExtensionInfo> = list.iter().map(|(i, _)| i.clone()).collect();
        let claimed: HashSet<String> = wanted.iter().map(|(id, _)| id.clone()).collect();
        for id in unclaimed_running(&infos, &claimed) {
            if let Some((_, ext)) = list.iter().find(|(i, _)| i.id == id) {
                let _ = bounded(exec, enable(ext, false)).await;
            }
        }
    }
    let after = bounded(exec, installed(profile)).await;
    for (id, on) in wanted {
        let result = match (&after, failed.remove(id)) {
            (_, Some(e)) => Err(e),
            (Err(e), None) => Err(e.clone()),
            (Ok(after), None) => match after.iter().find(|(i, _)| &i.id == id) {
                Some((info, _)) if info.enabled == *on => Ok(info.clone()),
                Some(_) => Err(ExtensionError::NotSwitched(*on)),
                None => Err(ExtensionError::NoAnswer),
            },
        };
        out.insert(id.clone(), result);
    }
    out
}

/// The first load of a profile, before its first page: every wanted folder
/// that is switched on and passes its check is added again (so its id is
/// known and its files are read fresh) and switched on; whatever else is
/// installed is switched off. A folder switched off is not added at all, so
/// nothing of it runs; one the profile held before keeps its settings there,
/// and a later change adds it when it is switched on ([`plan_live`]).
pub(crate) async fn first_load(
    exec: BackgroundExecutor,
    profile: Result<ExtProfile, ExtensionError>,
    wanted: Vec<WantedExtension>,
) -> ExtensionReport {
    let wanted: Vec<WantedExtension> = wanted.into_iter().filter(|w| w.enabled).collect();
    let checks = check_folders(&exec, wanted.iter().map(|w| w.folder.clone()).collect()).await;
    let profile = match profile {
        Ok(p) => p,
        Err(e) => {
            return ExtensionReport {
                folders: wanted
                    .into_iter()
                    .map(|w| LoadedExtension { result: Err(e.clone()), folder: w.folder })
                    .collect(),
                error: Some(e),
            };
        }
    };
    let mut added = Vec::new();
    for want in wanted {
        let check = checks.get(&dir_key(&want.folder)).cloned().unwrap_or(Err(ExtensionError::NoAnswer));
        let id = add_one(&exec, &profile, &want.folder, check).await;
        added.push((want, id));
    }
    let targets: Vec<(String, bool)> =
        added.iter().filter_map(|(w, id)| id.as_ref().ok().map(|id| (id.clone(), w.enabled))).collect();
    let mut settled = settle(&exec, &profile, &targets, true).await;
    let folders = added
        .into_iter()
        .map(|(want, id)| {
            let result = id.and_then(|id| settled.remove(&id).unwrap_or(Err(ExtensionError::NoAnswer)));
            LoadedExtension { folder: want.folder, result }
        })
        .collect();
    ExtensionReport { folders, error: None }
}

/// A change while the browser runs extensions, from the last report: new
/// folders are added, loaded ones switched or removed (see
/// [`plan_live`]). Returns the new report, as the profile then says.
pub(crate) async fn apply_live(
    exec: BackgroundExecutor,
    profile: ExtProfile,
    wanted: Vec<WantedExtension>,
    before: ExtensionReport,
) -> ExtensionReport {
    let plan = plan_live(&wanted, &before);
    // Removed first: a folder taken off the list no longer runs.
    if !plan.remove.is_empty()
        && let Ok(list) = bounded(&exec, installed(&profile)).await
    {
        for (_, id) in &plan.remove {
            let Some((_, ext)) = list.iter().find(|(i, _)| &i.id == id).filter(|_| !is_builtin(id)) else { continue };
            if bounded(&exec, remove(ext)).await.is_err() {
                // Not removed: at least it no longer runs.
                let _ = bounded(&exec, enable(ext, false)).await;
            }
        }
    }
    let checks = check_folders(&exec, plan.add.clone()).await;
    // Folder key to its id, or why it has none.
    let mut ids: HashMap<String, Result<String, ExtensionError>> = HashMap::new();
    let mut targets: Vec<(String, bool)> = Vec::new();
    for folder in &plan.add {
        let key = dir_key(folder);
        let check = checks.get(&key).cloned().unwrap_or(Err(ExtensionError::NoAnswer));
        let id = add_one(&exec, &profile, folder, check).await;
        if let Ok(id) = &id {
            targets.push((id.clone(), true));
        }
        ids.insert(key, id);
    }
    for (folder, id, on) in &plan.switch {
        targets.push((id.clone(), *on));
        ids.insert(dir_key(folder), Ok(id.clone()));
    }
    let mut settled = settle(&exec, &profile, &targets, false).await;
    let kept: HashSet<String> = plan.keep.iter().map(|f| dir_key(f)).collect();
    let folders = wanted
        .iter()
        .filter_map(|w| {
            let key = dir_key(&w.folder);
            let result = match ids.remove(&key) {
                Some(id) => id.and_then(|id| settled.remove(&id).unwrap_or(Err(ExtensionError::NoAnswer))),
                None if kept.contains(&key) => before.of(&w.folder)?.clone(),
                None => return None,
            };
            Some(LoadedExtension { folder: w.folder.clone(), result })
        })
        .collect();
    ExtensionReport { folders, error: None }
}
