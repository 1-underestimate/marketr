//! How long a text is on each platform, and how many hashtags it has.
//!
//! Counts what the platform counts: characters as the reader sees them
//! (grapheme clusters, so an emoji with a skin tone is one), not bytes. X
//! weighs its characters (see [`x_length`]). Nothing is cut or refused
//! here: the numbers only say where a text stands.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation as _;

/// How a platform counts the characters of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counting {
    /// One for each character as the reader sees it.
    Characters,
    /// X's weighting: see [`x_length`].
    XWeighted,
}

/// What one platform allows in a post.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The platform id (as in the app's list of sites).
    pub platform: &'static str,
    pub counting: Counting,
    /// The most characters, with what they are of. One part is the whole
    /// text; two parts are a title (the first line) and the rest.
    pub parts: &'static [(&'static str, usize)],
    /// The most hashtags, where the platform has a limit.
    pub max_hashtags: Option<usize>,
}

/// The limits of the platforms this version knows.
///
/// These numbers change. They are the platforms' own figures as of late
/// 2026; check them there when one seems off:
/// - X: 280, weighted, from the open-source twitter-text rules X uses
///   ("Counting characters" in X's developer documentation).
/// - Instagram: a caption of 2,200 characters and at most 30 hashtags
///   (Instagram Help Center).
/// - TikTok: a caption of 2,200 characters (TikTok Support; it has been
///   150, 300 and 2,200 over the years, and some accounts see more).
/// - Threads: 500 characters (Threads Help Center).
/// - YouTube: a title of 100 and a description of 5,000 characters
///   (YouTube Help). The first line of the text is the title here.
pub const LIMITS: &[Limits] = &[
    Limits {
        platform: "x",
        counting: Counting::XWeighted,
        parts: &[("", 280)],
        max_hashtags: None,
    },
    Limits {
        platform: "instagram",
        counting: Counting::Characters,
        parts: &[("", 2_200)],
        max_hashtags: Some(30),
    },
    Limits {
        platform: "tiktok",
        counting: Counting::Characters,
        parts: &[("", 2_200)],
        max_hashtags: None,
    },
    Limits {
        platform: "threads",
        counting: Counting::Characters,
        parts: &[("", 500)],
        max_hashtags: None,
    },
    Limits {
        platform: "youtube",
        counting: Counting::Characters,
        parts: &[("Title", 100), ("Description", 5_000)],
        max_hashtags: None,
    },
];

/// What X adds for a link, whatever its length (links go through t.co).
const X_LINK_LENGTH: usize = 23;

/// The limits of `platform`, if this version knows them.
pub fn limits(platform: &str) -> Option<&'static Limits> {
    LIMITS
        .iter()
        .find(|limits| limits.platform.eq_ignore_ascii_case(platform))
}

/// One number of a count: how much of a limit a text uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Measure {
    /// What is counted ("Title"), or empty for the whole text.
    pub label: &'static str,
    pub used: usize,
    pub max: usize,
}

impl Measure {
    pub fn is_over(&self) -> bool {
        self.used > self.max
    }
}

/// A text measured for one platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextCount {
    /// One per limit of the platform; none for a platform without known
    /// limits.
    pub measures: Vec<Measure>,
    pub hashtags: usize,
    pub max_hashtags: Option<usize>,
}

impl TextCount {
    /// Some part of the text is longer than the platform allows.
    pub fn is_over(&self) -> bool {
        self.measures.iter().any(Measure::is_over) || self.hashtags_over()
    }

    /// More hashtags than the platform allows.
    pub fn hashtags_over(&self) -> bool {
        self.max_hashtags.is_some_and(|max| self.hashtags > max)
    }
}

/// Measures `text` as `platform` counts it. A platform without known
/// limits gets no measures, only the hashtags.
pub fn count(platform: &str, text: &str) -> TextCount {
    let Some(limits) = limits(platform) else {
        return TextCount {
            measures: Vec::new(),
            hashtags: hashtags(text),
            max_hashtags: None,
        };
    };
    let length = |text: &str| match limits.counting {
        Counting::Characters => characters(text),
        Counting::XWeighted => x_length(text),
    };
    let measures = match limits.parts {
        [(label, max)] => vec![Measure {
            label,
            used: length(text),
            max: *max,
        }],
        [(title_label, title_max), (rest_label, rest_max), ..] => {
            let (title, rest) = text.split_once('\n').unwrap_or((text, ""));
            vec![
                Measure {
                    label: title_label,
                    used: length(title),
                    max: *title_max,
                },
                Measure {
                    label: rest_label,
                    used: length(rest.trim_start_matches('\n')),
                    max: *rest_max,
                },
            ]
        }
        [] => Vec::new(),
    };
    TextCount {
        measures,
        hashtags: hashtags(text),
        max_hashtags: limits.max_hashtags,
    }
}

/// Characters as the reader sees them (extended grapheme clusters): an
/// emoji built of several code points, a flag or `が` written as `か` and a
/// mark are one each.
pub fn characters(text: &str) -> usize {
    text.graphemes(true).count()
}

