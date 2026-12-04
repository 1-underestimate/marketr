//! The user's Postiz connection in the Windows Credential Manager: one
//! generic credential whose user name is the Postiz address and whose
//! secret is the API key. It is the only place either is kept: no file,
//! no saved layout, no log. The user can see and delete it in Windows'
//! own Credential Manager too.
//!
//! A test run (`--fresh`, or a layout file of its own) never reaches the
//! Credential Manager: it keeps the connection in memory until it quits,
//! so checking the app touches nothing of the user's.
//!
//! Every call may reach the operating system: call it off the UI thread.

use std::sync::Mutex;

use super::ApiKey;
use crate::branding::APP_NAME;

/// Longest key stored. A key is far shorter.
pub const MAX_KEY_CHARS: usize = 512;

/// Where this run keeps the connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Store {
    /// The Windows Credential Manager, under this name.
    System(String),
    /// This process's memory: a test run.
    Memory,
}

/// A test run's connection, until it quits.
static MEMORY: Mutex<Option<(String, ApiKey)>> = Mutex::new(None);

impl Store {
    pub fn for_run(test_run: bool) -> Store {
        if test_run { Store::Memory } else { Store::System(target()) }
    }

    /// The saved connection: the address and the key; `None` when none is
    /// saved.
    pub fn load(&self) -> Result<Option<(String, ApiKey)>, String> {
        match self {
            Store::System(target) => load(target),
            Store::Memory => Ok(MEMORY.lock().map_err(|_| "The key could not be read.".to_string())?.as_ref().and_then(
                |(address, key)| ApiKey::new(key.expose()).map(|key| (address.clone(), key)),
            )),
        }
    }

    /// Saves the connection, replacing a saved one.
    pub fn save(&self, address: &str, key: &ApiKey) -> Result<(), String> {
        check_key(key)?;
        match self {
            Store::System(target) => save(target, address, key),
            Store::Memory => {
                let copy = ApiKey::new(key.expose()).ok_or("The key is empty.")?;
                *MEMORY.lock().map_err(|_| "The key could not be saved.".to_string())? = Some((address.to_string(), copy));
                Ok(())
            }
        }
    }

    /// Deletes the saved connection; one that is not there is not an error.
    pub fn remove(&self) -> Result<(), String> {
        match self {
            Store::System(target) => remove(target),
            Store::Memory => {
                *MEMORY.lock().map_err(|_| "The key could not be removed.".to_string())? = None;
                Ok(())
            }
        }
    }
}

/// The credential's name.
pub fn target() -> String {
    format!("{APP_NAME} Postiz")
}

/// Whether `key` can be a key: printable ASCII without spaces, as API keys
/// are, so it cannot break the request it goes into.
pub fn check_key(key: &ApiKey) -> Result<(), String> {
    let text = key.expose();
    if text.chars().count() > MAX_KEY_CHARS {
        return Err("That is too long for a Postiz key.".to_string());
    }
    if !text.chars().all(|c| c.is_ascii_graphic()) {
        return Err("A Postiz key has no spaces or special characters. Copy it again from Postiz's settings.".to_string());
    }
    Ok(())
}

/// The saved connection: the address and the key; `None` when none is
/// saved.
#[cfg(windows)]
pub fn load(target: &str) -> Result<Option<(String, ApiKey)>, String> {
    use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
    use windows_sys::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW};

    let name = wide(target);
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `name` is NUL-terminated and outlives the call; `found` is
    // written by the call and freed below with `CredFree`.
    let ok = unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) };
    if ok == 0 {
        // SAFETY: reads the calling thread's last error.
        let error = unsafe { GetLastError() };
        return if error == ERROR_NOT_FOUND {
            Ok(None)
        } else {
            Err(format!("Windows could not read the saved key (error {error})."))
        };
    }
    // SAFETY: on success `found` points to a credential Windows allocated;
    // its blob holds `CredentialBlobSize` bytes and its user name is
    // NUL-terminated or null. Both are copied before it is freed.
    let (address, key) = unsafe {
        let credential = &*found;
        let blob = if credential.CredentialBlob.is_null() {
            Vec::new()
        } else {
            std::slice::from_raw_parts(credential.CredentialBlob, credential.CredentialBlobSize as usize).to_vec()
        };
        let address = from_wide(credential.UserName);
        CredFree(found as *const _);
        (address, blob)
    };
    let mut blob = key;
    let key = String::from_utf8(blob.clone()).ok().and_then(ApiKey::new);
    blob.fill(0);
    Ok(key.map(|key| (address, key)))
}

