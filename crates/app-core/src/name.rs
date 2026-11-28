//! Pure name helpers: validation, copy names and natural ordering.

use std::cmp::Ordering;

use crate::error::NameError;

/// Windows device names that can not be used as a file name, with or without
/// an extension (`CON`, `con.txt` and `NUL .md` are all reserved).
#[rustfmt::skip]
const RESERVED_DEVICE_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$",
    "COM0", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
    "COM\u{b9}", "COM\u{b2}", "COM\u{b3}",
    "LPT0", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    "LPT\u{b9}", "LPT\u{b2}", "LPT\u{b3}",
];

/// Longest allowed name, in [`name_len`] units.
const MAX_NAME_LEN: usize = 255;

/// Length as the file system counts it: UTF-16 units on Windows, bytes elsewhere.
pub(crate) fn name_len(name: &str) -> usize {
    if cfg!(windows) {
        name.encode_utf16().count()
    } else {
        name.len()
    }
}

/// True for a Windows device name (`CON`, `nul.txt`, `COM1 .md`, ...).
/// Windows checks the part before the first dot, ignoring trailing spaces.
pub(crate) fn is_reserved_device_name(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    RESERVED_DEVICE_NAMES
        .iter()
        .any(|r| r.chars().count() == base.chars().count() && eq_ignore_ascii_case_chars(r, base))
}

/// Checks that `name` is a single, portable file or folder name.
///
/// The Windows rules are applied on every platform so a workspace stays
/// usable when it is synced between machines. Leading spaces and dots are
/// allowed (`.gitignore`, ` draft.md`).
pub fn validate_name(name: &str) -> Result<(), NameError> {
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    if name == "." || name == ".." {
        return Err(NameError::DotName);
    }
    for c in name.chars() {
        match c {
            '/' | '\\' => return Err(NameError::Separator),
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => return Err(NameError::ReservedChar(c)),
            '\u{0}'..='\u{1f}' => return Err(NameError::ControlChar),
            _ => {}
        }
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err(NameError::TrailingDotOrSpace);
    }
    if is_reserved_device_name(name) {
        return Err(NameError::ReservedDeviceName);
    }
    if name_len(name) > MAX_NAME_LEN {
        return Err(NameError::TooLong);
    }
    Ok(())
}

fn eq_ignore_ascii_case_chars(a: &str, b: &str) -> bool {
    a.chars()
        .zip(b.chars())
        .all(|(x, y)| x.eq_ignore_ascii_case(&y))
}

/// Name for the `n`-th copy of `name` (`n` starts at 1).
///
/// Files keep their extension: `a.md` gives `a copy.md`, then `a copy 2.md`.
/// Copying a copy does not stack suffixes: `a copy.md` gives `a copy 2.md`.
/// Folders and dotfiles have no extension: `assets` gives `assets copy`.
/// A long base name is shortened so the result stays within the length
/// limit; only an extension that leaves no room gives a name that is too long.
pub fn copy_name(name: &str, n: u32, is_dir: bool) -> String {
    let (stem, ext) = if is_dir { (name, "") } else { split_ext(name) };
    let base = strip_copy_suffix(stem);
    let suffix = if n <= 1 {
        " copy".to_owned()
    } else {
        format!(" copy {n}")
    };
    let room = MAX_NAME_LEN.saturating_sub(name_len(&suffix) + name_len(ext));
    let base = truncate_to(base, room);
    format!("{base}{suffix}{ext}")
}

/// The longest prefix of `s` (on a char boundary) of at most `max` units.
fn truncate_to(s: &str, max: usize) -> &str {
    if name_len(s) <= max {
        return s;
    }
    let mut used = 0;
    for (i, c) in s.char_indices() {
        let len = if cfg!(windows) {
            c.len_utf16()
        } else {
            c.len_utf8()
        };
        if used + len > max {
            return &s[..i];
        }
        used += len;
    }
    s
}

/// Splits at the last dot; a leading dot is part of the stem.
fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

fn strip_copy_suffix(stem: &str) -> &str {
    if let Some(base) = stem.strip_suffix(" copy")
        && !base.is_empty()
    {
        return base;
    }
    if let Some(i) = stem.rfind(" copy ") {
        let digits = &stem[i + " copy ".len()..];
        if i > 0 && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return &stem[..i];
        }
    }
    stem
}

/// The decimal digit at byte `i` and its length: ASCII `0`-`9`, or the
/// full-width `０`-`９` (U+FF10 to U+FF19, `EF BC 90`..`EF BC 99` in UTF-8)
/// that Japanese input methods often produce.
fn digit_at(s: &[u8], i: usize) -> Option<(u8, usize)> {
    match *s.get(i)? {
        b @ b'0'..=b'9' => Some((b - b'0', 1)),
        0xEF if s.get(i + 1) == Some(&0xBC) => match s.get(i + 2) {
            Some(&b @ 0x90..=0x99) => Some((b - 0x90, 3)),
            _ => None,
        },
        _ => None,
    }
}

