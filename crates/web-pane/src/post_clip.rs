//! A Clip button on every post of a social site, inside the page (X for
//! now). One press of it hands what the post shows to the host, which saves
//! it as a clip. Beside it, the post's engagement score (X Score's formula,
//! from the counts the post shows); and promoted posts can be hidden.
//! Which of the three a document gets is fixed when it starts
//! ([`PostPage`], written into the script by [`page_script`]).
//!
//! The page is not trusted, so the button does not live in it. The script
//! ([`page_script`]: `post_clip/core.js`, one adapter per site, then
//! `post_clip/start.js`) is added to every new document of a post site
//! through the DevTools protocol, in an isolated world of its own
//! (`Page.addScriptToEvaluateOnNewDocument` with [`WORLD`]; the Page
//! domain must be enabled for that): it sees the page's elements, but the
//! page's scripts can not see, call or change anything of it. The way back
//! is a binding ([`BINDING`]): once the document has loaded, the view
//! looks up that world's context (`Page.getFrameTree`, then
//! `Page.createIsolatedWorld`, which hands back the existing world of that
//! name) and `Runtime.addBinding` exposes the binding to that one context.
//! Calling it raises `Runtime.bindingCalled`, which the view receives as an
//! event.
//!
//! Only the Page domain is enabled, because adding a script to new
//! documents needs it. The Runtime domain is not: nothing here needs it
//! (a binding, its event and `Runtime.evaluate` work without it), and the
//! feature switches on no more than it uses. That is all this choice is;
//! nothing here hides the app from the site or makes the browser look like
//! another. What is known: with Runtime enabled the browser reports the
//! page's console calls and the objects in them to the DevTools side, and
//! pages have been seen to notice that. No way is known for a page to tell
//! that Page is enabled, but that is not proven. The site can see the
//! buttons themselves: each is an element (`web-pane-post-clip`) in its
//! page. WebView2's own channel stays off (`IsWebMessageEnabled` is false): the
//! page can not post anything to the app. The script calls the binding
//! only from a click with `isTrusted` on its own button, once per press,
//! and the host answers in the same world ([`answer_params`]) so the
//! button can show a check mark (in the same box as the clip icon, so the
//! site's row of actions never moves).
//!
//! Everything that arrives is data: [`read_binding_call`] takes only calls
//! of the binding, at most [`MAX_PRESS_BYTES`]; [`FloodGate`] cuts off more
//! presses than a person makes; the host reads the post itself (app-core's
//! `PostClip`), refusing anything that is not a post's address.
//!
//! Hiding a promoted post sets its timeline cell's style and nothing else:
//! the script never presses "Not interested", reports, blocks a request or
//! touches the page's own data. The host asks how many were hidden when
//! the user leaves a page ([`hidden_params`], [`hidden_count`]), in the
//! script's world, and gets a number back; the script itself never calls
//! the binding for it.

use std::collections::VecDeque;

use serde::Deserialize;

/// The isolated world the page script runs in (its name shows in DevTools).
pub const WORLD: &str = "web-pane-post-clip";
/// The binding the page script sends a press through; it exists only in
/// [`WORLD`].
pub const BINDING: &str = "webPanePostClip";
/// The function of the page script the host answers a press with.
pub const ANSWER: &str = "__webPanePostClipAnswer";
/// The function of the page script that says how many promoted posts it
/// hid since it was last asked (and starts counting again).
pub const HIDDEN: &str = "__webPanePostClipHidden";
/// Longest press taken, in bytes: the script cuts a text at 25,000
/// characters, which JSON writes in at most six bytes each, and a post can
/// quote another.
pub const MAX_PRESS_BYTES: usize = 400_000;

/// The files of the script, joined; [`page_script`] puts them in one
/// function after the line that sets its options.
pub const PAGE_BODY: &str = concat!(
    include_str!("post_clip/core.js"),
    "\n",
    include_str!("post_clip/x.js"),
    "\n",
    include_str!("post_clip/start.js"),
);

/// What the script does on the pages of a post site, as the settings say
/// when a document starts (a page that shows keeps what it started with).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PostPage {
    /// A Clip button on every post.
    pub clip: bool,
    /// Promoted posts (ads) are hidden.
    pub hide_ads: bool,
    /// The post's engagement score beside its button.
    pub score: bool,
}

impl PostPage {
    /// Whether the script has anything to do.
    pub fn any(self) -> bool {
        self.clip || self.hide_ads || self.score
    }
}

