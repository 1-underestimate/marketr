//! The guide inside the app: the pages of `docs/guide/`, compiled into the
//! program, so the guide always matches the build and needs no network and
//! no folder. Which pages, in what order and under what titles is one table
//! (`PAGES`); a test holds it to the folder.
//!
//! Also what the Guide view needs to show a page: its text in a language
//! (or in the other one, said so, when it is written in only that), its
//! pictures left out for their alt text, the headings a link can point at,
//! and what a link in a page asks for. Pure, tested without a window.

use std::collections::HashMap;
use std::ops::Range;

use serde::Serialize;

/// A language the guide is written in. Saved as the reader's choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    En,
    Ja,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Ja];

    /// Stable name, as the saved layout writes it.
    pub fn id(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ja => "ja",
        }
    }

    pub fn from_id(id: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|lang| lang.id() == id)
    }

    /// As the view's switch names it, in the language itself.
    pub fn label(self) -> &'static str {
        match self {
            Lang::En => "EN",
            Lang::Ja => "日本語",
        }
    }

    pub fn other(self) -> Lang {
        match self {
            Lang::En => Lang::Ja,
            Lang::Ja => Lang::En,
        }
    }

    /// The end of its files' names: `usage.md`, `usage.ja.md`.
    fn suffix(self) -> &'static str {
        match self {
            Lang::En => ".md",
            Lang::Ja => ".ja.md",
        }
    }

    fn index(self) -> usize {
        match self {
            Lang::En => 0,
            Lang::Ja => 1,
        }
    }
}

/// One page of the guide: a file of `docs/guide/` in each language it is
/// written in.
pub struct Page {
    /// The file's name without its ending (`usage` for `usage.md`).
    pub id: &'static str,
    /// The title the list shows, in English and in Japanese.
    title: [&'static str; 2],
    /// The text in English and in Japanese; `None` where there is no file.
    text: [Option<&'static str>; 2],
}

impl Page {
    pub fn title(&self, lang: Lang) -> &'static str {
        self.title[lang.index()]
    }

    pub fn text(&self, lang: Lang) -> Option<&'static str> {
        self.text[lang.index()]
    }

    /// The name of its file in `lang`.
    pub fn file(&self, lang: Lang) -> String {
        format!("{}{}", self.id, lang.suffix())
    }
}

/// A file of `docs/guide/`, compiled in.
macro_rules! guide_file {
    ($name:literal) => {
        include_str!(concat!("../../../docs/guide/", $name))
    };
}

/// The pages, in the order the view lists them. Every file of `docs/guide/`
/// is here and every file named here is there (the test
/// `the_table_matches_the_folder`).
pub const PAGES: [Page; 5] = [
    Page {
        id: "getting-started",
        title: ["Getting started", "はじめる"],
        text: [Some(guide_file!("getting-started.md")), Some(guide_file!("getting-started.ja.md"))],
    },
    Page {
        id: "usage",
        title: ["Usage", "使い方"],
        text: [Some(guide_file!("usage.md")), Some(guide_file!("usage.ja.md"))],
    },
    Page {
        id: "postiz",
        title: ["Posting with Postiz", "Postiz で投稿する"],
        text: [Some(guide_file!("postiz.md")), Some(guide_file!("postiz.ja.md"))],
    },
    Page {
        id: "shortcuts",
        title: ["Keys", "キーの一覧"],
        text: [Some(guide_file!("shortcuts.md")), Some(guide_file!("shortcuts.ja.md"))],
    },
    Page {
        id: "files",
        title: ["Folders and files", "フォルダとファイル"],
        text: [Some(guide_file!("files.md")), Some(guide_file!("files.ja.md"))],
    },
];

/// How many pages a Guide pane keeps to go back to; the oldest go first.
pub const HISTORY: usize = 20;

/// The position in `PAGES` of the page with this id.
pub fn page_index(id: &str) -> Option<usize> {
    PAGES.iter().position(|page| page.id == id)
}