/// The length X gives a text, after the twitter-text rules (version 3):
/// - a link counts 23, whatever its length;
/// - an emoji counts 2, also one built of several code points;
/// - every other code point counts 1 in the ranges U+0000 to U+10FF,
///   U+2000 to U+200D, U+2010 to U+201F and U+2032 to U+2037 (Latin and
///   most European scripts, common punctuation), and 2 elsewhere (CJK,
///   kana, hangul syllables, most symbols).
///
/// Two simplifications: only addresses that start with `http://`,
/// `https://` or `www.` are taken as links (X also counts a bare
/// `example.com`), and the text is not normalized first (a letter typed
/// with a separate accent counts 2 instead of 1).
pub fn x_length(text: &str) -> usize {
    let mut total = 0;
    let mut at = 0;
    for link in links(text) {
        total += x_weight(&text[at..link.start]) + X_LINK_LENGTH;
        at = link.end;
    }
    total + x_weight(&text[at..])
}

/// The X weight of text that holds no link.
fn x_weight(text: &str) -> usize {
    text.graphemes(true)
        .map(|cluster| {
            let several = cluster.chars().nth(1).is_some();
            if several && cluster.chars().any(is_emoji_part) {
                2
            } else {
                cluster.chars().map(char_weight).sum()
            }
        })
        .sum()
}

/// What one code point weighs on X, outside emoji and links.
fn char_weight(c: char) -> usize {
    match u32::from(c) {
        0..=0x10FF | 0x2000..=0x200D | 0x2010..=0x201F | 0x2032..=0x2037 => 1,
        _ => 2,
    }
}

/// Code points that make a cluster of several an emoji: pictographs,
/// symbols and dingbats, regional indicators (flags), the emoji
/// presentation selector and the keycap.
fn is_emoji_part(c: char) -> bool {
    matches!(
        u32::from(c),
        0x1F000..=0x1FAFF | 0x2300..=0x23FF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0xFE0F | 0x20E3
    )
}

/// How many hashtags a text has: `#` (or the full-width `＃`) at the start
/// or after a character that is not a letter, digit or `_`, followed by
/// letters, digits, `_` or `・`, not all of them digits. A `#` inside a link
/// (`https://example.com/#part`) is not one.
pub fn hashtags(text: &str) -> usize {
    let links = links(text);
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut count = 0;
    let mut k = 0;
    while k < chars.len() {
        let (at, c) = chars[k];
        k += 1;
        if c != '#' && c != '\u{FF03}' {
            continue;
        }
        if links.iter().any(|link| link.contains(&at)) {
            continue;
        }
        let after_word = k >= 2 && {
            let before = chars[k - 2].1;
            before.is_alphanumeric() || before == '_' || before == '&'
        };
        if after_word {
            continue;
        }
        let mut letters = false;
        let mut length = 0;
        while let Some(&(_, c)) = chars.get(k) {
            if !is_tag_char(c) {
                break;
            }
            letters |= !c.is_numeric();
            length += 1;
            k += 1;
        }
        if length > 0 && letters {
            count += 1;
        }
    }
    count
}

/// What a hashtag is made of after its `#`.
fn is_tag_char(c: char) -> bool {
    c.is_alphanumeric()
        || c == '_'
        // The katakana middle dot, as in `#ラーメン・つけ麺`.
        || c == '\u{30FB}'
        // Combining marks: accents typed separately, dakuten.
        || matches!(u32::from(c), 0x0300..=0x036F | 0x3099..=0x309A)
}

/// Where the links of `text` are: from `http://`, `https://` or `www.` at
/// the start or after a character that is not a letter or digit, through
/// the last ASCII character before a space or anything else, without
/// punctuation at the end (a closing bracket stays when the link opened
/// one).
pub(crate) fn links(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let lower = text.to_ascii_lowercase().into_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let starts = ["https://", "http://", "www."]
            .iter()
            .find(|prefix| lower[i..].starts_with(prefix.as_bytes()));
        // A prefix is ASCII, so `i` is a character boundary when it matches.
        let Some(prefix) = starts else {
            i += 1;
            continue;
        };
        if i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
            i += 1;
            continue;
        }
        let mut end = i;
        while end < bytes.len() && bytes[end].is_ascii_graphic() {
            end += 1;
        }
        // Punctuation that ends a sentence is not part of the address.
        while end > i + prefix.len() {
            let last = bytes[end - 1];
            let keep = match last {
                b'.' | b',' | b':' | b';' | b'!' | b'?' | b'\'' | b'"' | b']' | b'}' | b'>' => false,
                b')' => {
                    let link = &bytes[i..end];
                    link.iter().filter(|&&b| b == b'(').count() >= link.iter().filter(|&&b| b == b')').count()
                }
                _ => true,
            };
            if keep {
                break;
            }
            end -= 1;
        }
        // An address needs something after its prefix.
        if bytes[i + prefix.len()..end].iter().any(u8::is_ascii_alphanumeric) {
            out.push(i..end);
            i = end;
        } else {
            i += prefix.len();
        }
    }
    out
}
