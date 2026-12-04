use std::time::{Duration, UNIX_EPOCH};

use super::*;

/// The page every test reads: 2026-11-29T07:12:00Z, UTC.
fn page() -> Clip {
    let at = UNIX_EPOCH + Duration::from_secs(1_795_936_320);
    Clip::new("https://example.com/article", "An article", "", at, 0)
}

fn extract(kind: ExtractKind, json: &str) -> Extract {
    Extract::from_result(kind, json, page()).unwrap_or_else(|e| panic!("{e}: {json}"))
}

fn body(kind: ExtractKind, json: &str) -> String {
    extract(kind, json).body
}

#[test]
fn kinds_have_ids_labels_and_sayings() {
    for kind in ExtractKind::ALL {
        assert_eq!(ExtractKind::from_id(kind.id()), Some(kind));
        assert!(kind.label().starts_with("Extracted "));
        assert!(kind.nothing_found().ends_with('.'));
    }
    assert_eq!(
        ExtractKind::ALL.map(ExtractKind::id),
        ["text", "links", "table", "list"]
    );
    assert_eq!(ExtractKind::from_id("Text"), None);
}

#[test]
fn an_article_becomes_markdown_blocks() {
    let json = r#"{"k":"text","b":[
        {"t":"h","l":1,"x":[["Main title"]]},
        {"t":"p","x":[["Read the "],["guide","https://example.com/guide?utm_source=x"],[" first."]]},
        {"t":"li","o":0,"d":0,"x":[["one"]]},
        {"t":"li","o":0,"d":1,"x":[["one point one"]]},
        {"t":"li","o":1,"d":0,"x":[["two"]]},
        {"t":"p","q":1,"x":[["quoted\nsecond line"]]},
        {"t":"p","q":1,"x":[["more quote"]]},
        {"t":"pre","s":"let a = 1;\n```\nlet b = 2;\n"},
        {"t":"table","cap":"Prices","r":[{"h":1,"c":[[["Item"]],[["Price"]]]},{"h":0,"c":[[["Tea"]],[["3"]]]}]}
    ],"cut":false}"#;
    let e = extract(ExtractKind::Text, json);
    assert_eq!(
        e.body,
        "## Main title\n\n\
         Read the [guide](https://example.com/guide) first.\n\n\
         - one\n    - one point one\n1. two\n\n\
         > quoted\n> second line\n>\n> more quote\n\n\
         ````\nlet a = 1;\n```\nlet b = 2;\n````\n\n\
         Prices\n\n| Item | Price |\n| --- | --- |\n| Tea | 3 |"
    );
    assert_eq!(e.count, 9);
    assert!(!e.cut);
    assert_eq!(
        e.to_markdown(),
        format!(
            "---\ntype: clip\nurl: \"https://example.com/article\"\ntitle: \"An article\"\n\
             clipped: 2026-11-29T07:12:00Z\nextract: text\n---\n\n# An article\n\n\
             [An article](https://example.com/article)\n\n{}\n",
            e.body
        )
    );
}

#[test]
fn page_text_that_looks_like_markdown_or_html_stays_text() {
    let json = r##"{"k":"text","b":[
        {"t":"p","x":[["![x](https://evil.example/p.png) <img src=x onerror=alert(1)> [[Secret]] #tag | a | b |"]]},
        {"t":"p","x":[["- not a list\n1. not ordered\n> not a quote\n```\n=== \n    indented\n2026) year"]]},
        {"t":"p","x":[["Look!"],["pic","https://evil.example/p.png"]]},
        {"t":"h","l":2,"x":[["# Fake <b>"]]},
        {"t":"p","x":[["a script link","javascript:alert(1)"],[" and "],["data","data:text/html,<b>x</b>"]]},
        {"t":"p","x":[["back\\"],["slash","https://e.example/"]]},
        {"t":"p","x":[["bidi \u202e gone, bell \u0007 gone"]]}
    ]}"##;
    let text = body(ExtractKind::Text, json);
    let blocks: Vec<&str> = text.split("\n\n").collect();
    assert_eq!(
        blocks,
        [
            "!\\[x\\](https://evil.example/p.png) \\<img src=x onerror=alert(1)> \\[\\[Secret\\]\\] \\#tag \\| a \\| b \\|",
            "\\- not a list\n1\\. not ordered\n\\> not a quote\n\\```\n\\===\nindented\n2026\\) year",
            // The `!` can not join the link into an image.
            "Look\\![pic](https://evil.example/p.png)",
            "### \\# Fake \\<b>",
            // Only web addresses become links.
            "a script link and data",
            "back\\\\[slash](https://e.example/)",
            "bidi  gone, bell  gone",
        ]
    );
    // No raw HTML, no image, no wikilink is left anywhere.
    assert!(!text.contains("\n<") && !text.starts_with('<'));
    assert!(!text.replace("\\[", "").contains("[["));
}

