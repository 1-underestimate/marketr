//! Clipping a page: the selected text comes from the page, so it is untrusted
//! text. The title and URL come from WebView2, not from the page's script.

use serde::{Deserialize, Serialize};

pub const MAX_TITLE_CHARS: usize = 300;
pub const MAX_URL_CHARS: usize = 2048;
pub const MAX_SELECTION_CHARS: usize = 10_000;
/// Longest script result that is parsed at all, in bytes. The script cuts
/// the selection to 20,000 UTF-16 units, which JSON writes in at most six
/// bytes each; anything longer did not come from it, and is refused before
/// the UI thread spends time on it.
pub const MAX_RESULT_BYTES: usize = 200_000;

/// The only script the Clip button runs. It reads the selection as plain text
/// (never HTML) and returns a string; the page can still lie about it.
pub const SELECTION_SCRIPT: &str = "(() => { try { const s = window.getSelection(); \
    return s ? String(s.toString()).slice(0, 20000) : ''; } catch (e) { return ''; } })()";

/// What a clip hands to the host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clip {
    pub url: String,
    pub title: String,
    /// Plain text, may be empty.
    pub selection: String,
    pub profile: String,
    /// Unix time in milliseconds.
    pub clipped_at_ms: u64,
    /// The selection was cut to [`MAX_SELECTION_CHARS`].
    pub truncated: bool,
}

/// Turn the raw script result (JSON) and the view's own title and URL into a
/// clip. Anything that is not a JSON string, or is longer than
/// [`MAX_RESULT_BYTES`], becomes an empty selection.
pub fn build_clip(raw_result: &str, url: &str, title: &str, profile: &str, now_ms: u64) -> Clip {
    let selection_raw: String = if raw_result.len() > MAX_RESULT_BYTES {
        String::new()
    } else {
        serde_json::from_str::<String>(raw_result).unwrap_or_default()
    };
    let (selection, truncated) = clean_text(&selection_raw, MAX_SELECTION_CHARS, true);
    Clip {
        url: clean_text(url, MAX_URL_CHARS, false).0,
        title: clean_text(title, MAX_TITLE_CHARS, false).0,
        selection,
        profile: profile.to_string(),
        clipped_at_ms: now_ms,
        truncated,
    }
}

/// Drop control characters (keeping newlines and tabs when `multiline`),
/// unify line breaks, trim, and cut to `max` characters.
pub fn clean_text(s: &str, max: usize, multiline: bool) -> (String, bool) {
    let unified = s.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(unified.len().min(max * 4));
    let mut count = 0;
    let mut truncated = false;
    for c in unified.chars() {
        let keep = if multiline { !c.is_control() || c == '\n' || c == '\t' } else { !c.is_control() };
        // Bidi overrides can disguise text; drop them.
        let bidi = matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
        if !keep || bidi {
            continue;
        }
        if count == max {
            truncated = true;
            break;
        }
        out.push(if !multiline && c == '\t' { ' ' } else { c });
        count += 1;
    }
    (out.trim().to_string(), truncated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_selection() {
        let c = build_clip("\"Hello\\r\\nworld\"", "https://example.com/", "Example", "Main", 7);
        assert_eq!(c.selection, "Hello\nworld");
        assert_eq!(c.url, "https://example.com/");
        assert_eq!(c.title, "Example");
        assert_eq!(c.profile, "Main");
        assert_eq!(c.clipped_at_ms, 7);
        assert!(!c.truncated);
    }

    #[test]
    fn hostile_results_become_text_or_nothing() {
        // Objects, numbers, null and broken JSON give an empty selection.
        for raw in ["{\"a\":1}", "42", "null", "not json", "", "[\"x\"]"] {
            assert_eq!(build_clip(raw, "https://e.com/", "t", "p", 0).selection, "", "{raw}");
        }
        // HTML stays literal text; control and bidi characters go.
        let c = build_clip("\"<img src=x onerror=alert(1)>\\u0007\\u202e\"", "https://e.com/", "t\u{0}x", "p", 0);
        assert_eq!(c.selection, "<img src=x onerror=alert(1)>");
        assert_eq!(c.title, "tx");
    }

    #[test]
    fn long_text_is_cut() {
        let long = serde_json::to_string(&"あ".repeat(MAX_SELECTION_CHARS + 10)).unwrap();
        let c = build_clip(&long, "https://e.com/", &"T".repeat(1000), "p", 0);
        assert_eq!(c.selection.chars().count(), MAX_SELECTION_CHARS);
        assert!(c.truncated);
        assert_eq!(c.title.chars().count(), MAX_TITLE_CHARS);
    }

    #[test]
    fn an_oversized_result_is_refused_before_it_is_parsed() {
        // What the script can return at most still parses: 20,000 units
        // that JSON writes as `\uXXXX`.
        let most = serde_json::to_string(&"\u{1}".repeat(20_000)).unwrap();
        assert!(most.len() <= MAX_RESULT_BYTES, "{}", most.len());
        let longest = serde_json::to_string(&"x".repeat(20_000)).unwrap();
        assert_eq!(build_clip(&longest, "https://e.com/", "t", "p", 0).selection.chars().count(), MAX_SELECTION_CHARS);
        // More than the cap is an empty selection, not a parse.
        let huge = serde_json::to_string(&"y".repeat(MAX_RESULT_BYTES)).unwrap();
        let c = build_clip(&huge, "https://e.com/", "Title", "p", 0);
        assert_eq!(c.selection, "");
        assert!(!c.truncated);
        // The page's address and title still make the clip.
        assert_eq!((c.url.as_str(), c.title.as_str()), ("https://e.com/", "Title"));
    }
}
