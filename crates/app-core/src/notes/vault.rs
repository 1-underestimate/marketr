//! The in-memory index of one workspace folder: its notes, its other files,
//! and what links where. Everything here can be rebuilt from the disk.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::SystemTime;

use crate::name::natural_cmp;
use crate::path::RelPath;

use super::parse::{Link, ParsedNote, parse};
use super::util::{
    PathKey, fold, last_component, line_around, parent_str, path_cmp, path_ends_with,
    strip_note_ext, window,
};

/// Notes larger than this many bytes are indexed by path and name only:
/// no text, links, tags or headings.
pub const MAX_NOTE_TEXT: usize = 1 << 20;

/// Longest backlink context, in characters.
const CONTEXT_CHARS: usize = 200;

/// One Markdown note of the vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub path: RelPath,
    /// The parsed title, else the file name without `.md` / `.markdown`.
    pub title: String,
    pub parsed: ParsedNote,
    /// The source the note was indexed from; the ranges in `parsed` point
    /// into it.
    pub text: String,
    pub modified: Option<SystemTime>,
    /// The note was larger than [`MAX_NOTE_TEXT`]: `text` and `parsed` are
    /// empty.
    pub text_skipped: bool,
}

/// Where a link target leads.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Resolved {
    Note(RelPath),
    /// A non-note file (an image, a PDF, ...).
    File(RelPath),
    Unresolved,
}

/// A link of a note together with where it leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedLink {
    pub link: Link,
    pub resolved: Resolved,
}

/// A link from another note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backlink {
    pub from: RelPath,
    pub from_title: String,
    pub link: Link,
    /// The line of the link, trimmed and cut to about 200 characters around
    /// the link (`…` marks a cut).
    pub context: String,
}

/// What a graph node stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NodeKind {
    Note,
    /// A link target with no note.
    Unresolved,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphNode {
    /// `None` for an unresolved target.
    pub path: Option<RelPath>,
    /// The note's title, or the target as first written.
    pub label: String,
    pub kind: NodeKind,
    /// How many edges touch the node (for sizing it).
    pub links: usize,
}

/// Notes and unresolved targets, linked. Edges are undirected
/// `(smaller index, larger index)`, one per linked pair, sorted; links to
/// non-note files and links of a note to itself are left out. Notes come
/// first in path order, then unresolved targets by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Graph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<(usize, usize)>,
}

/// A note plus what the index derives from it.
#[derive(Clone)]
pub(crate) struct Indexed {
    pub(crate) note: Note,
    pub(crate) folded: Folded,
    /// The name key of each link (see [`link_key`]), aligned with
    /// `note.parsed.links`.
    link_keys: Vec<Option<String>>,
}

/// Lowercased forms for case-insensitive matching.
#[derive(Clone)]
pub(crate) struct Folded {
    pub(crate) title: String,
    pub(crate) aliases: Vec<String>,
    pub(crate) path: String,
    pub(crate) tags: Vec<String>,
    pub(crate) headings: Vec<String>,
    /// `None` when folding changes nothing (no upper case in the text).
    text: Option<String>,
}

impl Folded {
    fn new(note: &Note) -> Self {
        let text = fold(&note.text);
        Folded {
            title: fold(&note.title),
            aliases: note.parsed.aliases.iter().map(|a| fold(a)).collect(),
            path: fold(note.path.as_str()),
            tags: note.parsed.tags.iter().map(|t| fold(t)).collect(),
            headings: note.parsed.headings.iter().map(|h| fold(&h.text)).collect(),
            text: (text != note.text).then_some(text),
        }
    }

    /// The folded text of `note` (the note this was made from).
    pub(crate) fn text<'a>(&'a self, note: &'a Note) -> &'a str {
        self.text.as_deref().unwrap_or(&note.text)
    }
}

impl Indexed {
    /// Parses `text` (unless it is larger than [`MAX_NOTE_TEXT`]).
    pub(crate) fn from_source(path: RelPath, text: String, modified: Option<SystemTime>) -> Self {
        if text.len() > MAX_NOTE_TEXT {
            return Self::skipped(path, modified);
        }
        let parsed = parse(&text);
        Self::build(path, text, parsed, modified, false)
    }

