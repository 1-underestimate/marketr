//! WebView2 calls that wry does not wrap: snapshot, suspend, web-message switch, key hook.
//! Completion callbacks run on the UI thread outside GPUI; results land in a shared slot
//! that the scenario polls.

use std::sync::{Arc, Mutex};

use webview2_com::{
    AcceleratorKeyPressedEventHandler, CapturePreviewCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, COREWEBVIEW2_KEY_EVENT_KIND, ICoreWebView2_3,
    },
    TrySuspendCompletedHandler,
};
use windows::Win32::{Foundation::HGLOBAL, System::Com::StructuredStorage::CreateStreamOnHGlobal};
use windows_core::Interface as _;
use wry::WebViewExtWindows as _;

use crate::{slog, win};

pub type Slot<T> = Arc<Mutex<Option<T>>>;

pub fn slot<T>() -> Slot<T> {
    Arc::new(Mutex::new(None))
}

/// Snapshot the page as PNG bytes with ICoreWebView2::CapturePreview.
pub fn capture_preview(wv: &wry::WebView) -> Slot<Result<Vec<u8>, String>> {
    let out = slot();
    let s = out.clone();
    let core = wv.webview();
    let started = unsafe {
        (|| -> windows::core::Result<()> {
            let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
            let st = stream.clone();
            let handler = CapturePreviewCompletedHandler::create(Box::new(move |r| {
                let bytes = r.map_err(|e| e.to_string()).and_then(|_| win::read_stream(&st));
                *s.lock().unwrap() = Some(bytes);
                Ok(())
            }));
            core.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &handler)
        })()
    };
    if let Err(e) = started {
        *out.lock().unwrap() = Some(Err(e.to_string()));
    }
    out
}

/// ICoreWebView2_3::TrySuspend. The view must be hidden (IsVisible = false) first.
pub fn try_suspend(wv: &wry::WebView) -> Slot<Result<bool, String>> {
    let out = slot();
    let s = out.clone();
    let res = unsafe {
        wv.webview().cast::<ICoreWebView2_3>().and_then(|core3| {
            let handler = TrySuspendCompletedHandler::create(Box::new(move |r, ok| {
                *s.lock().unwrap() = Some(r.map(|_| ok).map_err(|e| e.to_string()));
                Ok(())
            }));
            core3.TrySuspend(&handler)
        })
    };
    if let Err(e) = res {
        *out.lock().unwrap() = Some(Err(e.to_string()));
    }
    out
}

pub fn resume(wv: &wry::WebView) -> String {
    unsafe {
        match wv.webview().cast::<ICoreWebView2_3>().and_then(|c| c.Resume()) {
            Ok(()) => "ok".into(),
            Err(e) => e.to_string(),
        }
    }
}

pub fn is_suspended(wv: &wry::WebView) -> String {
    unsafe {
        let mut b = windows_core::BOOL::default();
        match wv.webview().cast::<ICoreWebView2_3>().and_then(|c| c.IsSuspended(&mut b)) {
            Ok(()) => b.as_bool().to_string(),
            Err(e) => e.to_string(),
        }
    }
}

/// Turn off `window.chrome.webview` messaging for this page (hardening for remote pages).
pub fn disable_web_messages(wv: &wry::WebView) -> String {
    unsafe {
        match wv.webview().Settings().and_then(|s| s.SetIsWebMessageEnabled(false)) {
            Ok(()) => "ok".into(),
            Err(e) => e.to_string(),
        }
    }
}

/// Log every key WebView2 offers to the host while the page has focus (AcceleratorKeyPressed).
/// It fires for keys with Ctrl/Alt and function keys; the host may mark them Handled.
pub fn watch_accelerators(wv: &wry::WebView, name: String) -> String {
    let controller = wv.controller();
    let mut token = 0i64;
    let res = unsafe {
        controller.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                    let mut vk = 0u32;
                    args.KeyEventKind(&mut kind)?;
                    args.VirtualKey(&mut vk)?;
                    slog!("accelerator pane={name} kind={} vk=0x{vk:02x}", kind.0);
                }
                Ok(())
            })),
            &mut token,
        )
    };
    match res {
        Ok(()) => format!("registered token={token}"),
        Err(e) => e.to_string(),
    }
}
