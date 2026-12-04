//! What the files placed on a board show: a note card's title, site and
//! first lines, and the size an image is placed at. Pure, tested without a
//! window.

use std::ops::Range;

use app_core::Clip;

/// Lines of a note a card shows at most, and characters of each.
const CARD_LINES: usize = 4;
const LINE_CHARS: usize = 160;

/// What a note card shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Face {
    pub title: String,
    /// The site a clipped page is from (`example.com`).
    pub site: Option<String>,
    /// The first lines of the note, without Markdown marks.
    pub lines: Vec<String>,
    /// The note is not in the folder (any more).
    pub missing: bool,
}

/// The note's file name without its extension: the title of a note that
/// has none, or is not there.
fn stem(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    if stem.is_empty() { name } else { stem }.to_string()
}

/// The face of the card for the note at `path`: its title and text, and
/// where its frontmatter is (see `ParsedNote::frontmatter`); `None` when
/// the folder has no such note.
pub fn face(path: &str, note: Option<(&str, &str, Option<Range<usize>>)>) -> Face {
    let Some((title, text, frontmatter)) = note else {
        return Face {
            title: stem(path),
            missing: true,
            ..Face::default()
        };
    };
    let title = if title.trim().is_empty() { stem(path) } else { title.trim().to_string() };
    let body = frontmatter
        .and_then(|range| text.get(range.end..))
        .unwrap_or(text);
    let lines = body
        .lines()
        .map(plain)
        .filter(|line| !line.is_empty())
        // The heading that is the title already shows.
        .filter(|line| line != &title)
        .take(CARD_LINES)
        .map(|line| line.chars().take(LINE_CHARS).collect())
        .collect();
    let site = Clip::from_markdown(text).and_then(|clip| site(&clip.url));
    Face {
        title,
        site,
        lines,
        missing: false,
    }
}

/// A line without the marks of a heading, a quote, a list item or a task,
/// and with a link shown as its text.
fn plain(line: &str) -> String {
    let mut line = line.trim();
    for mark in ["#", ">"] {
        while let Some(rest) = line.strip_prefix(mark) {
            line = rest;
        }
        line = line.trim_start();
    }
    for mark in ["- [ ] ", "- [x] ", "- ", "* ", "+ "] {
        if let Some(rest) = line.strip_prefix(mark) {
            line = rest.trim_start();
            break;
        }
    }
    links_as_text(line)
}

/// `[text](address)` as `text`; everything else as it is.
fn links_as_text(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let Some(close) = after.find("](") else { break };
        let Some(end) = after[close + 2..].find(')') else { break };
        out.push_str(&rest[..open]);
        out.push_str(&after[..close]);
        rest = &after[close + 2 + end + 1..];
    }
    out.push_str(rest);
    out.trim().to_string()
}

/// The site of a web address: its host without `www.`.
pub fn site(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?.split(':').next()?;
    let host = host.strip_prefix("www.").unwrap_or(host);
    (!host.is_empty()).then(|| host.to_string())
}

/// The size an image of `natural` pixels is placed at on a board: as it
/// is, or smaller so it fits in `room` (board units), its proportions kept.
pub fn placed_size(natural: (f32, f32), room: (f32, f32)) -> (f32, f32) {
    let (width, height) = natural;
    if !(width > 0. && height > 0.) {
        return room;
    }
    let scale = (room.0 / width).min(room.1 / height).min(1.);
    let scale = if scale.is_finite() && scale > 0. { scale } else { 1. };
    (width * scale, height * scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_shows_the_title_and_the_first_lines_without_marks() {
        let text = "---\ntags: [a]\n---\n\n# Plan\n\n- [ ] Call **Ann**\n> quoted\n\n## Next\n* see [the page](https://x.com/a) now\n5\n6\n";
        let face = face("notes/plan.md", Some(("Plan", text, Some(0..18))));
        assert_eq!(face.title, "Plan");
        assert_eq!(face.lines, ["Call **Ann**", "quoted", "Next", "see the page now"]);
        assert_eq!(face.site, None);
        assert!(!face.missing);
    }

    #[test]
    fn a_clip_shows_its_site() {
        let clip = "---\ntype: clip\nurl: \"https://www.example.com/a/b?c\"\ntitle: \"A page\"\nclipped: 2026-12-02T10:00:00+09:00\n---\n\n# A page\n\n> The part I chose.\n\n[A page](https://www.example.com/a/b?c)\n";
        let end = clip.find("---\n\n").unwrap() + 4;
        let face = face("clips/2026-12-02 A page.md", Some(("A page", clip, Some(0..end))));
        assert_eq!(face.site.as_deref(), Some("example.com"));
        // The link to the page has the title as its text: shown once.
        assert_eq!(face.lines, ["The part I chose."]);
    }

    #[test]
    fn a_clipped_post_shows_its_site_and_its_text() {
        // A post's note has two more keys and more below its quote; the
        // card reads it as any clip.
        let json = r#"{"site":"x","n":1,"url":"https://x.com/alice/status/42","name":"Alice",
            "text":"Line one\nline two","images":["https://pbs.twimg.com/media/A"],"counts":{"likes":3}}"#;
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_795_936_320);
        let note = app_core::PostClip::from_page(json, at, 540).unwrap().to_markdown();
        let end = note.find("---\n\n").unwrap() + 4;
        let face = face("clips/2026-11-29 Alice (@alice) Line one.md", Some(("Alice (@alice): Line one", &note, Some(0..end))));
        assert_eq!(face.site.as_deref(), Some("x.com"));
        assert_eq!(face.lines, ["Line one", "line two", "Pictures:", "Picture 1"]);
    }

    #[test]
    fn a_missing_or_untitled_note_shows_its_file_name() {
        let missing = face("clips/2026-12-02 Gone.md", None);
        assert_eq!((missing.title.as_str(), missing.missing), ("2026-12-02 Gone", true));
        assert_eq!(face("a/.md", None).title, ".md");
        let untitled = face("a/b.md", Some(("  ", "text", None)));
        assert_eq!((untitled.title.as_str(), untitled.lines[0].as_str()), ("b", "text"));
        // A long line is cut.
        let long = "x".repeat(500);
        assert_eq!(face("a.md", Some(("t", &long, None))).lines[0].chars().count(), LINE_CHARS);
    }

    #[test]
    fn sites_come_from_web_addresses() {
        assert_eq!(site("https://www.example.com/x").as_deref(), Some("example.com"));
        assert_eq!(site("http://user@host.org:8080?q").as_deref(), Some("host.org"));
        assert_eq!(site("example.com"), None);
        assert_eq!(site("https:///x"), None);
    }

    #[test]
    fn links_show_their_text() {
        assert_eq!(links_as_text("a [b](c) d [e](f)"), "a b d e");
        assert_eq!(links_as_text("[unclosed](x"), "[unclosed](x");
        assert_eq!(links_as_text("[x] y"), "[x] y");
    }

    #[test]
    fn an_image_is_placed_as_it_is_or_smaller_to_fit() {
        assert_eq!(placed_size((200., 100.), (600., 400.)), (200., 100.));
        assert_eq!(placed_size((1920., 1080.), (480., 480.)), (480., 270.));
        assert_eq!(placed_size((100., 1000.), (480., 480.)), (48., 480.));
        // Without a size of its own, it takes the room.
        assert_eq!(placed_size((0., 0.), (300., 200.)), (300., 200.));
    }
}