    /// A note too large to read: path and name only.
    pub(crate) fn skipped(path: RelPath, modified: Option<SystemTime>) -> Self {
        Self::build(path, String::new(), ParsedNote::default(), modified, true)
    }

    fn build(
        path: RelPath,
        text: String,
        parsed: ParsedNote,
        modified: Option<SystemTime>,
        text_skipped: bool,
    ) -> Self {
        let title = parsed
            .title
            .clone()
            .unwrap_or_else(|| stem(&path).to_owned());
        let link_keys = parsed.links.iter().map(link_key).collect();
        let note = Note {
            path,
            title,
            parsed,
            text,
            modified,
            text_skipped,
        };
        Indexed {
            folded: Folded::new(&note),
            note,
            link_keys,
        }
    }

    /// The same note under another path (the text is not parsed again).
    fn moved(mut self, path: RelPath) -> Self {
        self.note.path = path;
        if self.note.parsed.title.is_none() {
            self.note.title = stem(&self.note.path).to_owned();
            self.folded.title = fold(&self.note.title);
        }
        self.folded.path = fold(self.note.path.as_str());
        self
    }

    /// Distinct link keys, for the incoming-link index.
    fn distinct_keys(&self) -> HashSet<&str> {
        self.link_keys
            .iter()
            .flatten()
            .map(String::as_str)
            .collect()
    }
}

/// The file name without a note extension.
fn stem(path: &RelPath) -> &str {
    strip_note_ext(path.name().unwrap_or_default())
}

/// The key notes are found by: the folded file name without `.md`.
fn note_key(path: &RelPath) -> String {
    fold(stem(path))
}

/// The key files are found by: the folded file name.
fn file_key(path: &RelPath) -> String {
    fold(path.name().unwrap_or_default())
}

/// The name key a link can only resolve to: its target's last component,
/// folded, without `.md` (`None` for a link into the same note). A note or
/// file whose key differs can never be the link's destination, which keeps
/// the backlink lookup small.
fn link_key(link: &Link) -> Option<String> {
    let target = link.target.trim();
    let last = target.rsplit(['/', '\\']).next().unwrap_or(target);
    let key = fold(strip_note_ext(last));
    (!key.is_empty()).then_some(key)
}

/// One note or file under its name key.
#[derive(Clone)]
struct NameEntry {
    path: RelPath,
    /// Folded path; for notes without the note extension.
    folded: String,
}

/// The index of one workspace folder. See the [module docs](super).
///
/// Cloning copies every note's text: the shell shares one through an
/// `Arc` with its searches and clones it only when it changes while one
/// still runs.
#[derive(Clone, Default)]
pub struct Vault {
    pub(crate) notes: BTreeMap<PathKey, Indexed>,
    files: BTreeSet<PathKey>,
    note_names: HashMap<String, Vec<NameEntry>>,
    file_names: HashMap<String, Vec<NameEntry>>,
    /// Link key to the notes that have a link with that key.
    incoming: HashMap<String, HashSet<RelPath>>,
}

impl std::fmt::Debug for Vault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vault")
            .field("notes", &self.notes.len())
            .field("files", &self.files.len())
            .finish_non_exhaustive()
    }
}

impl Vault {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds or replaces the note at `path`, parsing `source`. A non-note
    /// file at the same path is replaced. `source` is kept as given: the
    /// ranges of the parsed links point into it.
    pub fn upsert_note(&mut self, path: RelPath, source: &str, modified: Option<SystemTime>) {
        self.put_note(Indexed::from_source(path, source.to_owned(), modified));
    }

    /// Adds a non-note file (a target for embeds and attachments). A note
    /// at the same path is removed.
    pub fn add_file(&mut self, path: RelPath) {
        self.take_note(&path);
        if self.files.insert(PathKey(path.clone())) {
            add_name(
                &mut self.file_names,
                file_key(&path),
                &path,
                fold(path.as_str()),
            );
        }
    }

    /// Removes a note, a file, or everything under a folder (the root
    /// removes everything). Returns true if anything was removed.
    pub fn remove(&mut self, path: &RelPath) -> bool {
        let mut removed = self.take_note(path).is_some() | self.take_file(path);
        for p in self.paths_under(path) {
            removed |= self.take_note(&p).is_some() | self.take_file(&p);
        }
        removed
    }