/// Where the app opens the guide from the place a question comes up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Settings > Posting: how to connect Postiz.
    Postiz,
    /// Convert / Compress without ffmpeg: how to get it.
    Convert,
}

impl Place {
    /// The page it opens.
    pub fn page(self) -> usize {
        let id = match self {
            Place::Postiz => "postiz",
            Place::Convert => "usage",
        };
        page_index(id).unwrap_or(0)
    }

    /// The heading it opens at, on the page as shown in `lang`.
    pub fn heading(self, lang: Lang) -> Option<&'static str> {
        match (self, lang) {
            (Place::Postiz, _) => None,
            (Place::Convert, Lang::En) => Some("convert--compress"),
            (Place::Convert, Lang::Ja) => Some("変換と圧縮convert--compress"),
        }
    }
}

/// A page as the view shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// The language of `text`.
    pub lang: Lang,
    /// Whether the page is shown in the other language than the one asked
    /// for, which it is not written in.
    pub fallback: bool,
    /// The Markdown to render: the file, with pictures as their alt text.
    pub text: String,
}

/// `page` in `wanted`, or in the other language when it is written only in
/// that one.
pub fn shown(page: &Page, wanted: Lang) -> Shown {
    let (lang, fallback, text) = match (page.text(wanted), page.text(wanted.other())) {
        (Some(text), _) => (wanted, false, text),
        (None, Some(text)) => (wanted.other(), true, text),
        (None, None) => (wanted, false, ""),
    };
    Shown {
        lang,
        fallback,
        text: without_pictures(text),
    }
}

/// The line over a page shown in the other language, in the language that
/// was asked for.
pub fn fallback_line(wanted: Lang) -> &'static str {
    match wanted {
        Lang::En => "This page is not written in English yet. It is shown in Japanese.",
        Lang::Ja => "このページの日本語版はまだありません。英語で表示しています。",
    }
}

/// What a link in a page asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// Another page of the guide (or the same one), in the language of the
    /// file it names, at a heading if it names one.
    Page {
        page: usize,
        lang: Lang,
        heading: Option<String>,
    },
    /// A heading of the page that shows.
    Heading(String),
    /// A web page, opened in a Browser pane when pressed.
    Web(String),
    /// Nothing the view opens (a file of the repository, another scheme):
    /// drawn as plain text.
    Plain,
}

/// What the link with the address `url` asks for.
pub fn link(url: &str) -> Link {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return Link::Web(url.to_string());
    }
    if let Some(fragment) = url.strip_prefix('#') {
        let heading = decode(fragment);
        return if heading.is_empty() { Link::Plain } else { Link::Heading(heading) };
    }
    if has_scheme(url) {
        return Link::Plain;
    }
    let (path, fragment) = match url.split_once('#') {
        Some((path, fragment)) => (path, Some(fragment)),
        None => (url, None),
    };
    let path = decode(path.trim_start_matches("./"));
    // A guide page links to another by its name alone (`usage.md`); a path
    // with a folder in it is some other file of the repository.
    if path.contains(['/', '\\']) {
        return Link::Plain;
    }
    for (index, page) in PAGES.iter().enumerate() {
        for lang in Lang::ALL {
            if path == page.file(lang) {
                return Link::Page {
                    page: index,
                    lang,
                    heading: fragment.map(decode).filter(|heading| !heading.is_empty()),
                };
            }
        }
    }
    Link::Plain
}