/// Scans the digit run starting at `i`: returns its end, where the digits
/// after the leading zeros start, and how many of those there are.
fn digit_run(s: &[u8], mut i: usize) -> (usize, usize, usize) {
    let mut significant: Option<usize> = None;
    let mut count = 0;
    while let Some((value, len)) = digit_at(s, i) {
        if significant.is_none() && value != 0 {
            significant = Some(i);
        }
        if significant.is_some() {
            count += 1;
        }
        i += len;
    }
    (i, significant.unwrap_or(i), count)
}

/// Compares two digit runs of the same significant length digit by digit.
fn cmp_digits(a: &[u8], mut i: usize, b: &[u8], mut j: usize) -> Ordering {
    while let (Some((x, lx)), Some((y, ly))) = (digit_at(a, i), digit_at(b, j)) {
        if x != y {
            return x.cmp(&y);
        }
        i += lx;
        j += ly;
    }
    Ordering::Equal
}

/// The character at byte `i` and its length; a digit counts as its ASCII form.
fn unit_at(s: &str, i: usize) -> (char, usize) {
    let bytes = s.as_bytes();
    if let Some((value, len)) = digit_at(bytes, i) {
        return (char::from(b'0' + value), len);
    }
    if bytes[i].is_ascii() {
        return (char::from(bytes[i]), 1);
    }
    let c = s[i..].chars().next().unwrap_or('\u{0}');
    (c, c.len_utf8())
}