    /// Moves a note, a file or a folder's contents from `from` to `to`
    /// (what was at `to` is replaced). A note stays a note and a file a
    /// file, whatever the new extension. Returns true if anything moved.
    pub fn rename(&mut self, from: &RelPath, to: RelPath) -> bool {
        if from.is_root() || from == &to {
            return !from.is_root() && (self.contains(from) || !self.paths_under(from).is_empty());
        }
        let mut moves = vec![(from.clone(), to.clone())];
        for p in self.paths_under(from) {
            let rest = &p.as_str()[from.as_str().len() + 1..];
            let dest = if to.is_root() {
                RelPath::from_normalized(rest.to_owned())
            } else {
                RelPath::from_normalized(format!("{}/{rest}", to.as_str()))
            };
            moves.push((p, dest));
        }
        // Take everything out first so a move onto another moved path
        // (`a` to `a/b`) does not drop it.
        let mut taken = Vec::new();
        for (src, dest) in moves {
            if let Some(entry) = self.take_note(&src) {
                taken.push((Some(entry), dest));
            } else if self.take_file(&src) {
                taken.push((None, dest));
            }
        }
        let moved = !taken.is_empty();
        for (entry, dest) in taken {
            match entry {
                Some(entry) => self.put_note(entry.moved(dest)),
                None => self.add_file(dest),
            }
        }
        moved
    }

    /// The note at `path`.
    pub fn note(&self, path: &RelPath) -> Option<&Note> {
        self.notes.get(&PathKey(path.clone())).map(|e| &e.note)
    }

    /// All notes in natural path order.
    pub fn notes(&self) -> impl Iterator<Item = &Note> {
        self.notes.values().map(|e| &e.note)
    }

    /// All non-note files in natural path order.
    pub fn files(&self) -> impl Iterator<Item = &RelPath> {
        self.files.iter().map(|k| &k.0)
    }

    /// True if `path` is a note or a file of the vault.
    pub fn contains(&self, path: &RelPath) -> bool {
        let key = PathKey(path.clone());
        self.notes.contains_key(&key) || self.files.contains(&key)
    }

    /// Number of notes.
    pub fn len(&self) -> usize {
        self.notes.len()
    }