/// The script added to every new document of a post site: its options,
/// then the files, in one function. The sites without an adapter in it see
/// nothing happen. Only `true` and `false` go into the options line.
pub fn page_script(page: PostPage) -> String {
    format!(
        "(() => {{\n'use strict';\nconst OPTIONS = Object.freeze({{ clip: {}, ads: {}, score: {} }});\n{PAGE_BODY}\n}})();",
        page.clip, page.hide_ads, page.score
    )
}

/// The hosts whose pages get the script.
const POST_HOSTS: [&str; 6] = [
    "x.com",
    "www.x.com",
    "mobile.x.com",
    "twitter.com",
    "www.twitter.com",
    "mobile.twitter.com",
];

/// Whether a page at `url` is one of a site that has Clip buttons on its
/// posts: `https` on one of X's hosts.
pub fn is_post_site(url: &str) -> bool {
    match url::Url::parse(url) {
        Ok(u) => u.scheme() == "https" && u.host_str().is_some_and(|host| POST_HOSTS.contains(&host)),
        Err(_) => false,
    }
}

/// `Page.addScriptToEvaluateOnNewDocument`: the script with `page`'s
/// options, in its own world.
pub fn add_script_params(page: PostPage) -> String {
    serde_json::json!({ "source": page_script(page), "worldName": WORLD }).to_string()
}

/// `Page.removeScriptToEvaluateOnNewDocument` for the script added as `id`.
pub fn remove_script_params(id: &str) -> String {
    serde_json::json!({ "identifier": id }).to_string()
}

/// The identifier in the answer to [`add_script_params`].
pub fn script_identifier(answer: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct Added {
        identifier: String,
    }
    serde_json::from_str::<Added>(answer).ok().map(|added| added.identifier).filter(|id| !id.is_empty())
}

/// The main frame's id in an answer of `Page.getFrameTree`.
pub fn main_frame_id(answer: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(answer).ok()?;
    let id = value.get("frameTree")?.get("frame")?.get("id")?.as_str()?;
    (!id.is_empty()).then(|| id.to_string())
}

/// `Page.createIsolatedWorld` for the script's world in frame `frame`: it
/// hands back the world the script runs in (worlds are kept by name).
pub fn world_params(frame: &str) -> String {
    serde_json::json!({ "frameId": frame, "worldName": WORLD }).to_string()
}

/// The context id in an answer of `Page.createIsolatedWorld`.
pub fn world_context(answer: &str) -> Option<i64> {
    let value: serde_json::Value = serde_json::from_str(answer).ok()?;
    value.get("executionContextId")?.as_i64()
}

/// `Runtime.addBinding`: the binding, in the script's world of the
/// document that shows (`context`) and nowhere else.
pub fn binding_params(context: i64) -> String {
    serde_json::json!({ "name": BINDING, "executionContextId": context }).to_string()
}

/// What came of a press, as the button shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressOutcome {
    /// Saved as a new clip.
    Saved,
    /// Already in the clips; nothing was written.
    Already,
    /// Not saved (the status bar says why).
    Failed,
    /// Clip buttons on posts are turned off.
    Off,
}

impl PressOutcome {
    fn id(self) -> &'static str {
        match self {
            PressOutcome::Saved => "saved",
            PressOutcome::Already => "already",
            PressOutcome::Failed => "failed",
            PressOutcome::Off => "off",
        }
    }
}

/// `Runtime.evaluate` that tells press `press` its outcome, in the world
/// the press came from (`context`, from the binding's event). Only numbers
/// and a fixed word go into the expression.
pub fn answer_params(context: i64, press: u32, outcome: PressOutcome) -> String {
    let expression = format!(
        "(() => {{ const answer = globalThis.{ANSWER}; if (typeof answer === 'function') answer({press}, '{}'); }})()",
        outcome.id()
    );
    serde_json::json!({
        "expression": expression,
        "contextId": context,
        "returnByValue": true,
        "silent": true,
    })
    .to_string()
}

/// `Runtime.evaluate` that asks the script in the world `context` how many
/// promoted posts it hid since it was last asked. Only a fixed expression.
pub fn hidden_params(context: i64) -> String {
    let expression =
        format!("(() => {{ const take = globalThis.{HIDDEN}; return typeof take === 'function' ? take() : 0; }})()");
    serde_json::json!({
        "expression": expression,
        "contextId": context,
        "returnByValue": true,
        "silent": true,
    })
    .to_string()
}

/// Most promoted posts one page is said to have hidden; a larger answer is
/// not one the script gives.
pub const MAX_HIDDEN: u32 = 100_000;