/// Whether `url` starts with a scheme (`mailto:`, `file:`, `C:`).
fn has_scheme(url: &str) -> bool {
    let Some((scheme, _)) = url.split_once(':') else {
        return false;
    };
    !scheme.is_empty()
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// Undoes percent-encoding; what is not a valid escape stays as written.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |at: usize| bytes.get(at).and_then(|byte| (*byte as char).to_digit(16));
        match (bytes[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                i += 3;
            }
            (byte, _, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The name a link gives a heading, as GitHub makes it: lower case, spaces
/// as `-`, punctuation and symbols left out (full-width brackets too),
/// letters of any script kept.
pub fn slug(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    for c in title.trim().chars() {
        if c == ' ' {
            out.push('-');
        } else if c.is_alphanumeric() || c == '-' || c == '_' {
            out.extend(c.to_lowercase());
        }
    }
    out
}

/// The opening of a fenced code block on this line: its character and how
/// many of it.
fn fence_of(line: &str) -> Option<(char, usize)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let mark = rest.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let count = rest.chars().take_while(|c| *c == mark).count();
    (count >= 3).then_some((mark, count))
}

/// Whether `line` closes the block `open` opened: the same character, at
/// least as many, and nothing after them.
fn closes(line: &str, open: (char, usize)) -> bool {
    let trimmed = line.trim();
    let count = trimmed.chars().take_while(|c| *c == open.0).count();
    count >= open.1 && trimmed.chars().all(|c| c == open.0)
}

/// Lines of `text` with their start, each told whether it is inside a
/// fenced code block (the fences themselves count as inside).
fn lines(text: &str) -> Vec<(usize, &str, bool)> {
    let mut out = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let body = line.trim_end_matches(['\n', '\r']);
        match fence {
            Some(open) => {
                if closes(body, open) {
                    fence = None;
                }
                out.push((start, line, true));
            }
            None => match fence_of(body) {
                Some(open) => {
                    fence = Some(open);
                    out.push((start, line, true));
                }
                None => out.push((start, line, false)),
            },
        }
    }
    out
}

/// The title of an ATX heading line (`## Title ##`), if it is one.
fn heading_title(line: &str) -> Option<&str> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let level = rest.chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let after = &rest[level..];
    if !after.is_empty() && !after.starts_with([' ', '\t']) {
        return None;
    }
    let title = after.trim();
    // A closing run of `#` after a space is not part of the title.
    let without = title.trim_end_matches('#');
    let title = if without.is_empty() || without.ends_with([' ', '\t']) { without.trim_end() } else { title };
    Some(title)
}

/// Every heading of `text` outside code blocks: the name a link gives it
/// (repeated names get `-1`, `-2`, as GitHub numbers them) and where its
/// line is in `text`.
pub fn headings(text: &str) -> Vec<(String, Range<usize>)> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut out = Vec::new();
    for (start, line, in_code) in lines(text) {
        if in_code {
            continue;
        }
        let body = line.trim_end_matches(['\n', '\r']);
        let Some(title) = heading_title(body) else {
            continue;
        };
        let base = slug(title);
        let count = seen.entry(base.clone()).or_insert(0);
        let name = if *count == 0 { base } else { format!("{base}-{count}") };
        *count += 1;
        out.push((name, start..start + body.len()));
    }
    out
}

/// Where the heading a link names `name` is in `text`.
pub fn heading_range(text: &str, name: &str) -> Option<Range<usize>> {
    headings(text).into_iter().find(|(found, _)| found == name).map(|(_, range)| range)
}

/// `text` with each picture (`![alt](file)`) outside code replaced by its
/// alt text in italics: the view shows no pictures yet.
pub fn without_pictures(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (_, line, in_code) in lines(text) {
        if in_code {
            out.push_str(line);
        } else {
            replace_pictures(line, &mut out);
        }
    }
    out
}

/// Copies `line` to `out` with its pictures as their alt text, leaving code
/// spans and escaped characters as they are.
fn replace_pictures(line: &str, out: &mut String) {
    let bytes = line.as_bytes();
    let (mut at, mut copied) = (0, 0);
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'`' => {
                let run = bytes[at..].iter().take_while(|byte| **byte == b'`').count();
                at = code_span_end(bytes, at, run).unwrap_or(at + run);
            }
            b'!' if bytes.get(at + 1) == Some(&b'[') => match picture_at(line, at) {
                Some((alt, end)) => {
                    out.push_str(&line[copied..at]);
                    out.push_str(&alt_text(alt));
                    at = end;
                    copied = end;
                }
                None => at += 1,
            },
            _ => at += 1,
        }
    }
    out.push_str(&line[copied..]);
}