    /// True if there are no notes.
    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
    }

    /// Number of non-note files.
    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    /// Where a wiki link target written in the note `from` leads. A
    /// `#fragment` is ignored; an empty target is `from` itself.
    ///
    /// Like Obsidian's default: `Name`, `folder/Name`, `Name.md`, any letter
    /// case. Candidates are the notes whose path without `.md` is the target
    /// or ends with `/target`; one in the same folder as `from` wins, then
    /// the shortest path, then path order. Without a matching note, files
    /// are tried the same way (`image.png`). `./` and `../` targets are
    /// first tried relative to `from`'s folder. Aliases do not resolve.
    pub fn resolve(&self, from: &RelPath, target: &str) -> Resolved {
        let target = target.split('#').next().unwrap_or_default();
        self.resolve_target(from, target, false)
    }

    /// Where `link` (of the note `from`) leads: [`Vault::resolve`] for wiki
    /// links; Markdown links are tried relative to `from`'s folder first,
    /// then from the root, then by name.
    pub fn resolve_link(&self, from: &RelPath, link: &Link) -> Resolved {
        self.resolve_target(from, &link.target, link.kind.is_markdown())
    }

    /// The links of the note at `path`, in document order, with where they
    /// lead. Empty if there is no such note.
    pub fn outgoing(&self, path: &RelPath) -> Vec<ResolvedLink> {
        let Some(note) = self.note(path) else {
            return Vec::new();
        };
        note.parsed
            .links
            .iter()
            .map(|link| ResolvedLink {
                resolved: self.resolve_link(path, link),
                link: link.clone(),
            })
            .collect()
    }

    /// The links from other notes that lead to the note or file at `path`,
    /// by source path, then position. Links of the note to itself are left
    /// out.
    pub fn backlinks(&self, path: &RelPath) -> Vec<Backlink> {
        let key = PathKey(path.clone());
        let (name, want) = if self.notes.contains_key(&key) {
            (note_key(path), Resolved::Note(path.clone()))
        } else if self.files.contains(&key) {
            (file_key(path), Resolved::File(path.clone()))
        } else {
            return Vec::new();
        };
        let Some(sources) = self.incoming.get(&name) else {
            return Vec::new();
        };
        let mut sources: Vec<&RelPath> = sources.iter().filter(|s| *s != path).collect();
        sources.sort_by(|a, b| path_cmp(a, b));
        let mut out = Vec::new();
        for source in sources {
            let Some(entry) = self.notes.get(&PathKey(source.clone())) else {
                continue;
            };
            let note = &entry.note;
            for (link, link_name) in note.parsed.links.iter().zip(&entry.link_keys) {
                if link_name.as_deref() == Some(name.as_str())
                    && self.resolve_link(source, link) == want
                {
                    out.push(Backlink {
                        from: source.clone(),
                        from_title: note.title.clone(),
                        context: context(&note.text, link),
                        link: link.clone(),
                    });
                }
            }
        }
        out
    }

    /// Link targets that lead nowhere, each with the notes that link to it
    /// (in path order). Targets are grouped case-insensitively and shown as
    /// first written; sorted by name.
    pub fn unresolved(&self) -> Vec<(String, Vec<RelPath>)> {
        let notes: Vec<&Note> = self.notes().collect();
        // Sources as indices into `notes`: pushed in path order, so each
        // note is added once and the lists come out sorted.
        let mut groups: HashMap<String, (String, Vec<usize>)> = HashMap::new();
        for (i, note) in notes.iter().enumerate() {
            for link in &note.parsed.links {
                if link.target.is_empty()
                    || self.resolve_link(&note.path, link) != Resolved::Unresolved
                {
                    continue;
                }
                let group = groups
                    .entry(unresolved_key(&link.target))
                    .or_insert_with(|| (link.target.clone(), Vec::new()));
                if group.1.last() != Some(&i) {
                    group.1.push(i);
                }
            }
        }
        let mut out: Vec<(String, String, Vec<usize>)> = groups
            .into_iter()
            .map(|(key, (label, from))| (key, label, from))
            .collect();
        out.sort_by(|a, b| natural_cmp(&a.1, &b.1).then_with(|| a.0.cmp(&b.0)));
        out.into_iter()
            .map(|(_, label, from)| {
                let paths = from.into_iter().map(|i| notes[i].path.clone()).collect();
                (label, paths)
            })
            .collect()
    }

    /// Every tag with the number of notes that have it, most used first,
    /// then by name. Tags are counted case-insensitively and shown as first
    /// written (in path order). `a/b` counts only as `a/b`.
    pub fn tags(&self) -> Vec<(String, usize)> {
        let mut counts: HashMap<&str, (&str, usize)> = HashMap::new();
        for entry in self.notes.values() {
            for (tag, folded) in entry.note.parsed.tags.iter().zip(&entry.folded.tags) {
                counts.entry(folded.as_str()).or_insert((tag.as_str(), 0)).1 += 1;
            }
        }
        let mut out: Vec<(String, usize)> = counts
            .into_values()
            .map(|(tag, n)| (tag.to_owned(), n))
            .collect();
        out.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| natural_cmp(&a.0, &b.0))
                .then_with(|| a.0.cmp(&b.0))
        });
        out
    }

    /// Notes with the tag (without or with `#`, any case), in path order.
    /// Nested tags count for their parents: `a` also finds `a/b`.
    pub fn notes_with_tag(&self, tag: &str) -> Vec<RelPath> {
        let want = fold(tag.trim().trim_start_matches('#').trim_end_matches('/'));
        if want.is_empty() {
            return Vec::new();
        }
        self.notes
            .values()
            .filter(|e| e.folded.tags.iter().any(|t| tag_matches(t, &want)))
            .map(|e| e.note.path.clone())
            .collect()
    }

    /// The link graph of all notes and unresolved targets (see [`Graph`]).
    pub fn graph(&self) -> Graph {
        let index: HashMap<&RelPath, usize> = self
            .notes
            .values()
            .enumerate()
            .map(|(i, e)| (&e.note.path, i))
            .collect();
        let mut nodes: Vec<GraphNode> = self
            .notes
            .values()
            .map(|e| GraphNode {
                path: Some(e.note.path.clone()),
                label: e.note.title.clone(),
                kind: NodeKind::Note,
                links: 0,
            })
            .collect();
        let mut note_edges = BTreeSet::new();
        // Unresolved targets get their indices once all are known.
        let mut unresolved: HashMap<String, (String, Vec<usize>)> = HashMap::new();
        for (i, entry) in self.notes.values().enumerate() {
            let from = &entry.note.path;
            for link in &entry.note.parsed.links {
                if link.target.is_empty() {
                    continue;
                }
                match self.resolve_link(from, link) {
                    Resolved::Note(to) => {
                        if let Some(&j) = index.get(&to)
                            && i != j
                        {
                            note_edges.insert((i.min(j), i.max(j)));
                        }
                    }
                    Resolved::File(_) => {}
                    Resolved::Unresolved => unresolved
                        .entry(unresolved_key(&link.target))
                        .or_insert_with(|| (link.target.clone(), Vec::new()))
                        .1
                        .push(i),
                }
            }
        }
        let mut targets: Vec<(String, String, Vec<usize>)> = unresolved
            .into_iter()
            .map(|(key, (label, from))| (key, label, from))
            .collect();
        targets.sort_by(|a, b| natural_cmp(&a.1, &b.1).then_with(|| a.0.cmp(&b.0)));
        let mut edges: BTreeSet<(usize, usize)> = note_edges;
        for (_, label, from) in targets {
            let j = nodes.len();
            nodes.push(GraphNode {
                path: None,
                label,
                kind: NodeKind::Unresolved,
                links: 0,
            });
            for i in from {
                edges.insert((i, j));
            }
        }
        for &(a, b) in &edges {
            nodes[a].links += 1;
            nodes[b].links += 1;
        }
        Graph {
            nodes,
            edges: edges.into_iter().collect(),
        }
    }

    fn resolve_target(&self, from: &RelPath, target: &str, markdown: bool) -> Resolved {
        let target = target.trim();
        if target.is_empty() {
            return if self.notes.contains_key(&PathKey(from.clone())) {
                Resolved::Note(from.clone())
            } else {
                Resolved::Unresolved
            };
        }
        let dir = parent_str(from.as_str());
        if (markdown || target.starts_with("./") || target.starts_with("../"))
            && let Some(found) = join_relative(dir, target).and_then(|p| self.exact(&p))
        {
            return found;
        }
        if markdown && let Some(found) = join_relative("", target).and_then(|p| self.exact(&p)) {
            return found;
        }
        // By name: the target without `./`, `../` and empty components
        // (most targets are a plain name and skip the clean-up).
        let wanted = if target.contains(['/', '\\']) || target.starts_with('.') {
            let cleaned: Vec<&str> = target
                .split(['/', '\\'])
                .filter(|c| !matches!(*c, "" | "." | ".."))
                .collect();
            fold(&cleaned.join("/"))
        } else {
            fold(target)
        };
        if wanted.is_empty() {
            return Resolved::Unresolved;
        }
        let stem = strip_note_ext(&wanted);
        if let Some(path) = best(&self.note_names, stem, dir) {
            return Resolved::Note(path);
        }
        if let Some(path) = best(&self.file_names, &wanted, dir) {
            return Resolved::File(path);
        }
        Resolved::Unresolved
    }

    /// The note or file at exactly `path` (any letter case; a note also
    /// without its extension).
    fn exact(&self, path: &str) -> Option<Resolved> {
        let folded = fold(path);
        let stem = strip_note_ext(&folded);
        let pick = |entries: Option<&Vec<NameEntry>>, want: &str| {
            entries?
                .iter()
                .filter(|e| e.folded == want)
                .min_by(|a, b| path_cmp(&a.path, &b.path))
                .map(|e| e.path.clone())
        };
        if let Some(p) = pick(self.note_names.get(last_component(stem)), stem) {
            return Some(Resolved::Note(p));
        }
        pick(self.file_names.get(last_component(&folded)), &folded).map(Resolved::File)
    }

    /// Every note and file path strictly under the folder `dir`.
    fn paths_under(&self, dir: &RelPath) -> Vec<RelPath> {
        let under = |p: &&PathKey| p.0 != *dir && p.0.starts_with(dir);
        self.notes
            .keys()
            .filter(under)
            .chain(self.files.iter().filter(under))
            .map(|k| k.0.clone())
            .collect()
    }

    /// Inserts a note, replacing a note or file at its path.
    pub(crate) fn put_note(&mut self, entry: Indexed) {
        let path = entry.note.path.clone();
        self.take_file(&path);
        self.take_note(&path);
        add_name(
            &mut self.note_names,
            note_key(&path),
            &path,
            fold(strip_note_ext(path.as_str())),
        );
        for key in entry.distinct_keys() {
            self.incoming
                .entry(key.to_owned())
                .or_default()
                .insert(path.clone());
        }
        self.notes.insert(PathKey(path), entry);
    }

    fn take_note(&mut self, path: &RelPath) -> Option<Indexed> {
        let entry = self.notes.remove(&PathKey(path.clone()))?;
        remove_name(&mut self.note_names, &note_key(path), path);
        for key in entry.distinct_keys() {
            if let Some(set) = self.incoming.get_mut(key) {
                set.remove(path);
                if set.is_empty() {
                    self.incoming.remove(key);
                }
            }
        }
        Some(entry)
    }

    fn take_file(&mut self, path: &RelPath) -> bool {
        if !self.files.remove(&PathKey(path.clone())) {
            return false;
        }
        remove_name(&mut self.file_names, &file_key(path), path);
        true
    }
}

