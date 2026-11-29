use super::*;

fn links(src: &str) -> Vec<Link> {
    parse(src).links
}

/// `(kind, target, fragment, alias)` of every link.
fn summary(src: &str) -> Vec<(LinkKind, String, Option<String>, Option<String>)> {
    links(src)
        .into_iter()
        .map(|l| (l.kind, l.target, l.fragment, l.alias))
        .collect()
}

fn tags(src: &str) -> Vec<String> {
    parse(src).tags
}

fn s(v: &str) -> String {
    v.to_owned()
}

fn some(v: &str) -> Option<String> {
    Some(v.to_owned())
}

#[test]
fn wiki_links() {
    use LinkKind::*;
    let src = "[[Note]] [[Note|Shown]] [[Note#Heading]] [[Note#^block1]] [[#Local]] ![[pic.png|200]] [[a/b/Deep.md#H1#H2|x]]";
    assert_eq!(
        summary(src),
        vec![
            (Wiki, s("Note"), None, None),
            (Wiki, s("Note"), None, some("Shown")),
            (Wiki, s("Note"), some("Heading"), None),
            (Wiki, s("Note"), some("^block1"), None),
            (Wiki, s(""), some("Local"), None),
            (WikiEmbed, s("pic.png"), None, some("200")),
            (Wiki, s("a/b/Deep.md"), some("H1#H2"), some("x")),
        ]
    );
    for l in links(src) {
        let text = &src[l.range.clone()];
        assert!(text.ends_with("]]"), "{text}");
        assert!(text.starts_with("[[") || text.starts_with("![["), "{text}");
    }
    // Tables escape the pipe.
    assert_eq!(
        summary("| [[Note\\|Alias]] |"),
        vec![(Wiki, s("Note"), None, some("Alias"))]
    );
    // Whitespace is trimmed; empty links are not links.
    assert_eq!(summary("[[  spaced  |  a  ]]")[0].1, "spaced");
    assert!(links("[[]] [[ ]] [[|x]] [[#]]").is_empty());
    // Brackets inside are not allowed; the inner link is found.
    assert_eq!(
        summary("[[a [[b]] c]] [[x]y]]"),
        vec![(Wiki, s("b"), None, None)]
    );
    assert_eq!(summary("[[[x]]]")[0].1, "x");
    assert!(links("[[not\nclosed]]").is_empty());
}

#[test]
fn markdown_links() {
    use LinkKind::*;
    let src = "[Text](notes/a.md) ![Alt](img/p.png) [w](https://x.com/a.md) [m](mailto:a@b.c) [h](#Local) [c](C:/x.md) [pr](//host/x.md)";
    assert_eq!(
        summary(src),
        vec![
            (Markdown, s("notes/a.md"), None, some("Text")),
            (MarkdownImage, s("img/p.png"), None, some("Alt")),
        ]
    );
    assert_eq!(
        summary(
            "[a](My%20Note.md#Some%20Heading) [b](<With Space.md>) [c](../up.md \"title\") [d](x_(1).md) [](e.md) [f](%E3%83%A1%E3%83%A2.md) [g](bad%zz.md)"
        ),
        vec![
            (Markdown, s("My Note.md"), some("Some Heading"), some("a")),
            (Markdown, s("With Space.md"), None, some("b")),
            (Markdown, s("../up.md"), None, some("c")),
            (Markdown, s("x_(1).md"), None, some("d")),
            (Markdown, s("e.md"), None, None),
            (Markdown, s("メモ.md"), None, some("f")),
            (Markdown, s("bad%zz.md"), None, some("g")),
        ]
    );
    let l = &links("see [the note](a.md 'T') now")[0];
    assert_eq!(
        &"see [the note](a.md 'T') now"[l.range.clone()],
        "[the note](a.md 'T')"
    );
    // Not links: no destination, spaces without angle brackets, unclosed.
    assert!(links("[a] (b.md) [a](b c.md) [a](b.md [x](").is_empty());
    // A URL's text is skipped, not scanned for tags.
    assert!(tags("[see #tag](https://x.com)").is_empty());
}

#[test]
fn ranges_and_lines() {
    let src = "first\r\nsecond [[A]]\r\n\r\n- ![[B]] and [c](c.md)\n";
    let l = links(src);
    assert_eq!(l.len(), 3);
    assert_eq!((l[0].line, &src[l[0].range.clone()]), (1, "[[A]]"));
    assert_eq!((l[1].line, &src[l[1].range.clone()]), (3, "![[B]]"));
    assert_eq!((l[2].line, &src[l[2].range.clone()]), (3, "[c](c.md)"));
    let h = parse("x\n## Two ##\n").headings;
    assert_eq!(h[0].range, 2..11);
    assert_eq!(h[0].line, 1);
}

#[test]
fn headings() {
    let src = "# One\n##   Two  ##\n###### Six\n####### Seven\n#tag\n    # indented code?\n   # three spaces\n#\n## #\n# C# notes\n```\n# in code\n```\n";
    let parsed = parse(src);
    let got: Vec<(u8, &str)> = parsed
        .headings
        .iter()
        .map(|h| (h.level, h.text.as_str()))
        .collect();
    assert_eq!(
        got,
        vec![
            (1, "One"),
            (2, "Two"),
            (6, "Six"),
            (1, "three spaces"),
            (1, "C# notes"),
        ]
    );
    assert_eq!(tags(src), ["tag"]);
}

