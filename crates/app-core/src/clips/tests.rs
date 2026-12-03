use super::*;
use crate::notes::parse;

/// 2026-11-29T07:12:00Z.
fn at() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_795_936_320)
}

fn clip(title: &str, selection: &str) -> Clip {
    Clip::new("https://example.com/a?b=1#c", title, selection, at(), 0)
}

fn round_trip(c: &Clip) -> Clip {
    let md = c.to_markdown();
    Clip::from_markdown(&md).unwrap_or_else(|| panic!("not read back:\n{md}"))
}

fn secs(s: i64) -> SystemTime {
    from_secs(s).unwrap()
}

#[test]
fn rfc3339_known_instants() {
    for (s, text) in [
        (0, "1970-01-01T00:00:00Z"),
        (1_709_210_096, "2024-02-29T12:34:56Z"),
        (951_782_400, "2000-02-29T00:00:00Z"),
        (946_684_799, "1999-12-31T23:59:59Z"),
        (1_798_761_599, "2026-12-31T23:59:59Z"),
        (1_795_936_320, "2026-11-29T07:12:00Z"),
        (-1, "1969-12-31T23:59:59Z"),
    ] {
        assert_eq!(format_rfc3339(secs(s), 0), text, "{s}");
        assert_eq!(parse_rfc3339(text), Some((secs(s), 0)), "{text}");
    }
    // Rounded down to the second, also before the epoch.
    assert_eq!(
        format_rfc3339(UNIX_EPOCH + Duration::from_millis(1999), 0),
        "1970-01-01T00:00:01Z"
    );
    assert_eq!(
        format_rfc3339(UNIX_EPOCH - Duration::from_millis(500), 0),
        "1969-12-31T23:59:59Z"
    );
    // A zero offset written out by someone else is UTC too.
    for zero in ["2026-11-29T07:12:00+00:00", "2026-11-29T07:12:00-00:00"] {
        assert_eq!(parse_rfc3339(zero), Some((at(), 0)), "{zero}");
    }
    for bad in [
        "2023-02-29T00:00:00Z",
        "1900-02-29T00:00:00Z",
        "2024-13-01T00:00:00Z",
        "2024-04-31T00:00:00Z",
        "2024-01-01T24:00:00Z",
        "2024-01-01T00:60:00Z",
        "2024-01-01 00:00:00Z",
        "2024-01-01T00:00:00",
        "2024-01-01T00:00:00z",
        "2024-01-01T00:00:00+25:00",
        "2024-01-01T00:00:00+10:60",
        "2024-01-01T00:00:00+10",
        "2024-01-01T00:00:00+10:3",
        "2024-01-01T00:00:00+1030",
        "2024-01-01T00:00:00*10:30",
        "2024-01-01T00:00:00+１0:30",
        "+024-01-01T00:00:00Z",
        "２０２４-01-01T00:00:00Z",
        "",
    ] {
        assert_eq!(parse_rfc3339(bad), None, "{bad}");
    }
}

#[test]
fn local_time_and_date() {
    let utc = |s: i64| secs(1_795_936_320 + s);
    let cases = [
        // UTC 2026-11-28 20:00 is already the 29th at +10:30.
        (utc(-40_320), 630, "2026-11-29T06:30:00+10:30", "2026-11-29"),
        (at(), 630, "2026-11-29T17:42:00+10:30", "2026-11-29"),
        // UTC 2026-11-29 03:00 is still the 28th at -05:00.
        (utc(-15_120), -300, "2026-11-28T22:00:00-05:00", "2026-11-28"),
        (at(), -570, "2026-11-28T21:42:00-09:30", "2026-11-28"),
        (at(), 0, "2026-11-29T07:12:00Z", "2026-11-29"),
        // Across a year boundary.
        (secs(1_798_761_599), 60, "2027-01-01T00:59:59+01:00", "2027-01-01"),
    ];
    for (instant, offset, text, date) in cases {
        let c = Clip::new("https://e.com/", "T", "q", instant, offset);
        assert_eq!(c.offset_minutes, offset);
        assert!(
            c.to_markdown().contains(&format!("\nclipped: {text}\n")),
            "{text}"
        );
        assert_eq!(c.file_name(), format!("{date} T.md"), "{text}");
        assert_eq!(round_trip(&c), c, "{text}");
        assert_eq!(parse_rfc3339(text), Some((instant, offset)), "{text}");
    }
    // The UTC date of the first case is the day before its file name.
    assert_eq!(&format_rfc3339(utc(-40_320), 0)[..10], "2026-11-28");
}