/// Where the code span opened by `run` backticks at `start` ends: just past
/// the next run of exactly as many.
fn code_span_end(bytes: &[u8], start: usize, run: usize) -> Option<usize> {
    let mut at = start + run;
    while at < bytes.len() {
        if bytes[at] == b'`' {
            let found = bytes[at..].iter().take_while(|byte| **byte == b'`').count();
            if found == run {
                return Some(at + found);
            }
            at += found;
        } else {
            at += 1;
        }
    }
    None
}

/// The picture at `at` (`![alt](file)`): its alt text and the end of it.
fn picture_at(line: &str, at: usize) -> Option<(&str, usize)> {
    let alt_start = at + 2;
    let close = line[alt_start..].find(']')? + alt_start;
    let rest = line[close + 1..].strip_prefix('(')?;
    let end = close + 2 + rest.find(')')? + 1;
    Some((&line[alt_start..close], end))
}

/// A picture's alt text as the page shows it: in italics, with what would
/// read as Markdown escaped. Nothing for a picture without one.
fn alt_text(alt: &str) -> String {
    let alt = alt.trim();
    if alt.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(alt.len() + 2);
    out.push('*');
    for c in alt.chars() {
        if matches!(c, '\\' | '*' | '_' | '[' | ']' | '`' | '<') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('*');
    out
}

/// The language of the system's user interface: Japanese when it is
/// Japanese, English otherwise. What the guide shows until the reader
/// chooses.
pub fn system_lang() -> Lang {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            safe fn GetUserDefaultUILanguage() -> u16;
        }
        lang_of(GetUserDefaultUILanguage())
    }
    #[cfg(not(windows))]
    {
        Lang::En
    }
}

