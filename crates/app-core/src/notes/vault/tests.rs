use std::collections::BTreeMap;

use super::*;
use crate::notes::LinkKind;

fn p(s: &str) -> RelPath {
    RelPath::new(s).unwrap()
}

fn vault(notes: &[(&str, &str)], files: &[&str]) -> Vault {
    let mut v = Vault::new();
    for (path, src) in notes {
        v.upsert_note(p(path), src, None);
    }
    for f in files {
        v.add_file(p(f));
    }
    v
}

fn note(path: &str) -> Resolved {
    Resolved::Note(p(path))
}

fn backlink_sources(v: &Vault, path: &str) -> Vec<String> {
    v.backlinks(&p(path))
        .into_iter()
        .map(|b| b.from.to_string())
        .collect()
}

#[test]
fn wiki_resolution_follows_obsidian() {
    let v = vault(
        &[
            ("a.md", "# Title A\n---"),
            ("folder/a.md", ""),
            ("folder/b.md", ""),
            ("other/B.md", "---\naliases: [Alias]\n---\n"),
            ("folder/sub/c.md", ""),
            ("x.excalidraw.md", ""),
            ("v1.2 release.md", ""),
            ("日本語/メモ.md", ""),
        ],
        &["img.png", "folder/doc.PDF", "LICENSE"],
    );
    let root = p("index.md");
    let in_folder = p("folder/b.md");
    let elsewhere = p("other/z.md");
    // Same folder first, then the shortest path.
    assert_eq!(v.resolve(&root, "a"), note("a.md"));
    assert_eq!(v.resolve(&in_folder, "a"), note("folder/a.md"));
    assert_eq!(v.resolve(&elsewhere, "a"), note("a.md"));
    assert_eq!(v.resolve(&root, "b"), note("other/B.md"));
    // Paths, letter case, extensions.
    assert_eq!(v.resolve(&root, "folder/a"), note("folder/a.md"));
    assert_eq!(v.resolve(&root, "FOLDER/A.MD"), note("folder/a.md"));
    assert_eq!(v.resolve(&root, "sub/c"), note("folder/sub/c.md"));
    assert_eq!(v.resolve(&root, "older/sub/c"), Resolved::Unresolved);
    assert_eq!(v.resolve(&root, "x.excalidraw"), note("x.excalidraw.md"));
    assert_eq!(v.resolve(&root, "v1.2 release"), note("v1.2 release.md"));
    assert_eq!(v.resolve(&root, "メモ"), note("日本語/メモ.md"));
    assert_eq!(v.resolve(&root, "a#Heading"), note("a.md"));
    // Files need their extension.
    assert_eq!(v.resolve(&root, "img.png"), Resolved::File(p("img.png")));
    assert_eq!(v.resolve(&root, "IMG.PNG"), Resolved::File(p("img.png")));
    assert_eq!(
        v.resolve(&root, "doc.pdf"),
        Resolved::File(p("folder/doc.PDF"))
    );
    assert_eq!(v.resolve(&root, "img"), Resolved::Unresolved);
    assert_eq!(v.resolve(&root, "LICENSE"), Resolved::File(p("LICENSE")));
    // Relative wiki targets, the note itself, aliases.
    assert_eq!(v.resolve(&in_folder, "./a"), note("folder/a.md"));
    assert_eq!(v.resolve(&in_folder, "../a"), note("a.md"));
    assert_eq!(v.resolve(&p("a.md"), ""), note("a.md"));
    assert_eq!(v.resolve(&p("missing.md"), ""), Resolved::Unresolved);
    assert_eq!(v.resolve(&root, "Alias"), Resolved::Unresolved);
    assert_eq!(v.resolve(&root, "../../escape"), Resolved::Unresolved);
    assert_eq!(v.resolve(&root, "/"), Resolved::Unresolved);
}

#[test]
fn markdown_resolution_is_relative_first() {
    let v = vault(
        &[
            ("a.md", ""),
            ("folder/a.md", ""),
            (
                "folder/b.md",
                "[x](a.md) [y](../a.md) [z](sub/c.md) [w](other/B.md) [v](c) ![i](../img.png) [n](nowhere.md)",
            ),
            ("folder/sub/c.md", ""),
            ("other/B.md", ""),
            ("index.md", "[c](c.md) [d](folder/sub/c.md)"),
        ],
        &["img.png"],
    );
    let out: Vec<Resolved> = v
        .outgoing(&p("folder/b.md"))
        .into_iter()
        .map(|l| l.resolved)
        .collect();
    assert_eq!(
        out,
        vec![
            note("folder/a.md"),
            note("a.md"),
            note("folder/sub/c.md"),
            note("other/B.md"),
            note("folder/sub/c.md"),
            Resolved::File(p("img.png")),
            Resolved::Unresolved,
        ]
    );
    let out: Vec<Resolved> = v
        .outgoing(&p("index.md"))
        .into_iter()
        .map(|l| l.resolved)
        .collect();
    assert_eq!(out, vec![note("folder/sub/c.md"), note("folder/sub/c.md")]);
    assert!(v.outgoing(&p("missing.md")).is_empty());
}