#[test]
fn offsets_are_clamped_and_checked() {
    for (given, kept, zone) in [
        (5000, 1439, "+23:59"),
        (-5000, -1439, "-23:59"),
        (i32::MAX, 1439, "+23:59"),
        (i32::MIN, -1439, "-23:59"),
        (1439, 1439, "+23:59"),
        (-1, -1, "-00:01"),
    ] {
        let c = Clip::new("https://e.com/", "T", "", at(), given);
        assert_eq!(c.offset_minutes, kept, "{given}");
        assert!(c.to_markdown().contains(zone), "{given}");
        assert_eq!(round_trip(&c), c, "{given}");
    }
    // A hand-built clip with an offset out of range is still written
    // within range.
    let mut c = clip("T", "");
    c.offset_minutes = 100_000;
    assert!(c.to_markdown().contains("+23:59\n"));

    // A malformed offset in a file: not a clip.
    let good = Clip::new("https://e.com/", "T", "q", at(), 630).to_markdown();
    assert!(Clip::from_markdown(&good).is_some());
    for bad in [
        "+25:00", "+10", "+10:3", "+10:60", "+1030", "10:30", "+10:30Z", " +10:30x",
    ] {
        let text = good.replace("+10:30", bad);
        assert!(Clip::from_markdown(&text).is_none(), "{bad}");
    }
}

#[test]
fn titles_round_trip() {
    for title in [
        "日本語のタイトル｜サイト名",
        "Rust: \"fast\" & 'safe' #1 \\o/",
        "- leading dash",
        "---",
        "line one\nline two",
        "  spaced  ",
        "tab\there 🎉👩‍💻",
        "[[not a link]] #not-a-tag",
        "",
    ] {
        let c = clip(title, "quoted");
        assert_eq!(round_trip(&c), c, "{title:?}");
        assert_eq!(c.title, title.trim());
        // The notes index reads the same title (the host heading when empty).
        let parsed = parse(&c.to_markdown());
        let want = if c.title.is_empty() {
            "example.com"
        } else {
            &c.title
        };
        let want = Some(want.to_owned());
        assert_eq!(parsed.title, want, "{title:?}");
        assert!(parsed.tags.is_empty(), "{title:?}: {:?}", parsed.tags);
        assert!(parsed.links.is_empty(), "{title:?}: {:?}", parsed.links);
    }
}

#[test]
fn markdown_form() {
    let c = clip("A: [b]", "one\n\ntwo");
    assert_eq!(
        c.to_markdown(),
        "---\ntype: clip\nurl: \"https://example.com/a?b=1#c\"\ntitle: \"A: [b]\"\n\
         clipped: 2026-11-29T07:12:00Z\n---\n\n# A: \\[b\\]\n\n> one\n>\n> two\n\n\
         [A: \\[b\\]](https://example.com/a?b=1#c)\n"
    );
    // Empty title: the host heads the note and the URL labels the link.
    let c = Clip::new("https://www.example.com/x", "", "", at(), 0);
    let md = c.to_markdown();
    assert!(
        md.ends_with(
            "---\n\n# example.com\n\n[https://www.example.com/x](https://www.example.com/x)\n"
        ),
        "{md}"
    );
    // Parentheses can not end the link early.
    let c = Clip::new("https://e.com/a_(b)", "t", "", at(), 0);
    assert!(c.to_markdown().ends_with("[t](https://e.com/a_%28b%29)\n"));
}