/// The number in the answer to [`hidden_params`]: a whole number from 0 to
/// [`MAX_HIDDEN`], else `None`.
pub fn hidden_count(answer: &str) -> Option<u32> {
    let value: serde_json::Value = serde_json::from_str(answer).ok()?;
    let result = value.get("result")?;
    if result.get("type")?.as_str()? != "number" {
        return None;
    }
    let n = result.get("value")?.as_u64()?;
    u32::try_from(n).ok().filter(|n| *n <= MAX_HIDDEN)
}

/// A press of a post's Clip button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostPress {
    /// The world the press came from, to answer in.
    pub context: i64,
    /// The press's number in that page.
    pub press: u32,
    /// What the post showed, as the page sent it (JSON, at most
    /// [`MAX_PRESS_BYTES`]). Untrusted data.
    pub json: String,
    /// The page's address when the press arrived, from WebView2.
    pub page_url: String,
    /// Unix time in milliseconds.
    pub pressed_at_ms: u64,
}

/// Why a binding event was not taken as a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallRefusal {
    /// Not the event's shape.
    Unreadable,
    /// A binding other than [`BINDING`].
    OtherBinding,
    /// Longer than [`MAX_PRESS_BYTES`].
    TooBig,
    /// The payload is not a press (no press number).
    NotAPress,
}

/// Reads the parameters of a `Runtime.bindingCalled` event: the world it
/// came from, the press number and the payload. Only calls of [`BINDING`]
/// with a JSON object of at most [`MAX_PRESS_BYTES`] that carries a press
/// number `n` are taken.
pub fn read_binding_call(params: &str) -> Result<(i64, u32, String), CallRefusal> {
    #[derive(Deserialize)]
    struct Called {
        name: String,
        payload: String,
        #[serde(rename = "executionContextId")]
        context: i64,
    }
    #[derive(Deserialize)]
    struct Press {
        n: u32,
    }
    // A payload of the largest size, escaped twice over, and the rest.
    if params.len() > MAX_PRESS_BYTES * 2 + 4096 {
        return Err(CallRefusal::TooBig);
    }
    let called: Called = serde_json::from_str(params).map_err(|_| CallRefusal::Unreadable)?;
    if called.name != BINDING {
        return Err(CallRefusal::OtherBinding);
    }
    if called.payload.len() > MAX_PRESS_BYTES {
        return Err(CallRefusal::TooBig);
    }
    let press: Press = serde_json::from_str(&called.payload).map_err(|_| CallRefusal::NotAPress)?;
    Ok((called.context, press.n, called.payload))
}

/// Takes no more presses than a person makes: at most [`FloodGate::MAX`]
/// in any [`FloodGate::WINDOW_MS`]. What comes faster is refused.
#[derive(Clone, Debug, Default)]
pub struct FloodGate {
    taken: VecDeque<u64>,
}

impl FloodGate {
    pub const MAX: usize = 3;
    pub const WINDOW_MS: u64 = 1000;