#[test]
fn only_what_would_start_a_block_is_escaped_at_a_line_start() {
    for (line, escaped) in [
        ("- item", "\\- item"),
        ("-", "\\-"),
        ("-5 degrees", "-5 degrees"),
        ("--flag", "--flag"),
        ("---", "\\---"),
        ("* * *", "\\* * *"),
        ("*emphasis*", "*emphasis*"),
        ("+1 vote", "+1 vote"),
        ("+ plus", "\\+ plus"),
        ("> quote", "\\> quote"),
        (">no space", "\\>no space"),
        ("===", "\\==="),
        ("= x", "= x"),
        ("___", "\\___"),
        ("_under_", "_under_"),
        ("```", "\\```"),
        ("``x``", "``x``"),
        ("~~~", "\\~~~"),
        ("~~strike~~", "~~strike~~"),
        ("1. one", "1\\. one"),
        ("2026) year", "2026\\) year"),
        ("12.", "12\\."),
        ("3.50 each", "3.50 each"),
        ("1234567890. big", "1234567890. big"),
        ("plain", "plain"),
        ("", ""),
    ] {
        assert_eq!(line_start_escaped(line), escaped, "{line}");
    }
}

#[test]
fn a_cell_is_not_a_line_start() {
    let json = r##"{"k":"table","t":[{"r":[{"c":[[["3000.00"]],[["- dash\n1. one"]],[["# no heading"]]]}]}]}"##;
    let text = body(ExtractKind::Table, json);
    assert!(text.ends_with("\n| 3000.00 | - dash<br>1. one | \\# no heading |"), "{text}");
}

#[test]
fn a_list_can_not_start_deep_or_jump_levels() {
    let json = r#"{"k":"text","b":[
        {"t":"p","x":[["Intro"]]},
        {"t":"li","d":3,"x":[["orphan"]]},
        {"t":"li","d":5,"x":[["jump"]]},
        {"t":"li","d":0,"x":[["back\ncontinued"]]},
        {"t":"li","o":1,"d":1,"x":[["numbered\n- dash"]]}
    ]}"#;
    assert_eq!(
        body(ExtractKind::Text, json),
        "Intro\n\n- orphan\n    - jump\n- back\n  continued\n    1. numbered\n       \\- dash"
    );
}

#[test]
fn links_are_cleaned_merged_and_listed_in_order() {
    let json = r#"{"k":"links","l":[
        ["Home","https://example.com/"],
        ["Home again","https://example.com/"],
        ["Signed in","https://user:pass@example.com/a?token=SECRET&q=1#access_token=abc"],
        ["Same once cleaned","https://example.com/a?q=1&utm_source=news"],
        ["Script","javascript:alert(1)"],
        ["Data","data:text/html,hi"],
        ["File","file:///C:/Users/x/secret.txt"],
        ["Spaces","https://example.com/a b"],
        ["","https://example.org/empty"],
        ["A | B [x] <i>","https://example.org/a_(b)"],
        [42,"https://example.org/number-text"],
        "not an array",
        ["no address"]
    ],"cut":false}"#;
    let e = extract(ExtractKind::Links, json);
    assert_eq!(
        e.body,
        "- [Home](https://example.com/)\n\
         - [Signed in](https://example.com/a?q=1)\n\
         - [https://example.org/empty](https://example.org/empty)\n\
         - [A \\| B \\[x\\] \\<i>](https://example.org/a_%28b%29)\n\
         - [https://example.org/number-text](https://example.org/number-text)"
    );
    assert_eq!(e.count, 5);
    assert!(!e.body.contains("SECRET") && !e.body.contains("pass") && !e.body.contains("abc"));
}

