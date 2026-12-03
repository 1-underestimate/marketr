//! Extracting the page the user is looking at: one read-only script per
//! kind, run in that page only when the user asks, and what comes back.
//!
//! The scripts (`extract/*.js`) read the open document: its article text,
//! its links, its tables, or the items of a list the user points at. They
//! change nothing in the page, click nothing, take no cookies, storage or
//! tokens, and request nothing: no other page is loaded, nothing runs in
//! the background, nothing is retried. Each returns JSON and stops adding
//! at [`PAGE_CAP_UNITS`]; the result is refused here above
//! [`MAX_RESULT_BYTES`] before anyone parses it. Everything in it is data
//! from the page; the host turns it into a note (app-core's `Extract`).
//!
//! Text, links and tables run with `ExecuteScript` and answer at once.
//! Picking waits for the user's click, so it runs through the DevTools
//! protocol's `Runtime.evaluate`, which can wait for the script's promise
//! ([`pick_params`], [`devtools_value`]); pages can still never post
//! messages to the app.

use serde::Deserialize;
use serde_json::value::RawValue;

/// Most UTF-16 units of JSON a script returns (`CAP` in `common.js`).
pub const PAGE_CAP_UNITS: usize = 1_500_000;
/// Longest result handed on, in bytes: [`PAGE_CAP_UNITS`] in UTF-8 is at
/// most three bytes a unit, and a little room for the outer object.
pub const MAX_RESULT_BYTES: usize = 4_800_000;

/// What an extract reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExtractKind {
    /// The main article as blocks.
    Text,
    /// Every visible link.
    Links,
    /// The tables, or the one nearest the selection.
    Table,
    /// The items of a list the user points at (waits for a click).
    List,
}

impl ExtractKind {
    pub const ALL: [ExtractKind; 4] = [ExtractKind::Text, ExtractKind::Links, ExtractKind::Table, ExtractKind::List];

    /// The `k` the script's result carries.
    pub fn id(self) -> &'static str {
        match self {
            ExtractKind::Text => "text",
            ExtractKind::Links => "links",
            ExtractKind::Table => "table",
            ExtractKind::List => "list",
        }
    }

    /// The script this kind runs.
    pub fn script(self) -> &'static str {
        match self {
            ExtractKind::Text => TEXT_SCRIPT,
            ExtractKind::Links => LINKS_SCRIPT,
            ExtractKind::Table => TABLE_SCRIPT,
            ExtractKind::List => PICK_SCRIPT,
        }
    }

    /// The menu's name for it.
    pub fn title(self) -> &'static str {
        match self {
            ExtractKind::Text => "Text",
            ExtractKind::Links => "Links",
            ExtractKind::Table => "Table",
            ExtractKind::List => "Pick similar items",
        }
    }

    /// What the menu says it does.
    pub fn hint(self) -> &'static str {
        match self {
            ExtractKind::Text => "The article as Markdown",
            ExtractKind::Links => "Every link on the page",
            ExtractKind::Table => "Tables, or the selected one",
            ExtractKind::List => "Point at one item of a list",
        }
    }
}

/// One script: `common.js`, then the kind's own, in a function that
/// answers `{k, error}` when it throws.
macro_rules! extractor {
    ($kind:literal, $file:literal) => {
        concat!(
            "(() => { 'use strict'; const KIND = '",
            $kind,
            "'; try {\n",
            include_str!("extract/common.js"),
            "\n",
            include_str!($file),
            "\n} catch (e) { return { k: KIND, error: String(e && e.message || e).slice(0, 200) }; } })()"
        )
    };
}

pub const TEXT_SCRIPT: &str = extractor!("text", "extract/text.js");
pub const LINKS_SCRIPT: &str = extractor!("links", "extract/links.js");
pub const TABLE_SCRIPT: &str = extractor!("table", "extract/table.js");
/// Answers a promise: the picked items, or `null` when cancelled.
pub const PICK_SCRIPT: &str = extractor!("list", "extract/pick.js");
/// Ends a pick that is waiting; its promise answers `null`.
pub const CANCEL_PICK_SCRIPT: &str = "(() => { const end = window.__webPaneExtractPick; \
    if (typeof end === 'function') end(); return true; })()";

/// What an extract hands to the host. `json` is the script's answer as the
/// page gave it, at most [`MAX_RESULT_BYTES`]; the title and URL come from
/// WebView2 as the user saw them when they asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extracted {
    pub kind: ExtractKind,
    pub url: String,
    pub title: String,
    pub profile: String,
    /// Unix time in milliseconds.
    pub extracted_at_ms: u64,
    pub json: String,
}

/// Whether a page at `url` can be extracted: a web page (`http`/`https`).
pub fn can_extract(url: &str) -> bool {
    let starts = |prefix: &str| url.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix));
    (starts("https://") && url.len() > 8) || (starts("http://") && url.len() > 7)
}

/// Refuses an answer longer than the scripts give.
pub fn check_size(json: &str) -> Result<(), String> {
    if json.len() > MAX_RESULT_BYTES {
        Err("the page's answer was too big to read".into())
    } else {
        Ok(())
    }
}

/// The parameters of the `Runtime.evaluate` call that runs [`PICK_SCRIPT`]
/// and waits for its answer.
pub fn pick_params() -> String {
    serde_json::json!({
        "expression": PICK_SCRIPT,
        "awaitPromise": true,
        "returnByValue": true,
    })
    .to_string()
}