#[test]
fn backlinks_with_context() {
    let long = format!("{} [[Target]] {}", "前".repeat(300), "後".repeat(300));
    let v = vault(
        &[
            ("Target.md", "self [[Target]] and [[#Local]]"),
            (
                "one.md",
                "  see [[target|the target]] here  \nand ![[Target#Part]]",
            ),
            ("dir/two.md", "[md](../Target.md)"),
            ("three.md", "[[dir/Target]] goes elsewhere"),
            ("dir/Target.md", ""),
            ("long.md", &long),
            ("pic.md", "![[photo.jpg]]"),
        ],
        &["photo.jpg"],
    );
    let back = v.backlinks(&p("Target.md"));
    let got: Vec<(&str, usize, &str)> = back
        .iter()
        .map(|b| (b.from.as_str(), b.link.line, b.context.as_str()))
        .collect();
    assert_eq!(got[0], ("dir/two.md", 0, "[md](../Target.md)"));
    assert_eq!(got[1].0, "long.md");
    assert_eq!(got[2], ("one.md", 0, "see [[target|the target]] here"));
    assert_eq!(got[3], ("one.md", 1, "and ![[Target#Part]]"));
    assert_eq!(got.len(), 4, "{got:?}");
    assert_eq!(back[2].from_title, "one");
    assert_eq!(back[3].link.kind, LinkKind::WikiEmbed);
    let ctx = &back[1].context;
    assert!(ctx.chars().count() <= 202, "{}", ctx.chars().count());
    assert!(ctx.contains("[[Target]]") && ctx.starts_with('…') && ctx.ends_with('…'));
    assert_eq!(backlink_sources(&v, "dir/Target.md"), ["three.md"]);
    assert_eq!(backlink_sources(&v, "photo.jpg"), ["pic.md"]);
    assert!(v.backlinks(&p("nothing.md")).is_empty());
}

#[test]
fn links_follow_changes_in_any_order() {
    let mut v = vault(&[("a.md", "[[B]] [[c]]"), ("x/d.md", "[[b]]")], &[]);
    let names = |list: Vec<(String, Vec<RelPath>)>| -> Vec<(String, usize)> {
        list.into_iter().map(|(t, from)| (t, from.len())).collect()
    };
    assert_eq!(names(v.unresolved()), [(s("B"), 2), (s("c"), 1)]);

    // A new note resolves links that were unresolved.
    v.upsert_note(p("n/b.md"), "back to [[a]]", None);
    assert_eq!(names(v.unresolved()), [(s("c"), 1)]);
    assert_eq!(backlink_sources(&v, "n/b.md"), ["a.md", "x/d.md"]);
    assert_eq!(backlink_sources(&v, "a.md"), ["n/b.md"]);

    // A second note with the same name: x/d.md now links to the one in its
    // folder; for a.md both are as far, and path order picks n/b.md.
    v.upsert_note(p("x/b.md"), "", None);
    assert_eq!(backlink_sources(&v, "x/b.md"), ["x/d.md"]);
    assert_eq!(backlink_sources(&v, "n/b.md"), ["a.md"]);

    // Removing it sends the link back to the other one.
    assert!(v.remove(&p("x/b.md")));
    assert_eq!(backlink_sources(&v, "n/b.md"), ["a.md", "x/d.md"]);

    // Renaming the target folder keeps links resolved by name.
    assert!(v.rename(&p("n"), p("archive/n")));
    assert!(v.note(&p("n/b.md")).is_none());
    assert_eq!(backlink_sources(&v, "archive/n/b.md"), ["a.md", "x/d.md"]);

    // Renaming the note changes its name: the links are unresolved again.
    assert!(v.rename(&p("archive/n/b.md"), p("archive/n/renamed.md")));
    assert_eq!(names(v.unresolved()), [(s("B"), 2), (s("c"), 1)]);
    assert_eq!(v.note(&p("archive/n/renamed.md")).unwrap().title, "renamed");

    // Editing a note replaces its links.
    v.upsert_note(p("a.md"), "[[renamed]]", None);
    assert_eq!(names(v.unresolved()), [(s("b"), 1)]);
    assert_eq!(backlink_sources(&v, "archive/n/renamed.md"), ["a.md"]);

    // Removing a folder removes everything under it.
    assert!(v.remove(&p("archive")));
    assert_eq!(v.len(), 2);
    assert_eq!(names(v.unresolved()), [(s("b"), 1), (s("renamed"), 1)]);
    assert!(!v.remove(&p("archive")));
    assert!(!v.rename(&p("archive"), p("elsewhere")));
}