#[test]
fn selections() {
    let cases = [
        ("", ""),
        ("   \n\t\n", ""),
        ("one line", "one line"),
        (
            "para one\nstill one\n\npara two\n\n\npara three",
            "para one\nstill one\n\npara two\n\n\npara three",
        ),
        (
            "> already quoted\n>> twice\n>",
            "> already quoted\n>> twice\n>",
        ),
        ("crlf\r\nlines\r\n\r\nend\r\n", "crlf\nlines\n\nend"),
        ("old\rmac", "old\nmac"),
        ("\n\n  indented first\nnext  \n\n", "  indented first\nnext"),
        ("bell\u{7} and \u{202e}bidi", "bell and bidi"),
    ];
    for (input, want) in cases {
        let c = clip("T", input);
        assert_eq!(c.selection, want, "{input:?}");
        assert_eq!(round_trip(&c), c, "{input:?}");
        let md = c.to_markdown();
        assert!(!md.contains('\r'));
        if want.is_empty() {
            assert!(!md.lines().any(|l| l.starts_with('>')), "{md}");
        } else {
            let quoted: Vec<&str> = md.lines().filter(|l| l.starts_with('>')).collect();
            assert_eq!(quoted.len(), want.split('\n').count(), "{md}");
        }
    }
}

#[test]
fn a_cut_selection_ends_its_quote_with_a_line_saying_so() {
    let c = clip("T", "first\nsecond").with_truncated(true);
    let md = c.to_markdown();
    assert!(
        md.contains("> first\n> second\n> [The selection was cut here.]\n\n[T]("),
        "{md}"
    );
    assert_eq!(round_trip(&c), c);
    assert!(round_trip(&c).truncated);
    // Not cut: no such line, and it reads back as not cut.
    let whole = clip("T", "first");
    assert!(!whole.to_markdown().contains("cut here"));
    assert!(!round_trip(&whole).truncated);
    // Cut to nothing still says so.
    let empty = clip("T", "").with_truncated(true);
    assert_eq!(round_trip(&empty), empty);
    // The page's own text can not pass for the line: its bracket is escaped.
    let fake = clip("T", "real\n[The selection was cut here.]");
    let back = round_trip(&fake);
    assert!(!back.truncated);
    assert_eq!(back.selection, fake.selection);
}

#[test]
fn quoted_text_is_data() {
    let hostile = [
        "![pixel](https://tracker.example/p.png)",
        "[click](javascript:alert(1))",
        "<img src=https://tracker.example/p.png>",
        "<script>alert(1)</script>",
        "![[secret.png]]",
        "[[Some note]]",
        "#tag and more #tags",
        "| a | b |",
        "|---|---|",
        "> [!note] callout",
        "[ref]: https://tracker.example/",
        "<https://autolink.example/>",
        "back\\slash \\[ and \\# kept",
        "C:\\Users\\me",
    ];
    let selection = hostile.join("\n");
    let c = clip("T", &selection);
    let md = c.to_markdown();
    // Every line is quoted with nothing left that starts markup.
    let quoted: Vec<&str> = md.lines().filter(|l| l.starts_with('>')).collect();
    assert_eq!(quoted.len(), hostile.len(), "{md}");
    for line in &quoted {
        let mut chars = line.chars().peekable();
        let mut escaped = false;
        while let Some(ch) = chars.next() {
            if escaped {
                escaped = false;
                continue;
            }
            match ch {
                '\\' => escaped = true,
                '[' | ']' | '<' | '#' | '|' => panic!("unescaped {ch:?} in {line:?}"),
                _ => {}
            }
        }
    }
    // It reads back as it was.
    assert_eq!(round_trip(&c), c);
    assert_eq!(round_trip(&c).selection, selection);
    // The notes index finds no links, embeds or tags in it.
    let parsed = parse(&md);
    assert!(parsed.tags.is_empty(), "{:?}", parsed.tags);
    assert!(parsed.links.is_empty(), "{:?}", parsed.links);
    // Unescaped, the same text would have given both.
    let raw = parse(&selection);
    assert!(!raw.tags.is_empty() && !raw.links.is_empty());
}

#[test]
fn titles_and_link_texts_can_not_carry_html() {
    let c = clip("<img src=https://t.example/p.png> #news", "");
    let md = c.to_markdown();
    assert!(md.contains("\n# \\<img src=https://t.example/p.png> \\#news\n"), "{md}");
    assert!(md.contains("[\\<img src=https://t.example/p.png> \\#news]("), "{md}");
    assert_eq!(round_trip(&c), c);
}