#[test]
fn title() {
    assert_eq!(
        parse("---\ntitle: Front\n---\n# Heading\n")
            .title
            .as_deref(),
        Some("Front")
    );
    assert_eq!(
        parse("## Sub\n# Main\n# Second\n").title.as_deref(),
        Some("Main")
    );
    assert_eq!(parse("## Only sub\ntext").title, None);
    assert_eq!(parse("").title, None);
    let p = parse("\u{feff}---\ntitle: With BOM\naliases: [x]\n---\nbody #t");
    assert_eq!(p.title.as_deref(), Some("With BOM"));
    assert_eq!(p.aliases, ["x"]);
    assert_eq!(p.frontmatter, Some(3..40));
    assert_eq!(p.tags, ["t"]);
}

#[test]
fn tag_rules() {
    assert_eq!(
        tags(
            "#start mid #two, #three. (#paren) a#b #日本語タグ #ネスト/子 #y2024 #2024 #a-b_c #trail/ #１２"
        ),
        [
            "start",
            "two",
            "three",
            "日本語タグ",
            "ネスト/子",
            "y2024",
            "a-b_c",
            "trail"
        ]
    );
    // Ideographic space counts as whitespace.
    assert_eq!(tags("メモ\u{3000}#会議"), ["会議"]);
    // De-duplicated case-insensitively, first spelling kept; frontmatter first.
    assert_eq!(
        tags("---\ntags: [Project, z]\n---\n#project #Other #other #Z"),
        ["Project", "z", "Other"]
    );
    // URLs, headings and entities are not tags.
    assert!(tags("https://x.com/#frag &#123; ## heading-ish\n").is_empty());
    assert!(tags("\\#escaped").is_empty());
    assert_eq!(tags("#emoji🎉tail"), ["emoji"]);
}

#[test]
fn code_and_comments_hide_everything() {
    let src = r#"
```js
[[in fence]] #infence
```
~~~~
[[tilde]]
~~~
still code ```
~~~~
````md
```
[[nested fence]]
```
````
> ```
> [[quoted code]]
> ```
- item
    ```
    [[list code]]
    ```
`[[inline]]` ``code with ` tick [[x]]`` `#notag`
%%[[commented]] #c%% and <!-- [[html]] #h -->
%%
multi-line [[comment]]
%%
\[[escaped]] \![[not embed]]
[[visible]] #visible
"#;
    let found: Vec<String> = links(src).into_iter().map(|l| l.target).collect();
    assert_eq!(found, ["not embed", "visible"]);
    assert_eq!(links(src)[0].kind, LinkKind::Wiki);
    assert_eq!(tags(src), ["visible"]);
}

#[test]
fn code_spans_follow_paragraphs() {
    // A span may continue on the next line of the same paragraph...
    assert!(links("`a\n[[x]] b`").is_empty());
    // ...but not across a blank line, so the backtick is literal.
    assert_eq!(links("`a\n\n[[x]]").len(), 1);
    // An unmatched run is literal; a run of another length does not close it.
    assert_eq!(links("``` not a fence `` [[y]]").len(), 1);
    assert_eq!(links("``` x `` [[y]] ```").len(), 0);
    assert_eq!(links("`` [[z]] ` ``x``").len(), 0);
    assert_eq!(links("a ` b [[w]]").len(), 1);
    // Unclosed fence: the rest is code.
    assert!(links("```\n[[a]]\n").is_empty());
    // Unclosed comment: the rest is hidden.
    assert!(links("%% open\n[[a]]").is_empty());
    assert!(links("<!-- open\n[[a]]").is_empty());
}

/// Feeds odd and generated inputs: nothing panics, and every range is on
/// character boundaries inside the source.
#[test]
fn odd_inputs_never_panic() {
    let fixed = [
        "",
        "[",
        "[[",
        "]]",
        "![",
        "![[",
        "[]()",
        "[a](",
        "[a](<",
        "[a](<b",
        "#",
        "##",
        "\\",
        "`",
        "``",
        "```",
        "~~~",
        "%",
        "%%",
        "<!--",
        "<!-",
        "---",
        "---\n",
        "---\n---",
        "\u{feff}",
        "\u{feff}---\n",
        "\r\n\r\n",
        "\r",
        "#\u{1F600}",
        "[[\u{1F600}]]",
        "[[日本語|別名]]",
        "#日本語\r\n[[a]]\r",
        "[x](%)",
        "[x](%E3)",
        "[x](%E3%8)",
        "[x](a.md \"unterminated)",
        "[x](a.md (paren)",
        "`a\n\n`",
        "# \u{3000}",
        "[[a\\]]",
        "![x](<a>)",
        "[x](\\",
        "> > ```\n> > [[a]]",
    ];
    for src in fixed {
        check(src);
    }
    // Long runs stay linear (a quadratic scan would take minutes here).
    for unit in ["[", "[[", "`", "``", "[a", "](", "#a ", "\\[", "![", "[[a]"] {
        check(&unit.repeat(20_000));
    }
    // Generated mixtures of the special characters.
    let alphabet: Vec<char> = "[]()!#`~%<>-\\|^ \n\r\tあ日🎉a1.:/\"'*_".chars().collect();
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    for _ in 0..2000 {
        let mut src = String::new();
        let len = (seed % 64) as usize;
        for _ in 0..len {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            src.push(alphabet[(seed % alphabet.len() as u64) as usize]);
        }
        check(&src);
    }
}

fn check(src: &str) {
    let p = parse(src);
    let ok = |r: &Range<usize>| {
        r.start <= r.end
            && r.end <= src.len()
            && src.is_char_boundary(r.start)
            && src.is_char_boundary(r.end)
    };
    for l in &p.links {
        assert!(ok(&l.range), "{src:?}: {l:?}");
        assert!(l.line <= src.matches('\n').count(), "{src:?}");
    }
    for h in &p.headings {
        assert!(ok(&h.range), "{src:?}: {h:?}");
    }
    if let Some(fm) = &p.frontmatter {
        assert!(ok(fm), "{src:?}");
    }
}