fn s(v: &str) -> String {
    v.to_owned()
}

#[test]
fn files_and_notes_replace_each_other() {
    let mut v = vault(&[("a.md", "![[pic.png]]")], &["pic.png"]);
    assert_eq!(v.file_count(), 1);
    assert_eq!(backlink_sources(&v, "pic.png"), ["a.md"]);
    v.upsert_note(p("pic.png"), "now a note", None);
    assert_eq!(v.file_count(), 0);
    assert_eq!(backlink_sources(&v, "pic.png"), ["a.md"]);
    assert_eq!(v.outgoing(&p("a.md"))[0].resolved, note("pic.png"));
    v.add_file(p("pic.png"));
    assert!(v.note(&p("pic.png")).is_none());
    assert_eq!(v.len(), 1);
    assert!(v.rename(&p("pic.png"), p("img/pic.png")));
    assert_eq!(v.files().collect::<Vec<_>>(), [&p("img/pic.png")]);
    assert_eq!(
        v.outgoing(&p("a.md"))[0].resolved,
        Resolved::File(p("img/pic.png"))
    );
    assert!(v.remove(&p("img/pic.png")));
    assert_eq!(v.outgoing(&p("a.md"))[0].resolved, Resolved::Unresolved);
}

#[test]
fn rename_into_itself_and_onto_existing() {
    let mut v = vault(
        &[("a/x.md", "[[y]]"), ("a/y.md", ""), ("b.md", "old")],
        &["a/f.txt"],
    );
    assert!(v.rename(&p("a"), p("a/inner")));
    let paths: Vec<&str> = v.notes().map(|n| n.path.as_str()).collect();
    assert_eq!(paths, ["a/inner/x.md", "a/inner/y.md", "b.md"]);
    assert_eq!(v.files().next().unwrap().as_str(), "a/inner/f.txt");
    assert!(v.rename(&p("a/inner/y.md"), p("b.md")));
    assert_eq!(v.note(&p("b.md")).unwrap().text, "");
    assert_eq!(v.len(), 2);
    assert!(v.rename(&p("b.md"), p("b.md")));
    assert!(!v.rename(&RelPath::root(), p("x")));
}

#[test]
fn tags_count_notes() {
    let v = vault(
        &[
            ("1.md", "#Project #project/alpha #会議"),
            ("2.md", "---\ntags: [project]\n---\n#other"),
            ("3.md", "#PROJECT/alpha #会議"),
        ],
        &[],
    );
    assert_eq!(
        v.tags(),
        [
            (s("Project"), 2),
            (s("project/alpha"), 2),
            (s("会議"), 2),
            (s("other"), 1),
        ]
    );
    let with =
        |t: &str| -> Vec<String> { v.notes_with_tag(t).iter().map(|p| p.to_string()).collect() };
    assert_eq!(with("project"), ["1.md", "2.md", "3.md"]);
    assert_eq!(with("#Project/Alpha"), ["1.md", "3.md"]);
    assert_eq!(with("proj"), Vec::<String>::new());
    assert_eq!(with("会議"), ["1.md", "3.md"]);
    assert!(with("").is_empty());
}

#[test]
fn graph_is_deterministic() {
    let v = vault(
        &[
            ("b.md", "[[a]] [[a]] [[b]] [[Ghost]] ![[pic.png]]"),
            ("a.md", "[[b]] [[ghost]] [[Zed]]"),
            ("c.md", ""),
        ],
        &["pic.png"],
    );
    let g = v.graph();
    let labels: Vec<(&str, NodeKind, usize)> = g
        .nodes
        .iter()
        .map(|n| (n.label.as_str(), n.kind, n.links))
        .collect();
    assert_eq!(
        labels,
        [
            ("a", NodeKind::Note, 3),
            ("b", NodeKind::Note, 2),
            ("c", NodeKind::Note, 0),
            ("ghost", NodeKind::Unresolved, 2),
            ("Zed", NodeKind::Unresolved, 1),
        ]
    );
    assert_eq!(g.edges, [(0, 1), (0, 3), (0, 4), (1, 3)]);
    assert_eq!(g.nodes[0].path, Some(p("a.md")));
    assert_eq!(g.nodes[3].path, None);
    assert_eq!(v.graph(), g);
}

