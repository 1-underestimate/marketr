//! Each platform's own page for writing a post, and the address that opens
//! it with a text filled in where the platform allows that.
//!
//! The app only opens the page: the user reads the text there and presses
//! the platform's own Post button. Nothing here goes to the network.

use super::links::{encode_component, find_links};

/// A platform's page for writing a post.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Composer {
    /// The platform id, as in the app's list of sites.
    pub platform: &'static str,
    /// The address that opens the composer with a text: the text,
    /// percent-encoded, goes right after it. `None` where the platform has
    /// no such address.
    pub with_text: Option<&'static str>,
    /// The page that opens without a text: the composer, or the upload
    /// page where a post starts from a file.
    pub page: &'static str,
}

/// The platforms' composer pages.
///
/// These addresses change. They are the platforms' own as of late 2026;
/// check them there when one stops working:
/// - X: the web intent (developer documentation, "Web Intents").
/// - Threads: the web intent (Threads Help Center, "share to Threads").
/// - Bluesky: the compose intent (Bluesky documentation, "Intent links").
/// - Instagram has no address for its composer on the web: its home page,
///   where Create starts a post.
/// - TikTok and YouTube start a post from a video: their upload pages.
pub const COMPOSERS: &[Composer] = &[
    Composer {
        platform: "x",
        with_text: Some("https://x.com/intent/post?text="),
        page: "https://x.com/intent/post",
    },
    Composer {
        platform: "threads",
        with_text: Some("https://www.threads.net/intent/post?text="),
        page: "https://www.threads.net/intent/post",
    },
    Composer {
        platform: "bluesky",
        with_text: Some("https://bsky.app/intent/compose?text="),
        page: "https://bsky.app/intent/compose",
    },
    Composer {
        platform: "instagram",
        with_text: None,
        page: "https://www.instagram.com/",
    },
    Composer {
        platform: "tiktok",
        with_text: None,
        page: "https://www.tiktok.com/upload",
    },
    Composer {
        platform: "youtube",
        with_text: None,
        page: "https://www.youtube.com/upload",
    },
];

/// The longest address a text is put into, in characters; a longer text
/// stays out of it (browsers and servers cut long addresses).
pub const MAX_URL_CHARS: usize = 2_000;

/// The composer of `platform`, if this version knows it.
pub fn composer(platform: &str) -> Option<&'static Composer> {
    COMPOSERS
        .iter()
        .find(|composer| composer.platform.eq_ignore_ascii_case(platform))
}

/// The page to open for a post on a platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposeLink {
    pub url: String,
    /// The text is in the address: the composer opens with it.
    pub prefilled: bool,
    /// The platform takes a text in the address, but this one stays out of
    /// it (too long, or see `secret`): the page opens empty and the text
    /// goes on the clipboard.
    pub text_on_clipboard: bool,
    /// A link of the text carries a user name and password, a key or a
    /// token. An address reaches the platform as soon as the page opens,
    /// before anyone presses Post, so such a text never goes in one.
    pub secret: bool,
}

/// The page that opens `platform`'s composer for `text`: with the text in
/// it where the platform allows, the address stays under
/// [`MAX_URL_CHARS`] and no link of the text carries a secret; else the
/// page alone. `None` for a platform this version does not know.
pub fn compose_link(platform: &str, text: &str) -> Option<ComposeLink> {
    let composer = composer(platform)?;
    let text = text.trim();
    let Some(prefix) = composer.with_text else {
        return Some(page_only(composer, false));
    };
    if text.is_empty() {
        return Some(page_only(composer, false));
    }
    if find_links(text).iter().any(|link| link.secret) {
        return Some(ComposeLink {
            secret: true,
            ..page_only(composer, true)
        });
    }
    let url = format!("{prefix}{}", encode_component(text));
    if url.chars().count() >= MAX_URL_CHARS {
        return Some(page_only(composer, true));
    }
    Some(ComposeLink {
        url,
        prefilled: true,
        text_on_clipboard: false,
        secret: false,
    })
}

fn page_only(composer: &Composer, text_on_clipboard: bool) -> ComposeLink {
    ComposeLink {
        url: composer.page.to_owned(),
        prefilled: false,
        text_on_clipboard,
        secret: false,
    }
}
