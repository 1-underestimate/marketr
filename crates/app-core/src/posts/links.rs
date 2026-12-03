//! The links in a post's text: which of them carry marks that a share
//! button adds (they tell the service who shared the link), which carry a
//! sign-in or a key, and campaign tags (`utm_*`) added on purpose.
//!
//! Links are found as [`count`](super::count) finds them, and their parts
//! are read with the clips module's rules, so a link is the same thing
//! everywhere in the app. Nothing here goes to the network.

use std::ops::Range;

use super::count::links;
use crate::clips;

/// Query parameters that share buttons and ad clicks add, by name, ignoring
/// case. They say who shared the link or which ad was clicked; the page
/// does not need them.
pub const TRACKING_MARKS: [&str; 17] = [
    "igshid", "igsh", "si", "fbclid", "gclid", "gbraid", "wbraid", "dclid", "msclkid", "twclid", "ttclid", "mc_eid",
    "mc_cid", "_hsenc", "_hsmi", "ref_src", "ref_url",
];
/// On links to these hosts (and their subdomains), `s` and `t` too: X's
/// share button adds them.
const X_HOSTS: [&str; 2] = ["x.com", "twitter.com"];
const X_MARKS: [&str; 2] = ["s", "t"];
/// Parameters whose name starts with this are campaign tags.
const UTM_PREFIX: &str = "utm_";
/// The medium campaign tags give a post.
pub const UTM_MEDIUM: &str = "social";

/// A link of a text, and what it carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// Where it is in the text.
    pub range: Range<usize>,
    /// As written.
    pub link: String,
    /// The names of its tracking marks, as written.
    pub marks: Vec<String>,
    /// The names of its campaign tags (`utm_*`), as written.
    pub utm: Vec<String>,
    /// The link without its tracking marks; the link itself when it has
    /// none.
    pub cleaned: String,
    /// It carries a user name and password, a key or a token.
    pub secret: bool,
}

/// The links of `text` that are web addresses, in order, with what each
/// carries.
pub fn find_links(text: &str) -> Vec<Link> {
    links(text)
        .into_iter()
        .filter_map(|range| {
            let written = &text[range.clone()];
            let address = Address::of(written)?;
            let parts = clips::split_url(&address.full)?;
            let params: Vec<&str> = parts.query.map(|query| query.split('&').collect()).unwrap_or_default();
            let x = clips::host(&address.full).is_some_and(is_x_host);
            let mut marks = Vec::new();
            let mut utm = Vec::new();
            let mut kept = Vec::new();
            for param in &params {
                let name = clips::param_name(param);
                let written_name = param.split('=').next().unwrap_or_default().to_owned();
                if is_mark(&name, x) {
                    marks.push(written_name);
                    continue;
                }
                if name.starts_with(UTM_PREFIX) {
                    utm.push(written_name);
                }
                kept.push(*param);
            }
            let cleaned = if marks.is_empty() {
                written.to_owned()
            } else {
                // Empty pieces (`a=1&&b=2`) go once something is taken out.
                let kept: Vec<&str> = kept.into_iter().filter(|param| !param.is_empty()).collect();
                let query = (!kept.is_empty()).then(|| kept.join("&"));
                address.written(&parts.with_query(query.as_deref()))
            };
            Some(Link {
                range,
                link: written.to_owned(),
                marks,
                utm,
                cleaned,
                secret: clips::carries_secret(&address.full),
            })
        })
        .collect()
}

/// `text` with every link that carries tracking marks written without
/// them. The rest of the text, and links without marks, stay as they are.
pub fn clean_links(text: &str) -> String {
    replace_links(text, |link| (!link.marks.is_empty()).then(|| link.cleaned.clone()))
}

/// A link campaign tags would change: as it is, and with the tags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UtmChange {
    pub before: String,
    pub after: String,
}

/// What [`add_utm`] would change: each link of `text` without campaign
/// tags, before and after. A link that has any `utm_` parameter already is
/// left as the user wrote it.
pub fn utm_changes(text: &str, platform: &str, campaign: &str) -> Vec<UtmChange> {
    find_links(text)
        .into_iter()
        .filter_map(|link| {
            let after = with_utm(&link, platform, campaign)?;
            Some(UtmChange {
                before: link.link,
                after,
            })
        })
        .collect()
}

/// `text` with `utm_source=<platform>&utm_medium=social&utm_campaign=
/// <campaign>` added to each link that has no campaign tag yet, before its
/// fragment. The campaign name is percent-encoded.
pub fn add_utm(text: &str, platform: &str, campaign: &str) -> String {
    replace_links(text, |link| with_utm(link, platform, campaign))
}

/// The link with campaign tags, or `None` when it has some already.
fn with_utm(link: &Link, platform: &str, campaign: &str) -> Option<String> {
    if !link.utm.is_empty() {
        return None;
    }
    let address = Address::of(&link.link)?;
    let parts = clips::split_url(&address.full)?;
    let tags = format!(
        "utm_source={}&utm_medium={UTM_MEDIUM}&utm_campaign={}",
        encode_component(platform),
        encode_component(campaign.trim())
    );
    let query = match parts.query {
        None | Some("") => tags,
        Some(query) if query.ends_with('&') => format!("{query}{tags}"),
        Some(query) => format!("{query}&{tags}"),
    };
    Some(address.written(&parts.with_query(Some(&query))))
}

/// `text` with each link replaced by what `with` gives for it (`None`
/// keeps it).
fn replace_links(text: &str, with: impl Fn(&Link) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for link in find_links(text) {
        if let Some(new) = with(&link) {
            out.push_str(&text[at..link.range.start]);
            out.push_str(&new);
            at = link.range.end;
        }
    }
    out.push_str(&text[at..]);
    out
}

/// Whether a parameter name (lower case, decoded) is a tracking mark.
fn is_mark(name: &str, x: bool) -> bool {
    TRACKING_MARKS.contains(&name) || (x && X_MARKS.contains(&name))
}

/// `x.com`, `twitter.com` and their subdomains (`mobile.x.com`).
fn is_x_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    X_HOSTS
        .iter()
        .any(|x| host == *x || host.strip_suffix(x).is_some_and(|sub| sub.ends_with('.')))
}

/// A link as a full address. A link written `www.example.com` is read as
/// `https://www.example.com` and written back without the scheme.
struct Address {
    full: String,
    bare: bool,
}

impl Address {
    fn of(written: &str) -> Option<Address> {
        let lower = written.get(..4).map(str::to_ascii_lowercase);
        if lower.as_deref() == Some("www.") {
            return Some(Address {
                full: format!("https://{written}"),
                bare: true,
            });
        }
        clips::split_url(written).map(|_| Address {
            full: written.to_owned(),
            bare: false,
        })
    }

    /// `full` (a changed address) as the link was written.
    fn written(&self, full: &str) -> String {
        if self.bare {
            full.strip_prefix("https://").unwrap_or(full).to_owned()
        } else {
            full.to_owned()
        }
    }
}

/// `text` percent-encoded for a query value: everything but ASCII letters,
/// digits and `-_.~` as `%XX` of its UTF-8 bytes.
pub fn encode_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests;