#[test]
fn a_link_can_not_be_broken_out_of() {
    assert_eq!(
        markdown_link("T", "https://e.com/a_(b)>c"),
        "[T](https://e.com/a_%28b%29%3Ec)"
    );
    assert_eq!(
        markdown_link("[x] y", "https://e.com/"),
        "[\\[x\\] y](https://e.com/)"
    );
    assert_eq!(markdown_link("", "https://e.com/"), "[https://e.com/](https://e.com/)");
    assert_eq!(quote_markdown("a\n\nb"), "> a\n>\n> b");
}

#[test]
fn urls_lose_sign_ins_keys_and_tracking() {
    let cases = [
        // User name and password.
        ("https://user:pass@example.com/a", "https://example.com/a"),
        ("http://me@example.com", "http://example.com"),
        // Fragments: a token or a route goes, an anchor or a time stays.
        ("https://e.com/cb#access_token=abc&token_type=bearer", "https://e.com/cb"),
        ("https://mail.e.com/#inbox/FMfcgz", "https://mail.e.com/"),
        ("https://e.com/#eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.sig", "https://e.com/"),
        ("https://e.com/#a1b2c3d4e5f6a7b8c9d0a1b2c3d4e5f6a7b8", "https://e.com/"),
        ("https://e.com/#:~:text=quoted", "https://e.com/"),
        ("https://e.com/", "https://e.com/"),
        // Secret parameters, by name and ignoring case, encoded or not.
        ("https://e.com/?token=1", "https://e.com/"),
        ("https://e.com/p?a=1&ACCESS_TOKEN=x&b=2", "https://e.com/p?a=1&b=2"),
        ("https://e.com/p?id_token=x&code=y&auth=z", "https://e.com/p"),
        ("https://e.com/p?key=1&apikey=2&api_key=3&Api_Key=4", "https://e.com/p"),
        ("https://e.com/p?sig=1&signature=2&session=3&SessionId=4", "https://e.com/p"),
        ("https://e.com/p?password=1&pwd=2&q=rust", "https://e.com/p?q=rust"),
        ("https://e.com/p?access%5Ftoken=x&q=1", "https://e.com/p?q=1"),
        (
            "https://b.s3.amazonaws.com/f.png?X-Amz-Algorithm=A&X-Amz-Credential=C&X-Amz-Signature=S",
            "https://b.s3.amazonaws.com/f.png",
        ),
        (
            "https://storage.googleapis.com/b/f?X-Goog-Signature=S&x-goog-date=D&alt=media",
            "https://storage.googleapis.com/b/f?alt=media",
        ),
        // Tracking.
        (
            "https://e.com/a?utm_source=x&utm_Medium=y&id=7&fbclid=1&gclid=2",
            "https://e.com/a?id=7",
        ),
        ("https://www.instagram.com/p/xyz/?igshid=abc", "https://www.instagram.com/p/xyz/"),
        // Everything at once.
        (
            "https://u:p@e.com:8443/x?utm_campaign=c&page=2&token=t#access_token=a",
            "https://e.com:8443/x?page=2",
        ),
    ];
    for (given, want) in cases {
        let (cleaned, removed) = clean_url(given);
        assert_eq!(cleaned, want, "{given}");
        assert_eq!(removed, given != want, "{given}");
        // Cleaning twice changes nothing more.
        assert_eq!(clean_url(&cleaned), (cleaned.clone(), false), "{given}");
    }
    // Kept as they are.
    for kept in [
        "https://e.com/docs#usage",
        "https://e.com/docs#section-2.1",
        "https://ja.wikipedia.org/wiki/X#%E6%A6%82%E8%A6%81",
        "https://e.com/v.mp4#t=90",
        "https://e.com/v#t=1m30s",
        "https://e.com/v#t=10,20",
        "https://youtube.com/watch?v=abc&t=42",
        "https://medium.com/@writer/post-1",
        "https://e.com/search?q=token+code&page=2",
        "https://e.com/?",
        "HTTPS://E.COM/A?B=1",
        "https://[::1]:3000/",
        "javascript:alert(1)",
        "file:///C:/notes.txt?token=1",
        "",
    ] {
        assert_eq!(clean_url(kept), (kept.to_owned(), false), "{kept}");
    }
    // A parameter only named like one is kept: `tokens`, `keyword`.
    assert!(!clean_url("https://e.com/?tokens=1&keyword=2").1);
}

