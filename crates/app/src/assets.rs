//! The app's assets: the UI kit's icon catalog, plus the marks of the SNS
//! sites a column can show.
//!
//! The marks are from Simple Icons (https://simpleicons.org, CC0 1.0). The
//! names and logos they stand for are trademarks of their owners; they are
//! used here only to say which site a column shows. Check each owner's
//! brand guidelines before distributing the app.

use std::borrow::Cow;

use gpui_kit::assets::AllAssets;
use gpui_kit::{AssetSource, Result, SharedString};

/// Folder of the site marks, as icon paths name it (`brands/x.svg`).
pub const BRANDS: &str = "brands/";

/// Serves the site marks, and everything else from the UI kit.
pub struct Assets;

/// The bytes of the site mark at `path`, if it is one.
fn brand(path: &str) -> Option<&'static [u8]> {
    let mark: &'static [u8] = match path.strip_prefix(BRANDS)? {
        "instagram.svg" => include_bytes!("../assets/brands/instagram.svg"),
        "x.svg" => include_bytes!("../assets/brands/x.svg"),
        "tiktok.svg" => include_bytes!("../assets/brands/tiktok.svg"),
        "threads.svg" => include_bytes!("../assets/brands/threads.svg"),
        "youtube.svg" => include_bytes!("../assets/brands/youtube.svg"),
        _ => return None,
    };
    Some(mark)
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match brand(path) {
            Some(mark) => Ok(Some(Cow::Borrowed(mark))),
            None => AllAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        AllAssets.list(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::social::SITES;

    #[test]
    fn every_site_has_its_mark_and_other_paths_go_to_the_kit() {
        for site in SITES {
            let mark = brand(site.icon).unwrap_or_else(|| panic!("no mark for {}", site.id));
            let text = std::str::from_utf8(mark).unwrap();
            assert!(text.contains("<svg") && text.contains("<path"), "{}", site.id);
        }
        assert!(brand("brands/unknown.svg").is_none());
        assert!(brand("icons/x.svg").is_none());
        // The kit's icons still load through this source.
        assert!(Assets.load("icons/x.svg").unwrap().is_some());
        assert!(Assets.load("brands/x.svg").unwrap().is_some());
    }
}
