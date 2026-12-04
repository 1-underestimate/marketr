use std::time::{Duration, SystemTime};

use super::*;

fn p(s: &str) -> RelPath {
    RelPath::new(s).unwrap()
}

fn at(secs: u64) -> Option<SystemTime> {
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
}

fn vault(notes: &[(&str, &str, u64)]) -> Vault {
    let mut v = Vault::new();
    for (path, src, secs) in notes {
        v.upsert_note(p(path), src, at(*secs));
    }
    v
}

fn paths(hits: &[SearchHit]) -> Vec<&str> {
    hits.iter().map(|h| h.path.as_str()).collect()
}

#[test]
fn query_terms() {
    use Term::*;
    let t = |s: &str| Text(s.to_owned());
    assert_eq!(
        parse_query(r#"  Foo "Two Words" TAG:#Proj/ path:"my dir" "tag:literal" tag: x"#),
        vec![
            t("foo"),
            t("two words"),
            Tag("proj".to_owned()),
            Path("my dir".to_owned()),
            t("tag:literal"),
            t("tag:"),
            t("x"),
        ]
    );
    assert_eq!(parse_query("\"unclosed phrase"), vec![t("unclosed phrase")]);
    assert!(parse_query("   \"\"  ").is_empty());
    assert_eq!(parse_query("tag:#"), Vec::new());
}

#[test]
fn every_term_must_match() {
    let v = vault(&[
        ("a.md", "alpha beta", 1),
        ("b.md", "alpha only", 2),
        ("c.md", "会議の議事録を書く", 3),
    ]);
    assert_eq!(paths(&v.search("ALPHA beta", 10)), ["a.md"]);
    assert_eq!(paths(&v.search("alpha", 10)), ["b.md", "a.md"]);
    assert_eq!(paths(&v.search("議事", 10)), ["c.md"]);
    assert_eq!(paths(&v.search("\"alpha beta\"", 10)), ["a.md"]);
    assert_eq!(paths(&v.search("\"beta alpha\"", 10)), Vec::<&str>::new());
    assert!(v.search("", 10).is_empty());
    assert!(v.search("   ", 10).is_empty());
    assert!(v.search("alpha", 0).is_empty());
    assert_eq!(v.search("alpha", 1).len(), 1);
}

#[test]
fn ranking() {
    let v = vault(&[
        (
            "body.md",
            "the word rocket appears in the body rocket rocket",
            9,
        ),
        ("heading.md", "## Rocket plans\ntext", 1),
        ("alias.md", "---\naliases: [Rocket science]\n---\n", 1),
        ("title.md", "# Rocket\n", 1),
        ("prefix.md", "# Rocketry\n", 1),
        ("older.md", "rocket", 1),
        ("newer.md", "rocket", 5),
    ]);
    assert_eq!(
        paths(&v.search("rocket", 10)),
        [
            "title.md",
            "prefix.md",
            "alias.md",
            "heading.md",
            "body.md",
            "newer.md",
            "older.md"
        ]
    );
    let hits = v.search("rocket", 10);
    assert!(hits.windows(2).all(|w| w[0].score >= w[1].score));
    assert_eq!(hits[0].title, "Rocket");
}

#[test]
fn filters() {
    let v = vault(&[
        ("work/a.md", "#project/alpha meeting", 1),
        ("work/b.md", "#Project meeting", 2),
        ("home/c.md", "#projector meeting", 3),
        ("home/d.md", "nothing", 4),
    ]);
    assert_eq!(
        paths(&v.search("tag:project", 10)),
        ["work/b.md", "work/a.md"]
    );
    assert_eq!(
        paths(&v.search("tag:project/alpha meeting", 10)),
        ["work/a.md"]
    );
    assert_eq!(paths(&v.search("path:HOME meeting", 10)), ["home/c.md"]);
    assert_eq!(
        paths(&v.search("path:home", 10)),
        ["home/d.md", "home/c.md"]
    );
    // A filter-only query has no snippets.
    assert!(v.search("tag:project", 10)[0].snippets.is_empty());
    // A text term that names a tag matches it too.
    assert_eq!(paths(&v.search("#projector", 10)), ["home/c.md"]);
}

#[test]
fn snippets_point_at_matches() {
    let long = format!("{}needle{}", "あ".repeat(200), "い".repeat(200));
    let src = format!(
        "# Title\n\n  First NEEDLE and needle  \r\nnone\n{long}\nthird needle\nfourth needle\n"
    );
    let v = vault(&[("n.md", &src, 1)]);
    let hit = &v.search("needle", 10)[0];
    assert_eq!(hit.snippets.len(), 3);
    let s0 = &hit.snippets[0];
    assert_eq!((s0.line, s0.text.as_str()), (2, "First NEEDLE and needle"));
    let found: Vec<&str> = s0.ranges.iter().map(|r| &s0.text[r.clone()]).collect();
    assert_eq!(found, ["NEEDLE", "needle"]);
    let s1 = &hit.snippets[1];
    assert_eq!(s1.line, 4);
    assert!(s1.text.chars().count() <= SNIPPET_CHARS + 2);
    assert!(s1.text.starts_with('…') && s1.text.ends_with('…'));
    assert_eq!(&s1.text[s1.ranges[0].clone()], "needle");
    assert_eq!(hit.snippets[2].line, 5);

    // Several terms, overlapping matches merged; case folding that changes
    // lengths keeps ranges on the original characters.
    let v = vault(&[("m.md", "İstanbul ISTANBUL straße", 1)]);
    let hit = &v.search("stan straße", 10)[0];
    let s = &hit.snippets[0];
    let found: Vec<&str> = s.ranges.iter().map(|r| &s.text[r.clone()]).collect();
    assert_eq!(found, ["stan", "STAN", "straße"]);
    let v = vault(&[("o.md", "abcabc", 1)]);
    let s = &v.search("abc bca", 10)[0].snippets[0];
    assert_eq!(s.ranges.len(), 1);
    assert_eq!(s.ranges[0], 0..6);
}

#[test]
fn suggestions() {
    let v = vault(&[
        ("Projects/Rocket Plan.md", "", 3),
        ("rocket.md", "", 1),
        ("misc/notes.md", "---\naliases: [Launch Rocket]\n---\n", 2),
        ("deep/r-o-c-k-e-t.md", "", 4),
        ("other.md", "", 5),
    ]);
    let rocket = v.suggest("rocket", 10);
    let got: Vec<(&str, SuggestField)> =
        rocket.iter().map(|s| (s.path.as_str(), s.field)).collect();
    assert_eq!(
        got,
        [
            ("rocket.md", SuggestField::Title),
            ("Projects/Rocket Plan.md", SuggestField::Title),
            ("misc/notes.md", SuggestField::Alias),
            ("deep/r-o-c-k-e-t.md", SuggestField::Title),
        ]
    );
    for s in v.suggest("rocket", 10) {
        let matched: String = s.ranges.iter().map(|r| &s.text[r.clone()]).collect();
        assert_eq!(matched.to_lowercase(), "rocket", "{s:?}");
    }
    let alias = &v.suggest("launch", 1)[0];
    assert_eq!(
        (alias.field, alias.text.as_str()),
        (SuggestField::Alias, "Launch Rocket")
    );
    let path = &v.suggest("projects/rp", 1)[0];
    assert_eq!(
        (path.field, path.text.as_str()),
        (SuggestField::Path, "Projects/Rocket Plan.md")
    );
    // Empty text: the most recently modified notes.
    let recent: Vec<String> = v
        .suggest("", 3)
        .into_iter()
        .map(|s| s.path.to_string())
        .collect();
    assert_eq!(
        recent,
        ["other.md", "deep/r-o-c-k-e-t.md", "Projects/Rocket Plan.md"]
    );
    assert!(v.suggest("zzz", 10).is_empty());
    // Japanese and a query longer than any title.
    let v = vault(&[("日本語のメモ.md", "", 1)]);
    assert_eq!(v.suggest("日本メモ", 5).len(), 1);
    assert!(v.suggest(&"x".repeat(500), 5).is_empty());
}

#[test]
fn grouped_search_keeps_the_best_of_each_group_in_the_search_order() {
    let v = vault(&[
        ("clips/a.md", "launch page", 5),
        ("clips/b.md", "launch again", 6),
        ("clips/c.md", "launch once more", 7),
        ("notes/Launch.md", "plan", 1),
        ("notes/x.md", "the launch is near", 2),
        ("skip/y.md", "launch", 9),
    ]);
    let group = |note: &Note| match note.path.as_str().split('/').next() {
        Some("skip") => None,
        Some("clips") => Some(1),
        _ => Some(0),
    };
    let hits = v.search_grouped("launch", 2, group);
    let found: Vec<(i32, &str)> = hits.iter().map(|(g, hit)| (*g, hit.path.as_str())).collect();
    // The title match first, then newer before older; two per group; the
    // left-out group is not searched at all.
    assert_eq!(
        found,
        [(0, "notes/Launch.md"), (1, "clips/c.md"), (1, "clips/b.md"), (0, "notes/x.md")]
    );
    // The line that matched comes with each hit, as `search` gives it.
    let near = hits.iter().find(|(_, hit)| hit.path.as_str() == "notes/x.md").unwrap();
    assert_eq!(near.1.snippets[0].line, 0);
    assert_eq!(near.1.snippets[0].text, "the launch is near");
    // The same ranking as the plain search, group by group.
    let plain: Vec<String> = v.search("launch", 10).into_iter().map(|hit| hit.path.to_string()).collect();
    assert_eq!(plain[0], "notes/Launch.md");
    assert!(v.search_grouped("", 5, group).is_empty());
    assert!(v.search_grouped("launch", 0, group).is_empty());
    // Japanese without spaces, several words in any order.
    let v = vault(&[("j.md", "明日の発表の資料をまとめる", 1)]);
    let hits = v.search_grouped("資料 発表", 5, |_| Some(()));
    assert_eq!(hits.len(), 1);
}

#[test]
fn a_cloned_vault_stays_as_it_was() {
    let mut v = vault(&[("a.md", "alpha", 1)]);
    let copy = v.clone();
    v.upsert_note(p("b.md"), "alpha too", at(2));
    assert_eq!(v.len(), 2);
    assert_eq!(copy.len(), 1);
    assert_eq!(paths(&copy.search("alpha", 10)), ["a.md"]);
}