/// The script's value in an answer of `Runtime.evaluate`, as JSON text:
/// `Ok(None)` when it is `null` or missing (the pick was cancelled), an
/// error when the script threw or the answer is not one.
pub fn devtools_value(answer: &str) -> Result<Option<String>, String> {
    #[derive(Deserialize)]
    struct Answer<'a> {
        #[serde(borrow, default)]
        result: Option<Remote<'a>>,
        #[serde(rename = "exceptionDetails", default)]
        exception: Option<serde::de::IgnoredAny>,
    }
    #[derive(Deserialize)]
    struct Remote<'a> {
        #[serde(borrow, default)]
        value: Option<&'a RawValue>,
    }
    if answer.len() > MAX_RESULT_BYTES + 4096 {
        return Err("the page's answer was too big to read".into());
    }
    let answer: Answer = serde_json::from_str(answer).map_err(|_| "the page's answer could not be read".to_string())?;
    if answer.exception.is_some() {
        return Err("the script failed on this page".into());
    }
    let value = answer.result.and_then(|remote| remote.value).map(RawValue::get);
    Ok(value.filter(|json| *json != "null").map(str::to_string))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_script_is_one_wrapped_function_with_the_page_cap() {
        for kind in ExtractKind::ALL {
            let script = kind.script();
            assert!(script.starts_with("(() => { 'use strict'; const KIND = '"), "{kind:?}");
            assert!(script.contains(&format!("const KIND = '{}';", kind.id())), "{kind:?}");
            assert!(script.ends_with("})()"), "{kind:?}");
            assert!(script.contains(&format!("const CAP = {PAGE_CAP_UNITS};")), "{kind:?}");
        }
        // Three bytes a unit fit.
        assert!(PAGE_CAP_UNITS * 3 < MAX_RESULT_BYTES);
    }

    #[test]
    fn the_scripts_only_read() {
        // What would change the page, send something, or read what is
        // not on it: none of it appears in the scripts.
        let forbidden = [
            "fetch(", "XMLHttpRequest", "sendBeacon", "WebSocket", "EventSource", "document.cookie", "localStorage",
            "sessionStorage", "indexedDB", "postMessage", ".submit(", ".click(", "innerHTML", "outerHTML",
            "insertAdjacent", "document.write", "location.assign", "location.replace", "location.href =",
            "window.open", "eval(", "Function(", "import(", "setInterval", "setTimeout", ".setAttribute(",
            ".removeAttribute(", ".removeChild(", "replaceWith", ".focus(",
        ];
        for kind in ExtractKind::ALL {
            for word in forbidden {
                assert!(!kind.script().contains(word), "{kind:?} uses {word}");
            }
        }
        // Only the picker adds anything to the document: its own outline.
        for kind in [ExtractKind::Text, ExtractKind::Links, ExtractKind::Table] {
            for word in ["appendChild", "createElement", "addEventListener", "attachShadow", ".style."] {
                assert!(!kind.script().contains(word), "{kind:?} uses {word}");
            }
        }
        assert!(PICK_SCRIPT.contains("host.remove()"));
    }

    #[test]
    fn the_pick_waits_for_the_promise_and_returns_values() {
        let params: serde_json::Value = serde_json::from_str(&pick_params()).unwrap();
        assert_eq!(params["expression"], PICK_SCRIPT);
        assert_eq!(params["awaitPromise"], true);
        assert_eq!(params["returnByValue"], true);
        assert!(CANCEL_PICK_SCRIPT.contains("__webPaneExtractPick") && PICK_SCRIPT.contains("'__webPaneExtractPick'"));
    }

    #[test]
    fn a_devtools_answer_gives_the_value_as_json() {
        let picked = r#"{"result":{"type":"object","value":{"k":"list","i":[{"s":["a"],"h":""}],"cut":false}}}"#;
        assert_eq!(
            devtools_value(picked).unwrap().as_deref(),
            Some(r#"{"k":"list","i":[{"s":["a"],"h":""}],"cut":false}"#)
        );
        // Cancelled: null, or no value at all.
        assert_eq!(devtools_value(r#"{"result":{"type":"object","subtype":"null","value":null}}"#), Ok(None));
        assert_eq!(devtools_value(r#"{"result":{"type":"undefined"}}"#), Ok(None));
        // The script threw, or the answer is not one.
        let thrown = r#"{"result":{"type":"object"},"exceptionDetails":{"text":"Uncaught"}}"#;
        assert!(devtools_value(thrown).is_err());
        for broken in ["", "not json", "[1]", "{\"result\":5}"] {
            assert!(devtools_value(broken).is_err(), "{broken}");
        }
        let huge = format!(r#"{{"result":{{"value":"{}"}}}}"#, "x".repeat(MAX_RESULT_BYTES + 5000));
        assert!(devtools_value(&huge).is_err());
    }

    #[test]
    fn only_web_pages_are_extracted() {
        for url in ["https://example.com/", "http://a.example", "HTTPS://E.COM/x"] {
            assert!(can_extract(url), "{url}");
        }
        for url in ["", "https://", "about:blank", "file:///C:/x.html", "data:text/html,x", "javascript:1", "édge"] {
            assert!(!can_extract(url), "{url}");
        }
    }

    #[test]
    fn an_answer_over_the_cap_is_refused() {
        assert!(check_size(&"x".repeat(MAX_RESULT_BYTES)).is_ok());
        assert!(check_size(&"x".repeat(MAX_RESULT_BYTES + 1)).is_err());
    }
}
