//! Profiles: a name plus a data directory the host chooses. One profile is one
//! WebView2 user data folder, so it has its own cookies and storage and its own
//! browser process group.
//!
//! WebView2 fixes the launch arguments (proxy, language, whether extensions
//! run) when the folder's browser process starts. Opening the same folder again with different
//! arguments hangs creation in lb-wry, so [`ProfileTable`] refuses it with a
//! typed error before anything is created.

use std::collections::HashMap;
use std::fmt;
use std::path::{Component, Path, PathBuf, Prefix};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProxyKind {
    Http,
    Socks5,
}

/// A fixed proxy for every page of one profile.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Proxy {
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
}

impl Proxy {
    /// Reject anything that is not a plain host name or IP literal; the value
    /// ends up on the browser's command line.
    pub fn validate(&self) -> Result<(), ProfileError> {
        let host = self.host.trim();
        let bracketed_v6 = host.starts_with('[')
            && host.ends_with(']')
            && host[1..host.len() - 1].parse::<std::net::Ipv6Addr>().is_ok();
        let plain = !host.is_empty()
            && host.len() <= 253
            && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
            && !host.starts_with(['-', '.']);
        if (plain || bracketed_v6) && self.port != 0 {
            Ok(())
        } else {
            Err(ProfileError::BadProxy(format!("{}:{}", self.host, self.port)))
        }
    }

    fn argument(&self) -> String {
        let scheme = match self.kind {
            ProxyKind::Http => "http",
            ProxyKind::Socks5 => "socks5",
        };
        format!("--proxy-server={scheme}://{}:{}", self.host.trim(), self.port)
    }
}

/// One browsing identity. The host decides the name and the folder; this
/// crate never picks an app-data location.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub data_dir: PathBuf,
    #[serde(default)]
    pub proxy: Option<Proxy>,
    /// Browser UI language and Accept-Language, for example "ja-JP".
    /// `None` uses the system language.
    #[serde(default)]
    pub language: Option<String>,
    /// Run browser extensions (add-ons) in this profile. Off by default. An
    /// extension can read and change every page of the profile, so a view
    /// locked to a local folder never uses such a profile
    /// ([`check_locked_profile`]).
    #[serde(default)]
    pub extensions: bool,
}

impl Profile {
    pub fn new(name: impl Into<String>, data_dir: impl Into<PathBuf>) -> Self {
        Self { name: name.into(), data_dir: data_dir.into(), proxy: None, language: None, extensions: false }
    }

    pub fn with_proxy(mut self, proxy: Proxy) -> Self {
        self.proxy = Some(proxy);
        self
    }

    pub fn with_language(mut self, language: impl Into<String>) -> Self {
        self.language = Some(language.into());
        self
    }

    pub fn with_extensions(mut self, on: bool) -> Self {
        self.extensions = on;
        self
    }

    /// What WebView2 fixes at first creation for this folder.
    pub fn launch(&self) -> Result<Launch, ProfileError> {
        if !self.data_dir.is_absolute() {
            return Err(ProfileError::RelativeDataDir(self.data_dir.clone()));
        }
        if let Some(p) = &self.proxy {
            p.validate()?;
        }
        if let Some(lang) = &self.language
            && (lang.is_empty() || lang.len() > 35 || !lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        {
            return Err(ProfileError::BadLanguage(lang.clone()));
        }
        Ok(Launch { proxy: self.proxy.clone(), language: self.language.clone(), extensions: self.extensions })
    }
}

/// The launch arguments of one data folder.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Launch {
    pub proxy: Option<Proxy>,
    pub language: Option<String>,
    /// WebView2's AreBrowserExtensionsEnabled for the folder's browser.
    pub extensions: bool,
}

impl Launch {
    /// Extra browser arguments. The mini menu on text selection and the PDF
    /// pop-up UI are off; nothing else changes Chromium's defaults.
    pub fn browser_arguments(&self) -> String {
        let mut args = String::from("--disable-features=msWebOOUI,msPdfOOUI");
        if let Some(p) = &self.proxy {
            args.push(' ');
            args.push_str(&p.argument());
        }
        args
    }
}