#[test]
fn tables_become_markdown_tables_with_cells_escaped() {
    let json = r#"{"k":"table","t":[
        {"cap":"","r":[{"h":0,"c":[[["a|b"]],[["line one\nline two"]]]},{"h":0,"c":[[["only one"]]]}]},
        {"cap":"Second | table","r":[{"h":1,"c":[[["H"]]]},{"h":0,"c":[[["<script>x</script>"],["link","https://e.example/x|y"]]]}]},
        {"cap":"empty","r":[{"h":0,"c":[[[""]],[["  "]]]}]},
        {"cap":"no rows","r":[]},
        "not a table"
    ]}"#;
    let e = extract(ExtractKind::Table, json);
    assert_eq!(
        e.body,
        "|  |  |\n| --- | --- |\n| a\\|b | line one<br>line two |\n| only one |  |\n\n\
         Second \\| table\n\n| H |\n| --- |\n| \\<script>x\\</script>[link](https://e.example/x%7Cy) |"
    );
    assert_eq!(e.count, 2);
    // Every table line is one row: a cell can not add a row or a column.
    let parts: Vec<&str> = e.body.split("\n\n").collect();
    for (part, pipes) in [(parts[0], 3), (parts[2], 2)] {
        for line in part.lines() {
            assert_eq!(line.replace("\\|", "").matches('|').count(), pipes, "{line}");
        }
    }
}

#[test]
fn a_table_is_cut_to_its_columns_and_its_header_is_only_the_first_row() {
    let cells: Vec<String> = (0..100).map(|n| format!("[[\"c{n}\"]]")).collect();
    let json = format!(
        r#"{{"k":"table","t":[{{"r":[{{"h":0,"c":[{}]}},{{"h":1,"c":[[["late header"]]]}}]}}]}}"#,
        cells.join(",")
    );
    let e = extract(ExtractKind::Table, &json);
    let lines: Vec<&str> = e.body.lines().collect();
    assert!(e.cut);
    assert_eq!(lines[0].matches(" |").count(), MAX_COLUMNS);
    assert!(lines[0].trim_start_matches('|').trim_matches([' ', '|']).is_empty());
    assert_eq!(lines[2].matches(" |").count(), MAX_COLUMNS);
    assert!(lines[2].contains("| c63 |") && !lines[2].contains("c64"));
    // A header row that is not the first is an ordinary row.
    assert!(lines[3].starts_with("| late header |"));
}

#[test]
fn picked_items_become_a_list_with_their_links() {
    let json = r##"{"k":"list","i":[
        {"s":["First result","example.com","A summary - with dash"],"h":"https://example.com/1?fbclid=abc"},
        {"s":["- starts with dash","#2 second"],"h":""},
        {"s":[],"h":"https://example.com/3"},
        {"s":[],"h":""},
        {"s":["Only text"]},
        {"s":["Bad link"],"h":"javascript:void(0)"}
    ]}"##;
    let e = extract(ExtractKind::List, json);
    assert_eq!(
        e.body,
        "- [First result](https://example.com/1)\n  example.com\n  A summary - with dash\n\
         - \\- starts with dash\n  \\#2 second\n\
         - [https://example.com/3](https://example.com/3)\n\
         - Only text\n\
         - Bad link"
    );
    assert_eq!(e.count, 5);
}

#[test]
fn a_picked_item_links_its_link_text_where_a_line_holds_it() {
    let json = r##"{"k":"list","i":[
        {"s":["1.","Title here (site.com)","42 points | 7 comments"],"h":"https://example.com/t","t":"Title here"},
        {"s":["Wow!Pic","more"],"h":"https://e.com/p.png","t":"Pic"},
        {"s":["First line","Second"],"h":"https://e.com/x","t":"Not in any line"},
        {"s":["[[Fake]] title"],"h":"https://e.com/y","t":"[[Fake]]"}
    ]}"##;
    assert_eq!(
        body(ExtractKind::List, json),
        "- 1\\.\n  [Title here](https://example.com/t) (site.com)\n  42 points \\| 7 comments\n\
         - Wow\\![Pic](https://e.com/p.png)\n  more\n\
         - [First line](https://e.com/x)\n  Second\n\
         - [\\[\\[Fake\\]\\]](https://e.com/y) title"
    );
}