#[test]
fn a_clip_is_saved_with_its_address_cleaned() {
    let c = Clip::new("https://u:p@e.com/a?token=t&q=1#access_token=x", "T", "", at(), 0);
    assert_eq!(c.url, "https://e.com/a?q=1");
    let md = c.to_markdown();
    assert!(!md.contains("token") && !md.contains("u:p@"), "{md}");
    // A note written by hand with a token reads back without it.
    let hand = md.replace("https://e.com/a?q=1\"", "https://e.com/a?q=1&sig=s\"");
    assert_eq!(Clip::from_markdown(&hand).unwrap().url, "https://e.com/a?q=1");
}

#[test]
fn the_day_and_the_host_of_a_clip() {
    let c = Clip::new("https://www.example.com:8080/x", "T", "", at(), -570);
    assert_eq!(c.local_date(), "2026-11-28");
    assert_eq!(c.host(), Some("example.com"));
    assert_eq!(clip("T", "").local_date(), "2026-11-29");
}

#[test]
fn reading_is_strict_about_what_a_clip_is() {
    let good = clip("T", "q").to_markdown();
    assert!(Clip::from_markdown(&good).is_some());
    assert!(Clip::from_markdown(&good.replace("type: clip", "type: note")).is_none());
    assert!(Clip::from_markdown(&good.replace("type: clip\n", "")).is_none());
    assert!(Clip::from_markdown(&good.replace("https://", "javascript://")).is_none());
    assert!(Clip::from_markdown(&good.replace("https://example.com", "https://")).is_none());
    assert!(Clip::from_markdown(&good.replace("2026-11-29", "2026-11-31")).is_none());
    assert!(Clip::from_markdown("# Just a note\n\n> quote\n").is_none());
    assert!(Clip::from_markdown("").is_none());
    // CRLF and a BOM, as another editor may leave it, still read.
    let crlf = format!("\u{feff}{}", good.replace('\n', "\r\n"));
    assert_eq!(Clip::from_markdown(&crlf), Clip::from_markdown(&good));
    // Text the user adds after the link is not the selection.
    let edited = format!("{good}\n> my own quote\n");
    assert_eq!(Clip::from_markdown(&edited).unwrap().selection, "q");
    // Without a `title` key, the heading is the title.
    let no_title = good
        .replace("title: \"T\"\n", "")
        .replace("# T", "# Head \\#1");
    assert_eq!(Clip::from_markdown(&no_title).unwrap().title, "Head #1");
    // Plain and single-quoted YAML written by hand.
    let hand = "---\ntype: clip\nurl: https://e.com/\ntitle: 'It''s'\nclipped: 2026-11-29T07:12:00Z\n---\n";
    let c = Clip::from_markdown(hand).unwrap();
    assert_eq!(
        (c.url.as_str(), c.title.as_str(), c.clipped),
        ("https://e.com/", "It's", at())
    );
}

#[test]
fn web_urls() {
    for ok in [
        "http://e.com",
        "https://e.com/",
        "HTTPS://E.COM/x",
        "https://user@e.com:8080/p",
        "https://[::1]:3000/",
        "https://日本.jp/パス",
    ] {
        assert!(is_web_url(ok), "{ok}");
    }
    for bad in [
        "",
        "javascript:alert(1)",
        "file:///C:/x",
        "data:text/html,x",
        "ftp://e.com",
        "https://",
        "https:///path",
        "http://e.com/a b",
        "https://e.com/\n",
        "about:blank",
    ] {
        assert!(!is_web_url(bad), "{bad}");
    }
    assert_eq!(host("https://www.example.com:443/a"), Some("example.com"));
    assert_eq!(host("http://u:p@sub.e.com?x"), Some("sub.e.com"));
}