impl fmt::Display for Launch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let proxy = match &self.proxy {
            Some(p) => format!("{:?} {}:{}", p.kind, p.host, p.port),
            None => "none".into(),
        };
        write!(
            f,
            "proxy {proxy}, language {}, extensions {}",
            self.language.as_deref().unwrap_or("system"),
            if self.extensions { "on" } else { "off" }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProfileError {
    #[error("the data folder {0} is not an absolute path")]
    RelativeDataDir(PathBuf),
    #[error("invalid proxy {0}")]
    BadProxy(String),
    #[error("invalid language tag {0:?}")]
    BadLanguage(String),
    #[error(
        "the data folder {dir} is already open as profile {open_as:?} with {existing}; \
         it cannot be opened again with {requested}. Close every view of it first."
    )]
    LaunchMismatch { dir: PathBuf, open_as: String, existing: String, requested: String },
    #[error("the browser could not start for {dir}: {message}")]
    Environment { dir: PathBuf, message: String },
    /// The data folder could not be created, or the path is not a folder.
    #[error("the data folder {dir} cannot be used: {message}")]
    DataDir { dir: PathBuf, message: String },
    /// A view locked to a local folder was asked for on a profile with
    /// extensions: a content script could read the folder's files from the
    /// view's own origin and hand them to its background worker, which has
    /// network. Use a separate profile without extensions for media views.
    #[error(
        "profile {profile:?} runs extensions, so it cannot show a local folder; \
         use a separate profile without extensions for media views"
    )]
    ExtensionsInLockedView { profile: String },
}

/// The rule for views locked to a local folder: their profile never runs
/// extensions. Checked before anything is created.
pub fn check_locked_profile(profile: &Profile, locked: bool) -> Result<(), ProfileError> {
    if locked && profile.extensions {
        return Err(ProfileError::ExtensionsInLockedView { profile: profile.name.clone() });
    }
    Ok(())
}

/// A comparable form of a data folder path without touching the disk:
/// `.`/`..` resolved, separators unified, verbatim (`\\?\`) and UNC prefixes
/// reduced to one spelling, and on Windows trailing dots and spaces dropped
/// from each part and case folded (Win32 does both when it opens a path).
/// The registry prefers the folder's file identity and uses this only for
/// folders that do not exist.
pub fn dir_key(dir: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut prefix = String::new();
    for c in dir.components() {
        match c {
            Component::Prefix(p) => {
                prefix = match p.kind() {
                    Prefix::Disk(d) | Prefix::VerbatimDisk(d) => format!("{}:", char::from(d)),
                    Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
                        format!("\\\\{}\\{}", server.to_string_lossy(), share.to_string_lossy())
                    }
                    _ => p.as_os_str().to_string_lossy().replace('/', "\\"),
                }
            }
            Component::RootDir => {}
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop();
            }
            Component::Normal(s) => {
                let part = s.to_string_lossy();
                let part = if cfg!(windows) { part.trim_end_matches([' ', '.']).to_string() } else { part.to_string() };
                if !part.is_empty() {
                    parts.push(part);
                }
            }
        }
    }
    let joined = format!("{prefix}\\{}", parts.join("\\"));
    if cfg!(windows) { joined.to_lowercase() } else { joined }
}

/// What [`ProfileTable::claim`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Claim {
    /// First use of this folder: start its browser.
    New,
    /// Already open with the same arguments: reuse its browser.
    Shared,
}

/// The rule "one data folder, one set of launch arguments", without any
/// WebView2 in it. The caller names each folder by a key (see [`dir_key`]);
/// the native registry uses the folder's file identity.
#[derive(Default, Debug)]
pub struct ProfileTable {
    open: HashMap<String, (String, Launch)>,
}