#[test]
fn nothing_found_saves_nothing() {
    for (kind, json) in [
        (ExtractKind::Text, r#"{"k":"text","b":[]}"#),
        (ExtractKind::Text, r#"{"k":"text","b":[{"t":"p","x":[["  "]]},{"t":"div"}]}"#),
        (ExtractKind::Text, r#"{"k":"text"}"#),
        (ExtractKind::Links, r#"{"k":"links","l":[["x","javascript:1"]]}"#),
        (ExtractKind::Table, r#"{"k":"table","t":[]}"#),
        (ExtractKind::List, r#"{"k":"list","i":[{"s":[]}]}"#),
    ] {
        assert_eq!(
            Extract::from_result(kind, json, page()),
            Err(ExtractError::Nothing(kind)),
            "{json}"
        );
    }
    assert_eq!(
        ExtractError::Nothing(ExtractKind::Table).to_string(),
        "No table was found on this page."
    );
}

#[test]
fn the_browsers_error_page_did_not_load() {
    for kind in ExtractKind::ALL {
        let json = format!(r#"{{"k":"{}","error":"not-loaded"}}"#, kind.id());
        assert_eq!(Extract::from_result(kind, &json, page()), Err(ExtractError::NotLoaded));
    }
    assert_eq!(ExtractError::NotLoaded.to_string(), "The page did not load.");
}

#[test]
fn what_the_scripts_do_not_return_is_refused() {
    let big = format!(r#"{{"k":"links","l":[["{}","https://e.com/"]]}}"#, "x".repeat(MAX_EXTRACT_RESULT_BYTES));
    for (kind, json) in [
        (ExtractKind::Text, r#"{"k":"links","l":[["a","https://e.com/"]]}"#),
        (ExtractKind::Text, "null"),
        (ExtractKind::Text, "[]"),
        (ExtractKind::Text, "\"text\""),
        (ExtractKind::Text, "not json"),
        (ExtractKind::Text, ""),
        (ExtractKind::Text, r#"{"k":"text","error":"TypeError: x","b":[{"t":"p","x":[["a"]]}]}"#),
        (ExtractKind::Links, big.as_str()),
    ] {
        let result = Extract::from_result(kind, json, page());
        assert!(matches!(result, Err(ExtractError::Unreadable(_))), "{}", &json[..json.len().min(80)]);
    }
    // Deep nesting is refused, not a crash.
    let deep = format!(r#"{{"k":"text","b":{}1{}}}"#, "[".repeat(10_000), "]".repeat(10_000));
    assert!(Extract::from_result(ExtractKind::Text, &deep, page()).is_err());
}

#[test]
fn a_huge_article_is_cut_at_a_block_and_says_so() {
    let paragraph = format!(r#"{{"t":"p","x":[["{}"]]}}"#, "a".repeat(1000));
    let json = format!(r#"{{"k":"text","b":[{}]}}"#, vec![paragraph; 2000].join(","));
    let e = extract(ExtractKind::Text, &json);
    assert!(e.cut);
    assert!(e.body.len() <= MAX_EXTRACT_BYTES);
    // Whole paragraphs only.
    assert!(e.body.split("\n\n").all(|p| p.len() == 1000));
    assert_eq!(e.body.split("\n\n").count(), e.count);
    assert!(e.count > 990 && e.count < 1000, "{}", e.count);
    assert!(e.to_markdown().ends_with("aaaa\n\n[The extract was cut here.]\n"));
}

#[test]
fn one_huge_block_is_cut_to_its_own_limit() {
    let json = format!(r#"{{"k":"text","b":[{{"t":"pre","s":"{}"}}]}}"#, "b".repeat(300_000));
    let e = extract(ExtractKind::Text, &json);
    assert!(e.cut);
    assert_eq!(e.count, 1);
    assert_eq!(e.body.matches('b').count(), MAX_BLOCK_CHARS);
    assert!(e.body.starts_with("```\n") && e.body.ends_with("\n```"));
}

#[test]
fn a_huge_table_is_cut_at_a_row() {
    let row = format!(r#"{{"c":[[["{}"]],[["x"]]]}}"#, "r".repeat(100));
    let json = format!(r#"{{"k":"table","t":[{{"r":[{}]}}]}}"#, vec![row; 20_000].join(","));
    let e = extract(ExtractKind::Table, &json);
    assert!(e.cut);
    assert!(e.body.len() <= MAX_EXTRACT_BYTES);
    assert!(e.body.lines().all(|line| line.starts_with("| ") && line.ends_with(" |")));
    assert!(e.body.ends_with("| x |"));
}

#[test]
fn the_page_saying_it_was_cut_is_kept() {
    let e = extract(ExtractKind::Links, r#"{"k":"links","l":[["a","https://e.com/"]],"cut":true}"#);
    assert!(e.cut);
    assert!(e.to_markdown().ends_with("- [a](https://e.com/)\n\n[The extract was cut here.]\n"));
    // A page that does not say so is not cut.
    let e = extract(ExtractKind::Links, r#"{"k":"links","l":[["a","https://e.com/"]],"cut":"yes"}"#);
    assert!(!e.cut);
}

#[test]
fn the_note_is_a_clip_with_its_kind() {
    let e = extract(ExtractKind::Links, r#"{"k":"links","l":[["a","https://e.com/"]]}"#);
    let note = e.to_markdown();
    assert!(note.contains("\nextract: links\n---\n"), "{note}");
    // The Clips view reads it as a clip, without a quote.
    let clip = Clip::from_markdown(&note).expect("a clip");
    assert_eq!(clip.url, "https://example.com/article");
    assert_eq!(clip.title, "An article");
    assert_eq!(clip.selection, "");
    assert_eq!(ExtractKind::of_note(&note), Some(ExtractKind::Links));
    assert_eq!(ExtractKind::of_note(&note.replace('\n', "\r\n")), Some(ExtractKind::Links));
    // A plain clip, another kind of note, or an unknown kind is none.
    assert_eq!(ExtractKind::of_note(&page().to_markdown()), None);
    assert_eq!(ExtractKind::of_note(&note.replace("type: clip", "type: note")), None);
    assert_eq!(ExtractKind::of_note(&note.replace("extract: links", "extract: images")), None);
    assert_eq!(ExtractKind::of_note("# no frontmatter\n"), None);
    assert_eq!(e.file_name(), "2026-11-29 An article.md");
}

#[test]
fn the_biggest_note_is_still_read_as_a_clip() {
    let at = UNIX_EPOCH + Duration::from_secs(1_795_936_320);
    let url = format!("https://example.com/{}", "p".repeat(2000));
    let paragraph = format!(r#"{{"t":"p","x":[["{}"]]}}"#, "あ".repeat(1000));
    let json = format!(r#"{{"k":"text","b":[{}]}}"#, vec![paragraph; 400].join(","));
    let e = Extract::from_result(ExtractKind::Text, &json, Clip::new(url, "T".repeat(300), "", at, 0)).unwrap();
    assert!(e.cut);
    // Under the 1 MiB the Clips view reads.
    assert!(e.to_markdown().len() < 1024 * 1024, "{}", e.to_markdown().len());
}

#[test]
fn an_extract_is_saved_in_clips_without_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    let folder = Workspace::open(dir.path()).unwrap();
    let e = extract(ExtractKind::Links, r#"{"k":"links","l":[["a","https://e.com/"]]}"#);
    let first = folder.save_extract(&e).unwrap();
    assert_eq!(first.as_str(), "clips/2026-11-29 An article.md");
    let text = std::fs::read_to_string(dir.path().join(first.as_str())).unwrap();
    assert_eq!(text, e.to_markdown());
    let second = folder.save_extract(&e).unwrap();
    assert_eq!(second.as_str(), "clips/2026-11-29 An article copy.md");
    assert_eq!(std::fs::read_to_string(dir.path().join(first.as_str())).unwrap(), text);

    // Not a web page: refused before anything is written.
    let other = tempfile::tempdir().unwrap();
    let folder = Workspace::open(other.path()).unwrap();
    let local = Extract {
        page: Clip::new("file:///C:/notes.txt", "Notes", "", page().clipped, 0),
        ..e
    };
    assert!(folder.save_extract(&local).is_err());
    assert!(!other.path().join("clips").exists());
}
