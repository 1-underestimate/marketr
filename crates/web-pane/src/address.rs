//! What the address field does with typed text: open a URL, run a search, or
//! refuse. Pure; the view only shows the result.

use url::Url;

use crate::policy::{self, Refusal};

/// The placeholder a search template must contain.
pub const QUERY_PLACEHOLDER: &str = "{query}";

/// The outcome of pressing Enter in the address field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddressAction {
    /// Open this http(s) URL.
    Open(String),
    /// Open this search results URL (built from the template).
    Search(String),
    /// Do nothing and tell the user why.
    Refuse(Refusal),
    /// Empty input: nothing to do.
    Nothing,
}

/// Schemes that look like a URL but must never open in a browser pane.
const NON_WEB_SCHEMES: &[&str] = &[
    "about",
    "blob",
    "chrome",
    "data",
    "devtools",
    "edge",
    "file",
    "filesystem",
    "ftp",
    "intent",
    "javascript",
    "mailto",
    "sms",
    "tel",
    "vbscript",
    "view-source",
    "ws",
    "wss",
];

/// Decide what `input` means. `search_template` is an http(s) URL containing
/// [`QUERY_PLACEHOLDER`]; a broken template makes searches refuse.
pub fn parse_address(input: &str, search_template: &str) -> AddressAction {
    let text = input.trim();
    if text.is_empty() {
        return AddressAction::Nothing;
    }
    if text.chars().any(char::is_whitespace) {
        return search(text, search_template);
    }
    if let Some((scheme, rest)) = split_scheme(text) {
        let lower = scheme.to_ascii_lowercase();
        if rest.starts_with("//") {
            return open_checked(text);
        }
        if lower == "http" || lower == "https" {
            // "http:example.com": treat as the scheme plus host.
            return open_checked(&format!("{lower}://{rest}"));
        }
        if is_port(rest) {
            // "localhost:3000" or "example.com:8080/path".
            return open_host(text);
        }
        if NON_WEB_SCHEMES.contains(&lower.as_str()) || lower.starts_with("ms-") {
            return AddressAction::Refuse(Refusal::Scheme(lower));
        }
        return search(text, search_template);
    }
    if looks_like_host(text) {
        return open_host(text);
    }
    search(text, search_template)
}

/// Check that a search template is usable: http(s) and has the placeholder.
pub fn validate_search_template(template: &str) -> Result<(), String> {
    if !template.contains(QUERY_PLACEHOLDER) {
        return Err(format!("the template has no {QUERY_PLACEHOLDER}"));
    }
    let probe = template.replace(QUERY_PLACEHOLDER, "test");
    match Url::parse(&probe) {
        Ok(url) if policy::is_web_scheme(url.scheme()) && url.host_str().is_some() => Ok(()),
        Ok(url) => Err(format!("the template uses {}:, not http or https", url.scheme())),
        Err(e) => Err(format!("the template is not a URL ({e})")),
    }
}

fn search(text: &str, template: &str) -> AddressAction {
    if validate_search_template(template).is_err() {
        return AddressAction::Refuse(Refusal::BadSearchTemplate);
    }
    let query: String = url::form_urlencoded::byte_serialize(text.as_bytes()).collect();
    AddressAction::Search(template.replace(QUERY_PLACEHOLDER, &query))
}

fn open_checked(text: &str) -> AddressAction {
    match Url::parse(text) {
        Ok(url) => match policy::check_navigation(url.as_str()) {
            Ok(()) => AddressAction::Open(url.into()),
            Err(refusal) => AddressAction::Refuse(refusal),
        },
        Err(_) => AddressAction::Refuse(Refusal::Malformed),
    }
}

/// Text without a scheme that names a host: https, except local addresses.
fn open_host(text: &str) -> AddressAction {
    let host = host_part(text);
    let scheme = if is_local_host(host) { "http" } else { "https" };
    open_checked(&format!("{scheme}://{text}"))
}

/// `scheme:rest` when the part before the first ':' is a valid scheme name.
fn split_scheme(text: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = text.split_once(':')?;
    let mut chars = scheme.chars();
    let first = chars.next()?;
    let valid = first.is_ascii_alphabetic()
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    valid.then_some((scheme, rest))
}

/// Whether `rest` (after "host:") starts with a port number.
fn is_port(rest: &str) -> bool {
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let port = &rest[..end];
    !port.is_empty() && port.len() <= 5 && port.chars().all(|c| c.is_ascii_digit())
}