impl ProfileTable {
    pub fn claim(&mut self, key: &str, profile: &Profile) -> Result<Claim, ProfileError> {
        let launch = profile.launch()?;
        match self.open.get(key) {
            None => {
                self.open.insert(key.to_string(), (profile.name.clone(), launch));
                Ok(Claim::New)
            }
            Some((_, existing)) if *existing == launch => Ok(Claim::Shared),
            Some((name, existing)) => Err(ProfileError::LaunchMismatch {
                dir: profile.data_dir.clone(),
                open_as: name.clone(),
                existing: existing.to_string(),
                requested: launch.to_string(),
            }),
        }
    }

    /// Would [`Self::claim`] succeed? Changes nothing.
    pub fn check(&self, key: &str, profile: &Profile) -> Result<(), ProfileError> {
        let launch = profile.launch()?;
        match self.open.get(key) {
            Some((name, existing)) if *existing != launch => Err(ProfileError::LaunchMismatch {
                dir: profile.data_dir.clone(),
                open_as: name.clone(),
                existing: existing.to_string(),
                requested: launch.to_string(),
            }),
            _ => Ok(()),
        }
    }

    /// Forget a folder (after its browser failed to start, or every view of it
    /// closed and the host wants different arguments).
    pub fn release(&mut self, key: &str) {
        self.open.remove(key);
    }