/// Case-insensitive natural order: `file2` sorts before `file10`.
///
/// Runs of digits compare by numeric value (any length, no overflow);
/// full-width digits count as the ASCII ones. Other characters compare by
/// their lowercase form, in code point order. Names that are equal under
/// this order (`a` / `A`, `01` / `1`, `１` / `1`) return `Equal`; callers
/// add a tie-break for a total order.
pub fn natural_cmp(a_str: &str, b_str: &str) -> Ordering {
    let (a, b) = (a_str.as_bytes(), b_str.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if digit_at(a, i).is_some() && digit_at(b, j).is_some() {
            let (end_a, start_a, len_a) = digit_run(a, i);
            let (end_b, start_b, len_b) = digit_run(b, j);
            let ord = len_a
                .cmp(&len_b)
                .then_with(|| cmp_digits(a, start_a, b, start_b));
            if ord != Ordering::Equal {
                return ord;
            }
            i = end_a;
            j = end_b;
            continue;
        }
        let (ca, la) = unit_at(a_str, i);
        let (cb, lb) = unit_at(b_str, j);
        let ord = if ca.is_ascii() && cb.is_ascii() {
            ca.to_ascii_lowercase().cmp(&cb.to_ascii_lowercase())
        } else {
            ca.to_lowercase().cmp(cb.to_lowercase())
        };
        if ord != Ordering::Equal {
            return ord;
        }
        i += la;
        j += lb;
    }
    (a.len() - i).cmp(&(b.len() - j))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_names() {
        for ok in [
            "a",
            "note.md",
            ".gitignore",
            " leading space.md",
            "日本語のメモ.md",
            "CONSOLE.txt",
            "con-notes.md",
            "COM10",
            "LPT",
            "file.with.dots.txt",
            "...hidden",
        ] {
            assert_eq!(validate_name(ok), Ok(()), "{ok}");
        }
    }

    #[test]
    fn invalid_names() {
        let cases: &[(&str, NameError)] = &[
            ("", NameError::Empty),
            (".", NameError::DotName),
            ("..", NameError::DotName),
            ("a/b", NameError::Separator),
            ("a\\b", NameError::Separator),
            ("a:b", NameError::ReservedChar(':')),
            ("what?", NameError::ReservedChar('?')),
            ("star*", NameError::ReservedChar('*')),
            ("<x>", NameError::ReservedChar('<')),
            ("pipe|", NameError::ReservedChar('|')),
            ("quote\"", NameError::ReservedChar('"')),
            ("tab\there", NameError::ControlChar),
            ("nul\0", NameError::ControlChar),
            ("trailing.", NameError::TrailingDotOrSpace),
            ("trailing ", NameError::TrailingDotOrSpace),
            ("CON", NameError::ReservedDeviceName),
            ("con", NameError::ReservedDeviceName),
            ("Nul.txt", NameError::ReservedDeviceName),
            ("nul .txt", NameError::ReservedDeviceName),
            ("aux.tar.gz", NameError::ReservedDeviceName),
            ("COM1", NameError::ReservedDeviceName),
            ("lpt9.md", NameError::ReservedDeviceName),
            ("COM\u{b9}", NameError::ReservedDeviceName),
            ("conin$", NameError::ReservedDeviceName),
        ];
        for (name, want) in cases {
            assert_eq!(validate_name(name), Err(*want), "{name:?}");
        }
        assert_eq!(validate_name(&"a".repeat(256)), Err(NameError::TooLong));
        assert_eq!(validate_name(&"a".repeat(255)), Ok(()));
        // 100 Japanese characters: 100 UTF-16 units but 300 bytes.
        let jp = "あ".repeat(100);
        if cfg!(windows) {
            assert_eq!(validate_name(&jp), Ok(()));
        } else {
            assert_eq!(validate_name(&jp), Err(NameError::TooLong));
        }
    }

    #[test]
    fn copy_names() {
        assert_eq!(copy_name("a.md", 1, false), "a copy.md");
        assert_eq!(copy_name("a.md", 2, false), "a copy 2.md");
        assert_eq!(copy_name("a.md", 10, false), "a copy 10.md");
        assert_eq!(copy_name("a copy.md", 2, false), "a copy 2.md");
        assert_eq!(copy_name("a copy 2.md", 3, false), "a copy 3.md");
        assert_eq!(copy_name("a copy 2.md", 1, false), "a copy.md");
        assert_eq!(copy_name("archive.tar.gz", 1, false), "archive.tar copy.gz");
        assert_eq!(copy_name(".env", 1, false), ".env copy");
        assert_eq!(copy_name("Makefile", 1, false), "Makefile copy");
        assert_eq!(copy_name("v1.2", 1, true), "v1.2 copy");
        assert_eq!(copy_name("assets copy", 2, true), "assets copy 2");
        assert_eq!(copy_name("copy", 1, false), "copy copy");
        assert_eq!(copy_name("x copy 2b.md", 1, false), "x copy 2b copy.md");
    }

    /// Regression: a long name gave a copy name that was too long.
    #[test]
    fn long_names_are_shortened_for_copies() {
        let long = format!("{}.md", "a".repeat(252));
        for n in [1, 2, 10, 1000] {
            let copy = copy_name(&long, n, false);
            assert_eq!(validate_name(&copy), Ok(()), "{n}: {copy}");
            assert!(copy.ends_with(".md") && copy.contains(" copy"), "{copy}");
        }
        assert_ne!(copy_name(&long, 2, false), copy_name(&long, 3, false));
        // Characters are never split.
        let jp = format!("{}.md", "あ".repeat(250));
        let jp_copy = copy_name(&jp, 7, false);
        assert_eq!(validate_name(&jp_copy), Ok(()));
        assert!(jp_copy.ends_with(" copy 7.md"));
        let dir = "d".repeat(255);
        assert_eq!(validate_name(&copy_name(&dir, 1, true)), Ok(()));
        // An extension that leaves no room can not be helped.
        let ext_only = format!("a.{}", "x".repeat(253));
        assert_eq!(
            validate_name(&copy_name(&ext_only, 1, false)),
            Err(NameError::TooLong)
        );
    }

    fn sorted(mut v: Vec<&str>) -> Vec<&str> {
        v.sort_by(|a, b| natural_cmp(a, b).then_with(|| a.cmp(b)));
        v
    }

    #[test]
    fn natural_order() {
        assert_eq!(
            sorted(vec![
                "file10", "file2", "File1", "file1", "file02", "a", "B"
            ]),
            vec!["a", "B", "File1", "file1", "file02", "file2", "file10"]
        );
        assert_eq!(natural_cmp("x9", "x10"), Ordering::Less);
        assert_eq!(natural_cmp("x10", "x9"), Ordering::Greater);
        assert_eq!(natural_cmp("abc", "ABC"), Ordering::Equal);
        assert_eq!(natural_cmp("a", "ab"), Ordering::Less);
        assert_eq!(natural_cmp("", "a"), Ordering::Less);
        assert_eq!(
            natural_cmp("v99999999999999999999999", "v100000000000000000000000"),
            Ordering::Less
        );
        assert_eq!(natural_cmp("メモ2", "メモ10"), Ordering::Less);
        assert_eq!(natural_cmp("Éa", "éb"), Ordering::Less);
        assert_eq!(natural_cmp("a-1", "a1"), Ordering::Less);
    }

    /// Regression: full-width digits (typed through an IME) sorted by code point.
    #[test]
    fn full_width_digits_are_numbers() {
        assert_eq!(natural_cmp("x２", "x１０"), Ordering::Less);
        assert_eq!(natural_cmp("x１０", "x9"), Ordering::Greater);
        assert_eq!(natural_cmp("x2", "x１０"), Ordering::Less);
        assert_eq!(natural_cmp("第２話", "第10話"), Ordering::Less);
        assert_eq!(natural_cmp("１", "1"), Ordering::Equal);
        assert_eq!(natural_cmp("０１", "1"), Ordering::Equal);
        // Against other characters a full-width digit behaves like an ASCII one.
        assert_eq!(natural_cmp("１", "a"), natural_cmp("1", "a"));
        assert_eq!(natural_cmp("１z", "a"), Ordering::Less);
        assert_eq!(
            sorted(vec!["メモ１０", "メモ2", "メモ１", "メモ９"]),
            vec!["メモ１", "メモ2", "メモ９", "メモ１０"]
        );
    }
}