fn host_part(text: &str) -> &str {
    let end = text.find(['/', '?', '#']).unwrap_or(text.len());
    let authority = &text[..end];
    match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => host,
        _ => authority,
    }
}

fn is_local_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    host == "localhost" || host.ends_with(".localhost") || host.parse::<std::net::Ipv4Addr>().is_ok()
}

/// "example.com", "sub.example.co.jp/path", "localhost", "192.168.0.1".
fn looks_like_host(text: &str) -> bool {
    let host = host_part(text);
    if host.is_empty() {
        return false;
    }
    if is_local_host(host) {
        return true;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 || labels.iter().any(|l| l.is_empty()) {
        return false;
    }
    let tld = labels[labels.len() - 1];
    let tld_ok = tld.len() >= 2 && tld.chars().all(|c| c.is_alphabetic());
    let labels_ok = labels
        .iter()
        .all(|l| l.chars().all(|c| c.is_alphanumeric() || c == '-') && !l.starts_with('-'));
    tld_ok && labels_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "https://search.example/?q={query}";

    #[test]
    fn full_urls_open() {
        assert_eq!(parse_address("https://example.com", T), AddressAction::Open("https://example.com/".into()));
        assert_eq!(
            parse_address("  http://example.com/a?b=c#d ", T),
            AddressAction::Open("http://example.com/a?b=c#d".into())
        );
        assert_eq!(parse_address("HTTPS://Example.COM", T), AddressAction::Open("https://example.com/".into()));
    }

    #[test]
    fn bare_hosts_get_https_and_local_ones_http() {
        assert_eq!(parse_address("example.com", T), AddressAction::Open("https://example.com/".into()));
        assert_eq!(
            parse_address("ja.wikipedia.org/wiki/Rust", T),
            AddressAction::Open("https://ja.wikipedia.org/wiki/Rust".into())
        );
        assert_eq!(parse_address("localhost:3000", T), AddressAction::Open("http://localhost:3000/".into()));
        assert_eq!(parse_address("127.0.0.1:8080/x", T), AddressAction::Open("http://127.0.0.1:8080/x".into()));
        assert_eq!(
            parse_address("example.com:8443/p", T),
            AddressAction::Open("https://example.com:8443/p".into())
        );
        assert_eq!(parse_address("http:example.com", T), AddressAction::Open("http://example.com/".into()));
    }

    #[test]
    fn words_search() {
        assert_eq!(parse_address("rust gpui", T), AddressAction::Search("https://search.example/?q=rust+gpui".into()));
        assert_eq!(parse_address("marketing", T), AddressAction::Search("https://search.example/?q=marketing".into()));
        assert_eq!(parse_address("a&b=c", T), AddressAction::Search("https://search.example/?q=a%26b%3Dc".into()));
        // Not a host: no dot, unknown suffix, or numbers only.
        assert!(matches!(parse_address("example.c", T), AddressAction::Search(_)));
        assert!(matches!(parse_address("3.14", T), AddressAction::Search(_)));
        assert!(matches!(parse_address("foo:bar", T), AddressAction::Search(_)));
        assert!(matches!(parse_address("日本語 検索", T), AddressAction::Search(_)));
        assert_eq!(
            parse_address("ラーメン", T),
            AddressAction::Search("https://search.example/?q=%E3%83%A9%E3%83%BC%E3%83%A1%E3%83%B3".into())
        );
    }

    #[test]
    fn non_web_schemes_refuse() {
        for input in [
            "javascript:alert(1)",
            "file:///C:/Windows/win.ini",
            "data:text/html,<b>x</b>",
            "mailto:someone@example.com",
            "about:config",
            "view-source:https://example.com",
            "ms-settings:privacy",
            "chrome://settings",
            "edge://flags",
            "ftp://example.com",
        ] {
            assert!(
                matches!(parse_address(input, T), AddressAction::Refuse(Refusal::Scheme(_))),
                "{input} should be refused"
            );
        }
    }

    #[test]
    fn empty_and_broken_template() {
        assert_eq!(parse_address("   ", T), AddressAction::Nothing);
        assert_eq!(parse_address("words here", "https://x/?q="), AddressAction::Refuse(Refusal::BadSearchTemplate));
        assert_eq!(parse_address("words", "file:///{query}"), AddressAction::Refuse(Refusal::BadSearchTemplate));
        assert!(validate_search_template("https://www.google.com/search?q={query}").is_ok());
        assert!(validate_search_template("javascript:{query}").is_err());
    }
}