    pub fn is_open(&self, key: &str) -> bool {
        self.open.contains_key(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(s: &str) -> PathBuf {
        if cfg!(windows) { PathBuf::from(format!("C:\\data\\{s}")) } else { PathBuf::from(format!("/data/{s}")) }
    }

    fn proxy(port: u16) -> Proxy {
        Proxy { kind: ProxyKind::Http, host: "127.0.0.1".into(), port }
    }

    /// Claim through the lexical key, as the registry does for folders that
    /// do not exist.
    fn claim(t: &mut ProfileTable, p: &Profile) -> Result<Claim, ProfileError> {
        t.claim(&dir_key(&p.data_dir), p)
    }

    #[test]
    fn same_folder_same_arguments_is_shared() {
        let mut t = ProfileTable::default();
        let a = Profile::new("A", dir("a"));
        assert_eq!(claim(&mut t, &a).unwrap(), Claim::New);
        assert_eq!(claim(&mut t, &a).unwrap(), Claim::Shared);
        assert_eq!(claim(&mut t, &Profile::new("B", dir("b"))).unwrap(), Claim::New);
    }

    #[test]
    fn same_folder_other_arguments_is_refused() {
        let mut t = ProfileTable::default();
        claim(&mut t, &Profile::new("A", dir("a"))).unwrap();
        let clash = Profile::new("A2", dir("a")).with_proxy(proxy(8080));
        assert!(matches!(t.check(&dir_key(&dir("a")), &clash), Err(ProfileError::LaunchMismatch { .. })));
        match claim(&mut t, &clash) {
            Err(ProfileError::LaunchMismatch { open_as, .. }) => assert_eq!(open_as, "A"),
            other => panic!("expected a mismatch, got {other:?}"),
        }
        let lang = Profile::new("A3", dir("a")).with_language("ja-JP");
        assert!(matches!(claim(&mut t, &lang), Err(ProfileError::LaunchMismatch { .. })));
        // Extensions on and off are different launches of a folder too.
        let ext = Profile::new("A4", dir("a")).with_extensions(true);
        match claim(&mut t, &ext) {
            Err(ProfileError::LaunchMismatch { existing, requested, .. }) => {
                assert!(existing.ends_with("extensions off") && requested.ends_with("extensions on"), "{existing} / {requested}");
            }
            other => panic!("expected a mismatch, got {other:?}"),
        }
        // After release the folder can start again with new arguments.
        t.release(&dir_key(&dir("a")));
        assert!(t.check(&dir_key(&dir("a")), &clash).is_ok());
        assert_eq!(claim(&mut t, &clash).unwrap(), Claim::New);
    }

    #[cfg(windows)]
    #[test]
    fn folder_spellings_are_one_folder() {
        let mut t = ProfileTable::default();
        claim(&mut t, &Profile::new("A", PathBuf::from(r"C:\Data\Prof"))).unwrap();
        for spelling in [
            r"c:\data\prof",
            r"C:/Data/Prof",
            r"C:\Data\x\..\Prof\",
            r"C:\Data\.\PROF",
            r"\\?\C:\Data\Prof",
            r"C:\Data\Prof.",
            r"C:\Data\Prof ",
            r"C:\Data\Prof. . ",
        ] {
            let p = Profile::new("A", PathBuf::from(spelling)).with_proxy(proxy(1));
            assert!(matches!(claim(&mut t, &p), Err(ProfileError::LaunchMismatch { .. })), "{spelling}");
        }
        assert_eq!(dir_key(Path::new(r"\\Server\Share\x")), dir_key(Path::new(r"\\?\UNC\server\share\X")));
        assert_ne!(dir_key(Path::new(r"C:\Data\Prof2")), dir_key(Path::new(r"C:\Data\Prof")));
    }

    #[test]
    fn bad_inputs_are_refused() {
        let mut t = ProfileTable::default();
        assert!(matches!(claim(&mut t, &Profile::new("R", "relative/dir")), Err(ProfileError::RelativeDataDir(_))));
        let inject = Proxy { kind: ProxyKind::Http, host: "1.2.3.4 --no-sandbox".into(), port: 80 };
        assert!(matches!(claim(&mut t, &Profile::new("P", dir("p")).with_proxy(inject)), Err(ProfileError::BadProxy(_))));
        assert!(matches!(claim(&mut t, &Profile::new("P", dir("p")).with_proxy(proxy(0))), Err(ProfileError::BadProxy(_))));
        assert!(matches!(
            claim(&mut t, &Profile::new("L", dir("l")).with_language("ja JP")),
            Err(ProfileError::BadLanguage(_))
        ));
        // Nothing was claimed by the failures.
        assert!(!t.is_open(&dir_key(&dir("p"))));
    }

    #[test]
    fn extensions_are_part_of_the_profile() {
        let mut t = ProfileTable::default();
        let on = Profile::new("E", dir("e")).with_extensions(true);
        assert!(on.launch().unwrap().extensions && !Profile::new("F", dir("f")).launch().unwrap().extensions);
        assert_eq!(claim(&mut t, &on).unwrap(), Claim::New);
        assert_eq!(claim(&mut t, &on.clone()).unwrap(), Claim::Shared);
        assert!(matches!(claim(&mut t, &on.clone().with_extensions(false)), Err(ProfileError::LaunchMismatch { .. })));
        // The browser arguments do not change; the flag is an environment option.
        assert_eq!(on.launch().unwrap().browser_arguments(), "--disable-features=msWebOOUI,msPdfOOUI");
        // Older settings files without the field load with extensions off.
        let old: Profile = serde_json::from_str(r#"{"name": "Old", "data_dir": "C:/x"}"#).unwrap();
        assert!(!old.extensions);
    }

    #[test]
    fn locked_views_refuse_extension_profiles() {
        let on = Profile::new("Ext", dir("e")).with_extensions(true);
        let off = Profile::new("Media", dir("m"));
        assert_eq!(check_locked_profile(&on, true), Err(ProfileError::ExtensionsInLockedView { profile: "Ext".into() }));
        assert!(check_locked_profile(&on, false).is_ok());
        assert!(check_locked_profile(&off, true).is_ok());
    }

    #[test]
    fn arguments() {
        let plain = Profile::new("A", dir("a")).launch().unwrap();
        assert_eq!(plain.browser_arguments(), "--disable-features=msWebOOUI,msPdfOOUI");
        let socks = Profile::new("S", dir("s"))
            .with_proxy(Proxy { kind: ProxyKind::Socks5, host: "proxy.example".into(), port: 1080 })
            .launch()
            .unwrap();
        assert!(socks.browser_arguments().ends_with(" --proxy-server=socks5://proxy.example:1080"));
        let v6 = Proxy { kind: ProxyKind::Http, host: "[::1]".into(), port: 3128 };
        assert!(v6.validate().is_ok());
    }
}