#[test]
fn file_names() {
    let name = |title: &str| clip(title, "").file_name();
    assert_eq!(name("Hello: World?"), "2026-11-29 Hello World.md");
    assert_eq!(
        name("日本語のタイトル 🎉"),
        "2026-11-29 日本語のタイトル 🎉.md"
    );
    assert_eq!(name("  a \t\n  b  "), "2026-11-29 a b.md");
    assert_eq!(name("Wait..."), "2026-11-29 Wait.md");
    assert_eq!(name("dots . . ."), "2026-11-29 dots.md");
    assert_eq!(name("C# [docs] ^x"), "2026-11-29 C docs x.md");
    // Only forbidden characters, or nothing: the host.
    assert_eq!(name("<>:\"/\\|?*"), "2026-11-29 example.com.md");
    assert_eq!(name(""), "2026-11-29 example.com.md");
    assert_eq!(
        Clip::new("https://www.news.example.org/x", "", "", at(), 0).file_name(),
        "2026-11-29 news.example.org.md"
    );
    // Device names are harmless behind the date.
    for reserved in ["CON", "nul", "COM1.txt", "LPT9"] {
        let n = name(reserved);
        assert_eq!(n, format!("2026-11-29 {reserved}.md"));
        assert_eq!(validate_name(&n), Ok(()));
    }
    // Long titles are cut on a character boundary.
    let long = name(&"a".repeat(500));
    assert_eq!(long, format!("2026-11-29 {}.md", "a".repeat(80)));
    let jp = name(&"あ".repeat(500));
    assert_eq!(validate_name(&jp), Ok(()));
    assert!(jp.chars().filter(|&c| c == 'あ').count() <= 80);
    let emoji = name(&"👩‍💻".repeat(100));
    assert_eq!(validate_name(&emoji), Ok(()));
    // A copy suffix still fits.
    for n in [&long, &jp, &emoji] {
        assert_eq!(validate_name(&copy_name(n, 9999, false)), Ok(()), "{n}");
    }
    // A cut that lands on a space or dot drops it.
    let cut = name(&format!("{}. tail", "b".repeat(79)));
    assert_eq!(cut, format!("2026-11-29 {}.md", "b".repeat(79)));
}

#[test]
fn saving() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    let c = clip("Same page", "text");
    let paths: Vec<RelPath> = (0..3).map(|_| ws.save_clip(&c).unwrap()).collect();
    assert_eq!(
        paths.iter().map(RelPath::as_str).collect::<Vec<_>>(),
        [
            "clips/2026-11-29 Same page.md",
            "clips/2026-11-29 Same page copy.md",
            "clips/2026-11-29 Same page copy 2.md",
        ]
    );
    for p in &paths {
        let bytes = fs::read(p.to_abs(dir.path())).unwrap();
        assert!(!bytes.starts_with(b"\xEF\xBB\xBF"));
        assert!(!bytes.contains(&b'\r'));
        assert!(bytes.ends_with(b"\n") && !bytes.ends_with(b"\n\n"));
        assert_eq!(bytes, c.to_markdown().as_bytes());
        let read = ws.read_text(p).unwrap();
        assert_eq!(Clip::from_markdown(&read.text), Some(c.clone()));
    }
    // A file taken by something else is never overwritten.
    fs::write(dir.path().join("clips/2026-11-29 Other.md"), "mine").unwrap();
    let other = ws.save_clip(&clip("Other", "")).unwrap();
    assert_eq!(other.as_str(), "clips/2026-11-29 Other copy.md");
    assert_eq!(
        fs::read_to_string(dir.path().join("clips/2026-11-29 Other.md")).unwrap(),
        "mine"
    );
    // No temporary files are left behind.
    let names: Vec<String> = fs::read_dir(dir.path().join("clips"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names.len(), 5, "{names:?}");
}

#[test]
fn clips_as_a_file_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("clips"), "not a folder").unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    let err = ws.save_clip(&clip("T", "")).unwrap_err();
    assert!(matches!(err, FsError::NotADirectory(_)), "{err:?}");
    assert_eq!(
        fs::read_to_string(dir.path().join("clips")).unwrap(),
        "not a folder"
    );
}

#[test]
fn other_urls_are_refused_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    for url in [
        "javascript:alert(1)",
        "file:///C:/Windows/win.ini",
        "",
        "  ",
    ] {
        let c = Clip::new(url, "T", "x", at(), 0);
        let err = ws.save_clip(&c).unwrap_err();
        assert!(
            matches!(err, FsError::InvalidOperation { .. }),
            "{url}: {err:?}"
        );
    }
    assert!(!dir.path().join("clips").exists());
}