    /// Whether a press at `now_ms` is taken (and counted).
    pub fn allow(&mut self, now_ms: u64) -> bool {
        while self.taken.front().is_some_and(|&at| now_ms.saturating_sub(at) >= Self::WINDOW_MS || at > now_ms) {
            self.taken.pop_front();
        }
        if self.taken.len() >= Self::MAX {
            return false;
        }
        self.taken.push_back(now_ms);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_is_its_options_and_the_files_in_one_function() {
        let page = PostPage { clip: true, hide_ads: false, score: true };
        let expected = format!(
            "(() => {{\n'use strict';\nconst OPTIONS = Object.freeze({{ clip: true, ads: false, score: true }});\n{}\n{}\n{}\n}})();",
            include_str!("post_clip/core.js"),
            include_str!("post_clip/x.js"),
            include_str!("post_clip/start.js")
        );
        assert_eq!(page_script(page), expected);
        let off = page_script(PostPage::default());
        assert!(off.contains("const OPTIONS = Object.freeze({ clip: false, ads: false, score: false });"));
        assert!(!PostPage::default().any());
        for page in [
            PostPage { clip: true, ..PostPage::default() },
            PostPage { hide_ads: true, ..PostPage::default() },
            PostPage { score: true, ..PostPage::default() },
        ] {
            assert!(page.any(), "{page:?}");
        }
        // The names the script uses are the ones the host uses.
        assert!(PAGE_BODY.contains(&format!("const BINDING = '{BINDING}';")));
        assert!(PAGE_BODY.contains(&format!("const ANSWER = '{ANSWER}';")));
        assert!(PAGE_BODY.contains(&format!("const HIDDEN = '{HIDDEN}';")));
        assert!(PAGE_BODY.contains("const MAX_TEXT = 25000;"));
        // Each option is read where it acts.
        for option in ["OPTIONS.clip", "OPTIONS.ads", "OPTIONS.score"] {
            assert!(PAGE_BODY.contains(option), "{option}");
        }
    }

    #[test]
    fn the_hidden_count_is_asked_in_the_world_and_read_as_a_number() {
        let params: serde_json::Value = serde_json::from_str(&hidden_params(7)).unwrap();
        assert_eq!(params["contextId"], 7);
        assert_eq!(
            params["expression"],
            "(() => { const take = globalThis.__webPanePostClipHidden; return typeof take === 'function' ? take() : 0; })()"
        );
        assert_eq!(hidden_count(r#"{"result":{"type":"number","value":3,"description":"3"}}"#), Some(3));
        assert_eq!(hidden_count(r#"{"result":{"type":"number","value":0}}"#), Some(0));
        for bad in [
            "",
            "{}",
            r#"{"result":{"type":"string","value":"3"}}"#,
            r#"{"result":{"type":"number","value":-1}}"#,
            r#"{"result":{"type":"number","value":1.5}}"#,
            r#"{"result":{"type":"number","value":100001}}"#,
            r#"{"exceptionDetails":{"text":"x"}}"#,
        ] {
            assert_eq!(hidden_count(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_script_only_reads_and_adds_its_button() {
        // What would change the page, press anything on it, send something
        // or read what is not on it: none of it is in the script.
        let forbidden = [
            "fetch(", "XMLHttpRequest", "sendBeacon", "WebSocket", "EventSource", "document.cookie", "localStorage",
            "sessionStorage", "indexedDB", "postMessage", ".submit(", ".click(", "innerHTML", "outerHTML",
            "insertAdjacent", "document.write", "location.assign", "location.replace", "location.href =",
            "window.open", "eval(", "Function(", "import(", "setInterval", ".focus(", "scrollTo", "scrollBy",
            "scrollIntoView", ".play(", "dispatchEvent", "execCommand", "navigator.", "Worker(", "history.",
            "requestSubmit", ".remove(", "removeChild", "replaceWith", "replaceChildren", "insertBefore",
            "chrome.", "mode: 'open'",
        ];
        for word in forbidden {
            assert!(!PAGE_BODY.contains(word), "the post script uses {word}");
        }
        // A promoted post is hidden by its style, and only so.
        assert_eq!(PAGE_BODY.matches(".style.setProperty('display', 'none', 'important')").count(), 1);
        assert_eq!(PAGE_BODY.matches(".style.removeProperty('display')").count(), 1);
        // Its one element lives in a closed shadow root, and only a real
        // press sends anything.
        assert!(PAGE_BODY.contains("attachShadow({ mode: 'closed' })"));
        assert!(PAGE_BODY.contains("if (!event.isTrusted) return;"));
        assert_eq!(PAGE_BODY.matches("send(JSON.stringify(data))").count(), 1);
        // One box in every state: no word in the row that would widen it
        // and push the site's counts together.
        assert!(PAGE_BODY.contains("width:34px;height:34px;padding:0;"));
        assert!(!PAGE_BODY.contains("textContent = 'Clipped'"));
        // The score has one width whatever its value.
        assert!(PAGE_BODY.contains("width:46px;height:34px;"));
    }

    #[test]
    fn the_calls_name_the_world_and_the_binding() {
        let page = PostPage { clip: true, hide_ads: true, score: false };
        let added: serde_json::Value = serde_json::from_str(&add_script_params(page)).unwrap();
        assert_eq!(added["source"], page_script(page));
        assert_eq!(added["worldName"], WORLD);
        // The binding goes to the one context of the script's world, never
        // to every world of the page.
        let tree = r#"{"frameTree":{"frame":{"id":"F1","loaderId":"L","url":"https://x.com/home"},"childFrames":[]}}"#;
        assert_eq!(main_frame_id(tree).as_deref(), Some("F1"));
        for bad in ["", "{}", r#"{"frameTree":{"frame":{"id":""}}}"#, r#"{"frameTree":{"frame":{"id":3}}}"#] {
            assert_eq!(main_frame_id(bad), None, "{bad}");
        }
        let world: serde_json::Value = serde_json::from_str(&world_params("F1")).unwrap();
        assert_eq!((world["frameId"].as_str(), world["worldName"].as_str()), (Some("F1"), Some(WORLD)));
        assert!(world.get("grantUniveralAccess").is_none());
        assert_eq!(world_context(r#"{"executionContextId":12}"#), Some(12));
        assert_eq!(world_context(r#"{"executionContextId":"12"}"#), None);
        let binding: serde_json::Value = serde_json::from_str(&binding_params(12)).unwrap();
        assert_eq!(binding["name"], BINDING);
        assert_eq!(binding["executionContextId"], 12);
        assert!(binding.get("executionContextName").is_none());
        assert_eq!(script_identifier(r#"{"identifier":"7"}"#).as_deref(), Some("7"));
        for bad in ["", "{}", r#"{"identifier":""}"#, r#"{"identifier":7}"#, "nope"] {
            assert_eq!(script_identifier(bad), None, "{bad}");
        }
        let removed: serde_json::Value = serde_json::from_str(&remove_script_params("7")).unwrap();
        assert_eq!(removed["identifier"], "7");
    }

    #[test]
    fn an_answer_goes_to_the_world_of_the_press_with_numbers_only() {
        let params: serde_json::Value = serde_json::from_str(&answer_params(41, 3, PressOutcome::Already)).unwrap();
        assert_eq!(params["contextId"], 41);
        assert_eq!(
            params["expression"],
            "(() => { const answer = globalThis.__webPanePostClipAnswer; if (typeof answer === 'function') answer(3, 'already'); })()"
        );
        for outcome in [PressOutcome::Saved, PressOutcome::Already, PressOutcome::Failed, PressOutcome::Off] {
            assert!(PAGE_BODY.contains(&format!("'{}'", outcome.id())), "{outcome:?}");
        }
    }

    #[test]
    fn only_a_call_of_the_binding_with_a_press_is_taken() {
        let event = |name: &str, payload: &str| {
            serde_json::json!({ "name": name, "payload": payload, "executionContextId": 9 }).to_string()
        };
        let press = r#"{"v":1,"site":"x","n":4,"url":"https://x.com/a/status/1"}"#;
        assert_eq!(read_binding_call(&event(BINDING, press)), Ok((9, 4, press.to_string())));
        assert_eq!(read_binding_call(&event("other", press)), Err(CallRefusal::OtherBinding));
        for payload in ["", "not json", "[]", r#"{"n":-1}"#, r#"{"n":1.5}"#, r#"{"n":"4"}"#, r#"{"site":"x"}"#] {
            assert_eq!(read_binding_call(&event(BINDING, payload)), Err(CallRefusal::NotAPress), "{payload}");
        }
        for params in ["", "{}", "[]", r#"{"name":"webPanePostClip","payload":5,"executionContextId":1}"#] {
            assert_eq!(read_binding_call(params), Err(CallRefusal::Unreadable), "{params}");
        }
        let big = format!(r#"{{"n":1,"text":"{}"}}"#, "x".repeat(MAX_PRESS_BYTES));
        assert_eq!(read_binding_call(&event(BINDING, &big)), Err(CallRefusal::TooBig));
        let huge = format!(r#"{{"n":1,"text":"{}"}}"#, "\\u0001".repeat(MAX_PRESS_BYTES));
        assert_eq!(read_binding_call(&event(BINDING, &huge)), Err(CallRefusal::TooBig));
    }

    #[test]
    fn a_flood_of_presses_is_cut_off() {
        let mut gate = FloodGate::default();
        // A person: one press now and then.
        for at in [0, 600, 1200, 1800, 5000] {
            assert!(gate.allow(at), "{at}");
        }
        // Many in one second: the first three are taken.
        let mut gate = FloodGate::default();
        let taken = (0..50).filter(|i| gate.allow(10_000 + i * 10)).count();
        assert_eq!(taken, FloodGate::MAX);
        // A second later it takes presses again.
        assert!(!gate.allow(10_900));
        assert!(gate.allow(11_000));
        // A clock that went back does not lock it.
        let mut gate = FloodGate::default();
        for at in [5_000, 5_001, 5_002] {
            assert!(gate.allow(at));
        }
        assert!(gate.allow(100));
    }

    #[test]
    fn only_x_pages_get_the_script() {
        for url in ["https://x.com/home", "https://twitter.com/a/status/1", "https://mobile.x.com/", "https://www.x.com/"] {
            assert!(is_post_site(url), "{url}");
        }
        for url in [
            "http://x.com/", "https://x.com.example/", "https://evilx.com/", "https://example.com/x.com",
            "https://pbs.twimg.com/media/a", "about:blank", "", "x.com",
        ] {
            assert!(!is_post_site(url), "{url}");
        }
    }
}
