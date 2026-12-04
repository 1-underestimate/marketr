//! What the Log says when WebView2 suspends a page that is not on screen,
//! or refuses to: one line each, naming the page by its site and nothing
//! more of its address. Pure, tested without a window.

use std::time::Duration;

/// Which page it was, as far as the Log says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestingPage<'a> {
    /// A web page, by its site (`youtube.com`).
    Site(&'a str),
    /// A file of the open folder shown in a preview.
    File,
    /// A page without a site (a new tab, an error page).
    Unnamed,
}

impl RestingPage<'_> {
    fn name(&self) -> String {
        match self {
            RestingPage::Site(site) => format!("A hidden page ({site})"),
            RestingPage::File => "A hidden file preview".into(),
            RestingPage::Unnamed => "A hidden page".into(),
        }
    }
}

/// The answer to a suspend, with what the app knows around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SuspendAnswer<'a> {
    /// `Ok(true)` suspended, `Ok(false)` refused, `Err` the call failed.
    pub result: Result<bool, &'a str>,
    /// Refusals in a row so far (the refusal answered here included).
    pub refusals: u32,
    /// The page was playing sound when the answer came.
    pub playing_sound: bool,
    /// When the next try is, after a refusal (`None`: it is on screen again).
    pub next_try: Option<Duration>,
}

/// The Log line for one answer.
pub fn suspend_line(page: RestingPage<'_>, answer: SuspendAnswer<'_>) -> String {
    let name = page.name();
    let refused = |why: String| match answer.next_try {
        Some(wait) => format!(
            "{name} was not suspended: {why}. Its memory target stays low; trying again in {}.",
            wait_text(wait)
        ),
        None => format!("{name} was not suspended: {why}. It is on screen again."),
    };
    match answer.result {
        Ok(true) => match answer.refusals {
            0 => format!("{name} was suspended to free its memory."),
            1 => format!("{name} was suspended to free its memory, after 1 refusal."),
            n => format!("{name} was suspended to free its memory, after {n} refusals."),
        },
        Ok(false) if answer.playing_sound => refused("it is playing sound".into()),
        Ok(false) => refused("WebView2 gave no reason".into()),
        Err(error) => refused(format!("WebView2 said {}", error.trim().trim_end_matches('.'))),
    }
}

/// A wait as people say it: seconds under a minute and a half, else
/// minutes.
fn wait_text(wait: Duration) -> String {
    let secs = wait.as_secs_f64().round() as u64;
    if secs < 90 {
        format!("{secs} s")
    } else {
        format!("{} min", (secs as f64 / 60.).round() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(result: Result<bool, &str>) -> SuspendAnswer<'_> {
        SuspendAnswer { result, refusals: 0, playing_sound: false, next_try: None }
    }

    #[test]
    fn suspended_pages_are_named_by_their_site() {
        assert_eq!(
            suspend_line(RestingPage::Site("youtube.com"), answer(Ok(true))),
            "A hidden page (youtube.com) was suspended to free its memory."
        );
        assert_eq!(
            suspend_line(RestingPage::File, SuspendAnswer { refusals: 2, ..answer(Ok(true)) }),
            "A hidden file preview was suspended to free its memory, after 2 refusals."
        );
        assert_eq!(
            suspend_line(RestingPage::Unnamed, SuspendAnswer { refusals: 1, ..answer(Ok(true)) }),
            "A hidden page was suspended to free its memory, after 1 refusal."
        );
    }

    #[test]
    fn refusals_say_why_and_when_the_next_try_is() {
        let sound = SuspendAnswer {
            refusals: 1,
            playing_sound: true,
            next_try: Some(Duration::from_secs(30)),
            ..answer(Ok(false))
        };
        assert_eq!(
            suspend_line(RestingPage::Site("tiktok.com"), sound),
            "A hidden page (tiktok.com) was not suspended: it is playing sound. Its memory target stays low; \
             trying again in 30 s."
        );
        let unknown = SuspendAnswer { next_try: Some(Duration::from_secs(600)), ..answer(Ok(false)) };
        assert_eq!(
            suspend_line(RestingPage::Site("x.com"), unknown),
            "A hidden page (x.com) was not suspended: WebView2 gave no reason. Its memory target stays low; \
             trying again in 10 min."
        );
        assert_eq!(
            suspend_line(RestingPage::Site("x.com"), answer(Err("The group or resource is not in the correct state. "))),
            "A hidden page (x.com) was not suspended: WebView2 said The group or resource is not in the correct \
             state. It is on screen again."
        );
    }

    #[test]
    fn waits_read_as_seconds_or_minutes() {
        assert_eq!(wait_text(Duration::from_secs(30)), "30 s");
        assert_eq!(wait_text(Duration::from_millis(59_600)), "60 s");
        assert_eq!(wait_text(Duration::from_secs(120)), "2 min");
        assert_eq!(wait_text(Duration::from_secs(299)), "5 min");
    }
}