fn add_name(
    map: &mut HashMap<String, Vec<NameEntry>>,
    key: String,
    path: &RelPath,
    folded: String,
) {
    map.entry(key).or_default().push(NameEntry {
        path: path.clone(),
        folded,
    });
}

fn remove_name(map: &mut HashMap<String, Vec<NameEntry>>, key: &str, path: &RelPath) {
    if let Some(entries) = map.get_mut(key) {
        entries.retain(|e| e.path != *path);
        if entries.is_empty() {
            map.remove(key);
        }
    }
}

/// The best entry whose folded path is `want` or ends with `/want`: in the
/// folder `dir` first, then the fewest folders, then the shortest path,
/// then path order.
fn best(map: &HashMap<String, Vec<NameEntry>>, want: &str, dir: &str) -> Option<RelPath> {
    map.get(last_component(want))?
        .iter()
        .filter(|e| path_ends_with(&e.folded, want))
        .min_by(|a, b| {
            let rank = |e: &NameEntry| {
                let s = e.path.as_str();
                (parent_str(s) != dir, s.matches('/').count(), s.len())
            };
            rank(a)
                .cmp(&rank(b))
                .then_with(|| path_cmp(&a.path, &b.path))
        })
        .map(|e| e.path.clone())
}

/// `target` joined to the folder `dir`, with `.` and `..` applied; `None`
/// if it climbs above the root or names the root.
fn join_relative(dir: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|c| !c.is_empty()).collect();
    for comp in target.split(['/', '\\']) {
        match comp {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            c => parts.push(c),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// How unresolved targets are grouped: folded, `/` separators, no `.md`.
fn unresolved_key(target: &str) -> String {
    let mut key = fold(target.trim());
    if key.contains('\\') {
        key = key.replace('\\', "/");
    }
    key.truncate(strip_note_ext(&key).len());
    key
}

/// True if the folded tag `tag` is `want` or nested under it.
pub(crate) fn tag_matches(tag: &str, want: &str) -> bool {
    tag == want
        || (tag.len() > want.len() && tag.starts_with(want) && tag.as_bytes()[want.len()] == b'/')
}

/// The trimmed line of `link`, cut around it if long.
fn context(text: &str, link: &Link) -> String {
    let line_range = line_around(text, link.range.start);
    let line = &text[line_range.clone()];
    let trimmed = line.trim_start();
    let lead = line.len() - trimmed.len();
    let trimmed = trimmed.trim_end();
    let focus = (link.range.start - line_range.start).saturating_sub(lead);
    window(trimmed, focus, CONTEXT_CHARS).text
}

#[cfg(test)]
mod tests;