/// The guide's language for a Windows language id: its primary language
/// is the low ten bits, Japanese is 0x11.
pub fn lang_of(language_id: u16) -> Lang {
    const LANG_JAPANESE: u16 = 0x11;
    if language_id & 0x3ff == LANG_JAPANESE { Lang::Ja } else { Lang::En }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn folder() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide")
    }

    #[test]
    fn the_table_matches_the_folder() {
        let on_disk: BTreeSet<String> = std::fs::read_dir(folder())
            .unwrap()
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| name.ends_with(".md"))
            .collect();
        let mut in_table = BTreeSet::new();
        for page in &PAGES {
            for lang in Lang::ALL {
                if let Some(text) = page.text(lang) {
                    let name = page.file(lang);
                    // What is compiled in is that very file.
                    let file = std::fs::read_to_string(folder().join(&name)).unwrap_or_default();
                    assert_eq!(text, file, "{name}");
                    assert!(in_table.insert(name.clone()), "{name} twice");
                }
            }
        }
        let missing: Vec<&String> = on_disk.difference(&in_table).collect();
        assert!(missing.is_empty(), "files of docs/guide/ missing from PAGES: {missing:?}");
        let gone: Vec<&String> = in_table.difference(&on_disk).collect();
        assert!(gone.is_empty(), "PAGES names files that are gone: {gone:?}");
    }

    #[test]
    fn every_page_has_an_id_and_two_titles_of_its_own() {
        let mut ids = BTreeSet::new();
        for page in &PAGES {
            assert!(ids.insert(page.id), "{}", page.id);
            assert_eq!(page_index(page.id).map(|index| PAGES[index].id), Some(page.id));
            assert!(!page.id.contains('.'), "{}", page.id);
            for lang in Lang::ALL {
                assert!(!page.title(lang).is_empty(), "{}", page.id);
                assert!(PAGES.iter().filter(|other| other.title(lang) == page.title(lang)).count() == 1);
            }
        }
        assert_eq!(page_index("nothing"), None);
    }

    #[test]
    fn a_page_missing_in_one_language_shows_the_other_and_says_so() {
        let both = Page {
            id: "both",
            title: ["Both", "両方"],
            text: [Some("# English\n"), Some("# 日本語\n")],
        };
        let english = Page {
            id: "english",
            title: ["English", "英語だけ"],
            text: [Some("# English only\n"), None],
        };
        let japanese = Page {
            id: "japanese",
            title: ["Japanese", "日本語だけ"],
            text: [None, Some("# 日本語だけ\n")],
        };
        let none = Page {
            id: "none",
            title: ["None", "無し"],
            text: [None, None],
        };
        for lang in Lang::ALL {
            let shown = shown(&both, lang);
            assert_eq!((shown.lang, shown.fallback), (lang, false));
            assert_eq!(shown.text, both.text(lang).unwrap());
        }
        assert_eq!(shown(&english, Lang::En), Shown { lang: Lang::En, fallback: false, text: "# English only\n".into() });
        assert_eq!(shown(&english, Lang::Ja), Shown { lang: Lang::En, fallback: true, text: "# English only\n".into() });
        assert_eq!(shown(&japanese, Lang::En), Shown { lang: Lang::Ja, fallback: true, text: "# 日本語だけ\n".into() });
        assert_eq!(shown(&none, Lang::Ja), Shown { lang: Lang::Ja, fallback: false, text: String::new() });
        // The line says so in the language that was asked for.
        assert!(fallback_line(Lang::En).contains("Japanese"));
        assert!(fallback_line(Lang::Ja).contains("英語"));
        // Every page of the guide is in both languages today.
        for page in &PAGES {
            for lang in Lang::ALL {
                assert!(!shown(page, lang).fallback, "{} {lang:?}", page.id);
            }
        }
    }

    #[test]
    fn links_say_what_they_ask_for() {
        let usage = page_index("usage").unwrap();
        let postiz = page_index("postiz").unwrap();
        assert_eq!(link("usage.md"), Link::Page { page: usage, lang: Lang::En, heading: None });
        assert_eq!(link("./usage.ja.md"), Link::Page { page: usage, lang: Lang::Ja, heading: None });
        assert_eq!(
            link("usage.md#posting-through-your-own-postiz"),
            Link::Page { page: usage, lang: Lang::En, heading: Some("posting-through-your-own-postiz".into()) }
        );
        // A Japanese heading, written as it is or percent-encoded.
        let japanese = Link::Page { page: usage, lang: Lang::Ja, heading: Some("自分の-postiz-から出す".into()) };
        assert_eq!(link("usage.ja.md#自分の-postiz-から出す"), japanese);
        assert_eq!(link("usage.ja.md#%E8%87%AA%E5%88%86%E3%81%AE-postiz-%E3%81%8B%E3%82%89%E5%87%BA%E3%81%99"), japanese);
        assert_eq!(link("postiz.md#"), Link::Page { page: postiz, lang: Lang::En, heading: None });
        // A heading of the page that shows.
        assert_eq!(link("#try-it-safely-first"), Link::Heading("try-it-safely-first".into()));
        assert_eq!(link("#コマンドパレット"), Link::Heading("コマンドパレット".into()));
        assert_eq!(link("#"), Link::Plain);
        // The web, opened on a press.
        assert_eq!(link("https://docs.postiz.com"), Link::Web("https://docs.postiz.com".into()));
        assert_eq!(link(" HTTP://Example.com/a?b#c "), Link::Web("HTTP://Example.com/a?b#c".into()));
        // Anything else is plain text: files of the repository, other
        // schemes, pages that are not in the guide.
        for plain in [
            "../README.md",
            "../../README.md",
            "../../crates/app/src/commands.rs",
            "../map/README.md",
            "guide/usage.md",
            "architecture.md",
            "notes.md",
            "mailto:someone@example.com",
            "file:///C:/x.md",
            "C:\\docs\\usage.md",
            "javascript:alert(1)",
            "",
        ] {
            assert_eq!(link(plain), Link::Plain, "{plain}");
        }
    }

    #[test]
    fn heading_names_follow_github() {
        assert_eq!(slug("Try it safely first"), "try-it-safely-first");
        assert_eq!(slug("Convert / Compress"), "convert--compress");
        assert_eq!(slug("Sections: switch your workplace"), "sections-switch-your-workplace");
        assert_eq!(slug("The `Ctrl` key, and *more*"), "the-ctrl-key-and-more");
        assert_eq!(slug("セクション: 作業場所を切り替える"), "セクション-作業場所を切り替える");
        assert_eq!(slug("変換と圧縮（Convert / Compress）"), "変換と圧縮convert--compress");
        assert_eq!(slug("メモ（Notes）"), "メモnotes");
        assert_eq!(slug("1 時間の上限と、アプリが 30 回で数える理由"), "1-時間の上限とアプリが-30-回で数える理由");
    }

    #[test]
    fn headings_outside_code_are_found_and_repeats_are_numbered() {
        let text = "# Title\n\nText\n\n## Part\n```markdown\n## Not a heading\n```\n~~~~\n# Nor this\n~~~\n~~~~\n## Part\n#NoSpace\n    # Indented code\n### Closed ###\n";
        let found: Vec<String> = headings(text).into_iter().map(|(name, _)| name).collect();
        assert_eq!(found, ["title", "part", "part-1", "closed"]);
        let range = heading_range(text, "part-1").unwrap();
        assert_eq!(&text[range], "## Part");
        assert_eq!(heading_range(text, "not-a-heading"), None);
        // Windows line endings are not part of the line.
        let crlf = "# One\r\n## Two\r\n";
        let two = heading_range(crlf, "two").unwrap();
        assert_eq!(&crlf[two], "## Two");
    }

    #[test]
    fn pictures_become_their_alt_text_outside_code() {
        assert_eq!(
            without_pictures("Before\n\n![The Story section: a board](../../site/shots/story.png)\n\nAfter\n"),
            "Before\n\n*The Story section: a board*\n\nAfter\n"
        );
        // In a code span or a code block, left as written.
        let code = "Copy as Markdown (an image becomes `![](path)`).\n```\n![x](y.png)\n```\n";
        assert_eq!(without_pictures(code), code);
        // Escaped, empty, unfinished, and what the alt text would make.
        assert_eq!(without_pictures("\\![not](x.png) ![](a.png) ![no end](x"), "\\![not](x.png)  ![no end](x");
        assert_eq!(without_pictures("![a *b* _c_](x.png)"), "*a \\*b\\* \\_c\\_*");
        // Brackets inside the alt text end it early: not a picture, left be.
        assert_eq!(without_pictures("![a [b]](x.png)"), "![a [b]](x.png)");
        assert_eq!(without_pictures("![日本語の説明](x.png)、続き"), "*日本語の説明*、続き");
        // Links are not pictures.
        assert_eq!(without_pictures("[link](https://example.com)"), "[link](https://example.com)");
    }

    #[test]
    fn every_page_in_both_languages_is_prepared_and_its_links_lead_somewhere() {
        for page in &PAGES {
            for lang in Lang::ALL {
                let shown = shown(page, lang);
                let name = page.file(lang);
                assert!(shown.text.starts_with("# "), "{name}");
                assert_eq!(without_pictures(&shown.text), shown.text, "{name} still has a picture");
                let own = headings(&shown.text);
                assert!(!own.is_empty(), "{name}");
                for url in link_addresses(&shown.text) {
                    match link(&url) {
                        Link::Heading(heading) => {
                            assert!(heading_range(&shown.text, &heading).is_some(), "{name}: {url}");
                        }
                        Link::Page { page: target, lang: target_lang, heading } => {
                            let target_text = shown_text(target, target_lang);
                            if let Some(heading) = heading {
                                assert!(heading_range(&target_text, &heading).is_some(), "{name}: {url}");
                            }
                        }
                        Link::Web(address) => assert!(address.starts_with("https://"), "{name}: {url}"),
                        Link::Plain => {}
                    }
                }
            }
        }
    }

    fn shown_text(page: usize, lang: Lang) -> String {
        shown(&PAGES[page], lang).text
    }

    #[test]
    fn no_page_holds_a_picture_the_renderer_would_load() {
        // The renderer loads `![alt](file)`, `![alt][name]` and HTML media.
        // The first becomes its alt text; the others must not be in a page,
        // so that nothing in the guide makes a request by itself.
        for page in &PAGES {
            for lang in Lang::ALL {
                let name = page.file(lang);
                for (_, line, in_code) in lines(&shown(page, lang).text) {
                    if in_code {
                        continue;
                    }
                    let text = outside_code_spans(line).replace("\\!", "").to_ascii_lowercase();
                    assert!(!text.contains("!["), "{name}: {line}");
                    for tag in ["<img", "<image", "<picture", "<video", "<audio", "<source", "<iframe", "<object", "<embed", "<svg"] {
                        assert!(!text.contains(tag), "{name}: {line}");
                    }
                }
            }
        }
        assert_eq!(outside_code_spans("a `<img src=x>` b ``![c](d)`` e"), "a  b  e");
    }

    /// `line` without its code spans, for the test.
    fn outside_code_spans(line: &str) -> String {
        let bytes = line.as_bytes();
        let (mut out, mut at, mut copied) = (String::new(), 0, 0);
        while at < bytes.len() {
            if bytes[at] != b'`' {
                at += 1;
                continue;
            }
            let run = bytes[at..].iter().take_while(|byte| **byte == b'`').count();
            match code_span_end(bytes, at, run) {
                Some(end) => {
                    out.push_str(&line[copied..at]);
                    (at, copied) = (end, end);
                }
                None => at += run,
            }
        }
        out.push_str(&line[copied..]);
        out
    }

    /// The addresses of `[text](address)` links outside code, for the test.
    fn link_addresses(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        for (_, line, in_code) in lines(text) {
            if in_code {
                continue;
            }
            let mut rest = line;
            while let Some(at) = rest.find("](") {
                let after = &rest[at + 2..];
                let Some(end) = after.find(')') else {
                    break;
                };
                out.push(after[..end].to_string());
                rest = &after[end..];
            }
        }
        out
    }

    #[test]
    fn the_places_the_app_opens_lead_to_a_heading_in_both_languages() {
        for place in [Place::Postiz, Place::Convert] {
            let page = &PAGES[place.page()];
            for lang in Lang::ALL {
                let text = shown(page, lang).text;
                if let Some(heading) = place.heading(lang) {
                    assert!(heading_range(&text, heading).is_some(), "{place:?} {lang:?}");
                }
            }
        }
        assert_eq!(PAGES[Place::Postiz.page()].id, "postiz");
        assert_eq!(PAGES[Place::Convert.page()].id, "usage");
    }

    #[test]
    fn languages_round_trip_and_follow_the_system() {
        for lang in Lang::ALL {
            assert_eq!(Lang::from_id(lang.id()), Some(lang));
            assert_eq!(lang.other().other(), lang);
            assert_ne!(lang.label(), lang.other().label());
        }
        assert_eq!(Lang::from_id("JA"), None);
        assert_eq!(serde_json::to_string(&Lang::Ja).unwrap(), "\"ja\"");
        // ja-JP, plain Japanese, en-US, en-GB, de-DE.
        assert_eq!(lang_of(0x0411), Lang::Ja);
        assert_eq!(lang_of(0x0011), Lang::Ja);
        for other in [0x0409, 0x0809, 0x0407, 0] {
            assert_eq!(lang_of(other), Lang::En, "{other:#06x}");
        }
        // Whatever the machine is, it answers one of the two.
        assert!(Lang::ALL.contains(&system_lang()));
    }
}