/// Saves the connection, replacing a saved one.
#[cfg(windows)]
pub fn save(target: &str, address: &str, key: &ApiKey) -> Result<(), String> {
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredWriteW,
    };

    check_key(key)?;
    let mut name = wide(target);
    let mut user = wide(address);
    let mut blob = key.expose().as_bytes().to_vec();
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: name.as_mut_ptr(),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: user.as_mut_ptr(),
        ..Default::default()
    };
    // SAFETY: every pointer in `credential` points into a buffer above
    // that outlives the call; Windows copies what it keeps.
    let ok = unsafe { CredWriteW(&credential, 0) };
    blob.fill(0);
    if ok == 0 {
        // SAFETY: reads the calling thread's last error.
        let error = unsafe { GetLastError() };
        return Err(format!("Windows could not save the key (error {error})."));
    }
    Ok(())
}

/// Deletes the saved connection. One that is not there is not an error.
#[cfg(windows)]
pub fn remove(target: &str) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
    use windows_sys::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CredDeleteW};

    let name = wide(target);
    // SAFETY: `name` is NUL-terminated and outlives the call.
    let ok = unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) };
    if ok == 0 {
        // SAFETY: reads the calling thread's last error.
        let error = unsafe { GetLastError() };
        if error != ERROR_NOT_FOUND {
            return Err(format!("Windows could not remove the key (error {error})."));
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn load(_target: &str) -> Result<Option<(String, ApiKey)>, String> {
    Err(super::ApiError::NotAvailable.to_string())
}

#[cfg(not(windows))]
pub fn save(_target: &str, _address: &str, _key: &ApiKey) -> Result<(), String> {
    Err(super::ApiError::NotAvailable.to_string())
}

#[cfg(not(windows))]
pub fn remove(_target: &str) -> Result<(), String> {
    Err(super::ApiError::NotAvailable.to_string())
}

/// `text` as a NUL-terminated UTF-16 string.
#[cfg(windows)]
pub(super) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A NUL-terminated UTF-16 string as text; empty for null.
///
/// # Safety
/// `text` is null or points to a NUL-terminated UTF-16 string.
#[cfg(windows)]
unsafe fn from_wide(text: *const u16) -> String {
    if text.is_null() {
        return String::new();
    }
    let mut len = 0;
    // SAFETY: the caller promises a NUL within the string.
    while unsafe { *text.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: `len` units were just read.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, len) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_run_keeps_the_key_in_memory_only() {
        assert_eq!(Store::for_run(false), Store::System(target()));
        assert!(target().starts_with(APP_NAME));
        let store = Store::for_run(true);
        assert_eq!(store, Store::Memory);
        store.remove().unwrap();
        assert!(store.load().unwrap().is_none());
        store.save("http://127.0.0.1:5000/api/public/v1", &ApiKey::new("k-1").unwrap()).unwrap();
        let (address, key) = store.load().unwrap().unwrap();
        assert_eq!((address.as_str(), key.expose()), ("http://127.0.0.1:5000/api/public/v1", "k-1"));
        assert!(store.save("x", &ApiKey::new("has space").unwrap()).is_err());
        store.remove().unwrap();
        assert!(store.load().unwrap().is_none());
    }

    #[test]
    fn only_a_plain_key_is_accepted() {
        assert!(check_key(&ApiKey::new("abc123-DEF_456").unwrap()).is_ok());
        assert!(check_key(&ApiKey::new("two words").unwrap()).is_err());
        assert!(check_key(&ApiKey::new("line\r\nX-Injected: 1").unwrap()).is_err());
        assert!(check_key(&ApiKey::new("ключ").unwrap()).is_err());
        assert!(check_key(&ApiKey::new("k".repeat(MAX_KEY_CHARS + 1)).unwrap()).is_err());
        // Spaces around a pasted key are dropped; an empty key is none.
        assert_eq!(ApiKey::new("  abc \n").unwrap().expose(), "abc");
        assert!(ApiKey::new("   ").is_none());
    }

    /// Saves, reads and removes a credential of the test's own name in the
    /// user's Credential Manager, and leaves nothing behind. It reaches the
    /// system's store, so it runs only when asked for:
    /// `cargo test -p app -- --ignored credential_manager`.
    #[cfg(windows)]
    #[test]
    #[ignore = "reaches the Windows Credential Manager"]
    fn the_connection_round_trips_through_the_credential_manager() {
        let target = format!("{} unit test {}", target(), std::process::id());
        let _ = remove(&target);
        assert!(load(&target).unwrap().is_none());
        let key = ApiKey::new("test-key-0123456789").unwrap();
        save(&target, "https://api.postiz.com/public/v1", &key).unwrap();
        let (address, loaded) = load(&target).unwrap().unwrap();
        assert_eq!(address, "https://api.postiz.com/public/v1");
        assert_eq!(loaded.expose(), "test-key-0123456789");
        // Saving again replaces it.
        save(&target, "http://localhost:5000/api/public/v1", &ApiKey::new("other").unwrap()).unwrap();
        let (address, loaded) = load(&target).unwrap().unwrap();
        assert_eq!((address.as_str(), loaded.expose()), ("http://localhost:5000/api/public/v1", "other"));
        remove(&target).unwrap();
        assert!(load(&target).unwrap().is_none());
        // Removing what is not there is fine.
        remove(&target).unwrap();
    }
}