#[test]
fn titles_and_large_notes() {
    let mut v = Vault::new();
    v.upsert_note(p("dir/My Note.md"), "no heading", None);
    v.upsert_note(p("t.md"), "# Real Title", None);
    assert_eq!(v.note(&p("dir/My Note.md")).unwrap().title, "My Note");
    assert_eq!(v.note(&p("t.md")).unwrap().title, "Real Title");
    let big = format!("[[t]] {}", "x".repeat(MAX_NOTE_TEXT));
    v.upsert_note(p("big.md"), &big, None);
    let n = v.note(&p("big.md")).unwrap();
    assert!(n.text_skipped && n.text.is_empty() && n.parsed.links.is_empty());
    assert_eq!(n.title, "big");
    assert!(v.backlinks(&p("t.md")).is_empty());
    assert!(!v.is_empty());
}

/// Random sequences of edits, compared after every step against a vault
/// built from scratch with the same final contents.
#[test]
fn incremental_index_matches_a_fresh_one() {
    let names = ["a", "B", "c", "d/a", "d/e", "f/g/a", "img.png", "x"];
    let folders = ["", "d", "f", "f/g", "h"];
    let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let mut model: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut v = Vault::new();
    for step in 0..600 {
        let folder = folders[next(folders.len())];
        let name = ["a", "b", "B", "c", "e", "g"][next(6)];
        let join = |f: &str, n: &str| {
            if f.is_empty() {
                n.to_owned()
            } else {
                format!("{f}/{n}")
            }
        };
        match next(10) {
            0..=3 => {
                let path = join(folder, &format!("{name}.md"));
                let mut src = String::new();
                for _ in 0..next(4) {
                    let target = names[next(names.len())];
                    let form = next(4);
                    match form {
                        0 => src.push_str(&format!("[[{target}]] ")),
                        1 => src.push_str(&format!("![[{target}]] ")),
                        2 => src.push_str(&format!("[l]({target}.md) ")),
                        _ => src.push_str(&format!("#{name} [[{target}#h|x]] ")),
                    }
                }
                v.upsert_note(p(&path), &src, None);
                model.insert(path, Some(src));
            }
            4 => {
                let path = join(folder, ["img.png", "x", "e.md"][next(3)]);
                v.add_file(p(&path));
                model.insert(path, None);
            }
            5 | 6 => {
                let target = if next(2) == 0 {
                    folder.to_owned()
                } else {
                    model
                        .keys()
                        .nth(next(model.len().max(1)))
                        .cloned()
                        .unwrap_or_default()
                };
                if target.is_empty() {
                    continue;
                }
                v.remove(&p(&target));
                model.retain(|k, _| !(k == &target || k.starts_with(&format!("{target}/"))));
            }
            _ => {
                let Some(from) = model.keys().nth(next(model.len().max(1))).cloned() else {
                    continue;
                };
                let from = if next(3) == 0 {
                    from.rsplit_once('/')
                        .map(|(d, _)| d.to_owned())
                        .unwrap_or(from)
                } else {
                    from
                };
                let to = join(
                    folders[next(folders.len())],
                    &format!("{name}{}", if from.ends_with(".md") { ".md" } else { "" }),
                );
                if from == to {
                    continue;
                }
                v.rename(&p(&from), p(&to));
                let moved: Vec<(String, Option<String>)> = model
                    .iter()
                    .filter(|(k, _)| *k == &from || k.starts_with(&format!("{from}/")))
                    .map(|(k, val)| (format!("{to}{}", &k[from.len()..]), val.clone()))
                    .collect();
                model.retain(|k, _| !(k == &from || k.starts_with(&format!("{from}/"))));
                model.extend(moved);
            }
        }
        let mut fresh = Vault::new();
        for (path, src) in &model {
            match src {
                Some(src) => fresh.upsert_note(p(path), src, None),
                None => fresh.add_file(p(path)),
            }
        }
        compare(&v, &fresh, step);
    }
}

fn compare(v: &Vault, fresh: &Vault, step: usize) {
    let notes: Vec<&Note> = v.notes().collect();
    let fresh_notes: Vec<&Note> = fresh.notes().collect();
    assert_eq!(notes, fresh_notes, "notes at step {step}");
    assert!(v.files().eq(fresh.files()), "files at step {step}");
    assert_eq!(
        v.unresolved(),
        fresh.unresolved(),
        "unresolved at step {step}"
    );
    assert_eq!(v.tags(), fresh.tags(), "tags at step {step}");
    assert_eq!(v.graph(), fresh.graph(), "graph at step {step}");
    for path in notes.iter().map(|n| &n.path).chain(v.files()) {
        assert_eq!(
            v.backlinks(path),
            fresh.backlinks(path),
            "backlinks of {path} at step {step}"
        );
        assert_eq!(
            v.outgoing(path),
            fresh.outgoing(path),
            "outgoing of {path} at step {step}"
        );
    }
}

#[test]
fn vault_is_shareable_across_threads() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Vault>();
}
