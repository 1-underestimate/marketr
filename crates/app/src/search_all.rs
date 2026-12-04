//! Search Everything as data: what one box finds in the open folder and in
//! the app, grouped by kind, and where each result goes. Pure, tested
//! without a window; `shell/search_box` runs `run` off the UI thread and
//! draws the list.
//!
//! The folder's notes, clips, posts and the texts beside boards come from
//! the notes index (`Vault::search_grouped`), which already holds their
//! text, so nothing is read from disk again; boards by name, pictures,
//! videos and every other file from its list of files. The app's part
//! (commands, guide pages, sections and open pages) is handed in. Matching
//! is the notes search's everywhere: every word of the query, case-folded,
//! as a substring, in any order, so Japanese needs no spaces.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use app_core::boards::BOARDS_DIR;
use app_core::posts::{POSTS_DIR, PostStatus};
use app_core::{Note, SearchHit, Vault};

use crate::commands::Command;
use crate::guide::{self, Lang, PAGES};
use crate::viewer;

/// What a result is. The groups come in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Note,
    Clip,
    Post,
    Board,
    /// Any other file of the folder: pictures, videos, PDFs.
    File,
    /// A section, or a page open in a Browser tab.
    Open,
    Guide,
    Command,
}

impl Kind {
    /// The order of the groups.
    pub const ORDER: [Kind; 8] = [
        Kind::Note,
        Kind::Clip,
        Kind::Post,
        Kind::Board,
        Kind::File,
        Kind::Open,
        Kind::Guide,
        Kind::Command,
    ];

    /// The group's name over its rows.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Note => "Notes",
            Kind::Clip => "Clips",
            Kind::Post => "Posts",
            Kind::Board => "Boards",
            Kind::File => "Files",
            Kind::Open => "Open",
            Kind::Guide => "Guide",
            Kind::Command => "Commands",
        }
    }

    /// How many results the group shows when every kind is searched; a
    /// kind searched alone shows up to `ALONE`.
    pub fn limit_among_others(self) -> usize {
        match self {
            Kind::Note => 5,
            Kind::Command => 4,
            Kind::Clip | Kind::Post | Kind::Board | Kind::File | Kind::Open | Kind::Guide => 3,
        }
    }
}

/// Results a kind searched alone shows at most. The list draws only the
/// rows in view.
pub const ALONE: usize = 60;
/// Rows of things opened lately while nothing is typed.
pub const RECENT_ROWS: usize = 6;
/// Things opened lately that are remembered (in memory, for this run).
pub const RECENT_KEEP: usize = 20;

/// What the chips under the field narrow the search to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Filter {
    All,
    Notes,
    Clips,
    Posts,
    /// Files and boards.
    Files,
    Commands,
    Guide,
}

impl Filter {
    /// The chips, in the order Tab steps through them.
    pub const ALL: [Filter; 7] = [
        Filter::All,
        Filter::Notes,
        Filter::Clips,
        Filter::Posts,
        Filter::Files,
        Filter::Commands,
        Filter::Guide,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Notes => "Notes",
            Filter::Clips => "Clips",
            Filter::Posts => "Posts",
            Filter::Files => "Files",
            Filter::Commands => "Commands",
            Filter::Guide => "Guide",
        }
    }

    /// The chip after this one (Tab), round at the end.
    pub fn next(self) -> Filter {
        let at = Self::ALL.iter().position(|filter| *filter == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }

    /// The chip before this one (Shift+Tab), round at the start.
    pub fn previous(self) -> Filter {
        let at = Self::ALL.iter().position(|filter| *filter == self).unwrap_or(0);
        Self::ALL[(at + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    /// Whether results of `kind` show under this chip.
    pub fn shows(self, kind: Kind) -> bool {
        match self {
            Filter::All => true,
            Filter::Notes => kind == Kind::Note,
            Filter::Clips => kind == Kind::Clip,
            Filter::Posts => kind == Kind::Post,
            Filter::Files => matches!(kind, Kind::File | Kind::Board),
            Filter::Commands => kind == Kind::Command,
            Filter::Guide => kind == Kind::Guide,
        }
    }

    /// How many results of `kind` show under this chip.
    fn limit(self, kind: Kind) -> usize {
        match self {
            Filter::All => kind.limit_among_others(),
            _ => ALONE,
        }
    }
}

/// What the box asks for: the words typed, under a chip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    pub text: String,
    pub filter: Filter,
}

impl Query {
    /// The words `typed` under the chip `chosen`. A leading `>` asks for
    /// commands whatever the chip, as in other editors.
    pub fn new(typed: &str, chosen: Filter) -> Query {
        match typed.trim_start().strip_prefix('>') {
            Some(rest) => Query {
                text: rest.trim().to_string(),
                filter: Filter::Commands,
            },
            None => Query {
                text: typed.trim().to_string(),
                filter: chosen,
            },
        }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

/// Where a result goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A note, in Notes, at the line that matched (from 0).
    Note { path: String, line: Option<usize> },
    /// A clip: its note, as a row of the Clips view opens it.
    Clip { path: String },
    /// A post, in Post Draft.
    Post { path: String },
    /// A board by name, in Storyboard.
    Board { name: String },
    /// Any other file, the way the file tree opens it.
    File { path: String },
    Command(Command),
    /// A page of the guide, at a heading of it in `lang` (the slug a link
    /// to it uses).
    Guide {
        page: usize,
        lang: Lang,
        heading: Option<String>,
    },
    /// A section, by id.
    Section { id: u32 },
    /// A page open in a Browser tab: section id, pane id, tab id.
    Page { section: u32, pane: u32, tab: usize },
}

impl Target {
    /// Whether `other` leads to the same thing, a note's line aside: one
    /// row for it among the things opened lately.
    pub fn same_place(&self, other: &Target) -> bool {
        match (self, other) {
            (Target::Note { path: a, .. }, Target::Note { path: b, .. }) => a == b,
            _ => self == other,
        }
    }

    /// The file it is, for one that is a file of the folder.
    pub fn path(&self) -> Option<&str> {
        match self {
            Target::Note { path, .. }
            | Target::Clip { path }
            | Target::Post { path }
            | Target::File { path } => Some(path),
            _ => None,
        }
    }
}

/// One result: what it is, its name, a quieter line under it (the line
/// that matched, where it is, its key) and where it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub kind: Kind,
    pub title: String,
    pub detail: String,
    pub target: Target,
}

impl Hit {
    /// The icon its row shows, from the bundled Lucide set.
    pub fn icon(&self) -> &'static str {
        match &self.target {
            Target::Note { .. } => "icons/file-text.svg",
            Target::Clip { .. } => "icons/bookmark.svg",
            Target::Post { .. } => "icons/square-pen.svg",
            Target::Board { .. } => "icons/clapperboard.svg",
            Target::File { path } => viewer::classify(file_name(path)).icon_path(),
            Target::Command(command) => command.icon_path(),
            Target::Guide { .. } => "icons/circle-question-mark.svg",
            Target::Section { .. } => "icons/layers.svg",
            Target::Page { .. } => "icons/globe.svg",
        }
    }
}

/// A group of results under its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// What was opened lately, then the notes changed lately: shown while
    /// nothing is typed.
    Recent,
    Kind(Kind),
}

impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Group::Recent => "Recent",
            Group::Kind(kind) => kind.label(),
        }
    }
}

/// What a search found, group by group in the fixed order, best first
/// inside each.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub groups: Vec<(Group, Vec<Hit>)>,
}

impl Found {
    pub fn is_empty(&self) -> bool {
        self.groups.iter().all(|(_, hits)| hits.is_empty())
    }

    /// The `row`th result of the `group`th group.
    pub fn hit(&self, group: usize, row: usize) -> Option<&Hit> {
        self.groups.get(group)?.1.get(row)
    }

    /// Results in all.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.groups.iter().map(|(_, hits)| hits.len()).sum()
    }

    fn push(&mut self, group: Group, hits: Vec<Hit>) {
        if !hits.is_empty() {
            self.groups.push((group, hits));
        }
    }
}

/// A command as the palette lists it.
#[derive(Clone, Debug)]
pub struct CommandEntry {
    pub command: Command,
    /// `Category: Title`, as the palette shows it.
    pub label: String,
    folded_label: String,
    folded_id: String,
}

impl CommandEntry {
    pub fn new(command: Command, label: String) -> Self {
        Self {
            folded_label: fold(&label),
            folded_id: fold(&command.id()),
            command,
            label,
        }
    }
}

/// Something open in the app.
#[derive(Clone, Debug)]
pub enum OpenEntry {
    Section { id: u32, name: String },
    /// A page of a Browser tab.
    Page {
        section: u32,
        pane: u32,
        tab: usize,
        title: String,
        url: String,
    },
}

/// What a search looks through, handed to the thread that runs it.
#[derive(Clone)]
pub struct Sources {
    /// The open folder's notes index; `None` with no folder open.
    pub vault: Option<Arc<Vault>>,
    pub commands: Arc<Vec<CommandEntry>>,
    pub open: Arc<Vec<OpenEntry>>,
    /// What was opened lately, newest first.
    pub recent: Vec<Hit>,
    /// The language the guide shows in.
    pub lang: Lang,
}

/// What a search found, or `None` when `cancel` was set meanwhile (a newer
/// key came): its results would only be dropped.
pub fn run(sources: &Sources, query: &Query, cancel: &AtomicBool) -> Option<Found> {
    if query.is_empty() {
        return Some(browse(sources, query.filter));
    }
    let terms = terms(&query.text);
    let filter = query.filter;
    let mut found = Found::default();
    let vault = sources.vault.as_deref();

    // The folder's notes of every kind, in one pass over the index.
    let note_kinds = [Kind::Note, Kind::Clip, Kind::Post, Kind::Board];
    let mut notes: Vec<(Kind, Hit)> = Vec::new();
    if let Some(vault) = vault
        && note_kinds.iter().any(|kind| filter.shows(*kind))
    {
        let limit = note_kinds
            .iter()
            .filter(|kind| filter.shows(**kind))
            .map(|kind| filter.limit(*kind))
            .max()
            .unwrap_or(0);
        let hits = vault.search_grouped(&query.text, limit, |note| {
            let kind = note_kind(note);
            filter.shows(kind).then_some(kind)
        });
        for (kind, hit) in hits {
            if let Some(note) = vault.note(&hit.path) {
                notes.push((kind, note_hit(kind, note, &hit)));
            }
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    for kind in [Kind::Note, Kind::Clip, Kind::Post] {
        let hits: Vec<Hit> = notes
            .iter()
            .filter(|(of, _)| *of == kind)
            .map(|(_, hit)| hit.clone())
            .take(filter.limit(kind))
            .collect();
        found.push(Group::Kind(kind), hits);
    }

    // Boards by name first, then by the text beside them; files by name.
    let (board_names, files) = match vault {
        Some(vault) if filter.shows(Kind::File) || filter.shows(Kind::Board) => {
            match_files(vault, &terms, filter, cancel)?
        }
        _ => (Vec::new(), Vec::new()),
    };
    let mut boards = board_names;
    for (_, hit) in notes.iter().filter(|(kind, _)| *kind == Kind::Board) {
        if !boards.iter().any(|board| board.target == hit.target) {
            boards.push(hit.clone());
        }
    }
    boards.truncate(filter.limit(Kind::Board));
    found.push(Group::Kind(Kind::Board), boards);
    found.push(Group::Kind(Kind::File), files);
    if cancel.load(Ordering::Relaxed) {
        return None;
    }

    if filter.shows(Kind::Open) {
        found.push(Group::Kind(Kind::Open), match_open(&sources.open, &terms, filter.limit(Kind::Open)));
    }
    if filter.shows(Kind::Guide) {
        found.push(Group::Kind(Kind::Guide), match_guide(sources.lang, &terms, filter.limit(Kind::Guide)));
    }
    if filter.shows(Kind::Command) {
        found.push(Group::Kind(Kind::Command), match_commands(&sources.commands, &terms, filter.limit(Kind::Command)));
    }
    // Always the same order, whichever were found first.
    found.groups.sort_by_key(|(group, _)| match group {
        Group::Recent => 0,
        Group::Kind(kind) => 1 + Kind::ORDER.iter().position(|other| other == kind).unwrap_or(Kind::ORDER.len()),
    });
    Some(found)
}

/// With nothing typed: what was opened lately, then the notes changed
/// lately (every chip but one kind's); the newest of a kind, every file,
/// every command or every guide page under that kind's chip.
fn browse(sources: &Sources, filter: Filter) -> Found {
    let vault = sources.vault.as_deref();
    let mut found = Found::default();
    let newest = |kind: Kind, n: usize, skip: &[Hit]| -> Vec<Hit> {
        let Some(vault) = vault else {
            return Vec::new();
        };
        let mut notes: Vec<&Note> = vault
            .notes()
            .filter(|note| filter.shows(note_kind(note)) && (kind == Kind::Note || note_kind(note) == kind))
            .filter(|note| !skip.iter().any(|hit| hit.target.path() == Some(note.path.as_str())))
            .collect();
        notes.sort_by(|a, b| b.modified.cmp(&a.modified));
        notes
            .into_iter()
            .take(n)
            .map(|note| {
                let kind = note_kind(note);
                note_hit(kind, note, &no_match(note))
            })
            .collect()
    };
    match filter {
        Filter::All => {
            let mut recent: Vec<Hit> = sources
                .recent
                .iter()
                .filter(|hit| still_there(vault, hit))
                .take(RECENT_ROWS)
                .cloned()
                .collect();
            if recent.len() < RECENT_ROWS {
                let more = newest(Kind::Note, RECENT_ROWS - recent.len(), &recent);
                recent.extend(more);
            }
            found.push(Group::Recent, recent);
        }
        Filter::Notes => found.push(Group::Kind(Kind::Note), newest(Kind::Note, ALONE, &[])),
        Filter::Clips => found.push(Group::Kind(Kind::Clip), newest(Kind::Clip, ALONE, &[])),
        Filter::Posts => found.push(Group::Kind(Kind::Post), newest(Kind::Post, ALONE, &[])),
        Filter::Files => {
            if let Some(vault) = vault {
                let (boards, files) = match_files(vault, &[], filter, &AtomicBool::new(false)).unwrap_or_default();
                found.push(Group::Kind(Kind::Board), boards);
                found.push(Group::Kind(Kind::File), files);
            }
        }
        Filter::Commands => {
            found.push(Group::Kind(Kind::Command), match_commands(&sources.commands, &[], ALONE));
        }
        Filter::Guide => found.push(Group::Kind(Kind::Guide), match_guide(sources.lang, &[], ALONE)),
    }
    found
}

/// Whether a thing opened lately is still in the folder, as far as the
/// index knows (a file renamed or trashed since is left out).
fn still_there(vault: Option<&Vault>, hit: &Hit) -> bool {
    match vault {
        Some(vault) => in_folder(vault, &hit.target),
        None => hit.target.path().is_none() && !matches!(hit.target, Target::Board { .. }),
    }
}

/// Whether what `target` leads to is still in the folder, as the index
/// knows it now: a note, a clip, a post or a file by its path, a board by
/// its file or the text beside it. What is not a file of the folder (a
/// command, a guide page, a section, a page) is not asked about here.
pub fn in_folder(vault: &Vault, target: &Target) -> bool {
    let indexed = |path: &str| app_core::RelPath::new(path).is_ok_and(|path| vault.contains(&path));
    match target {
        Target::Board { name } => {
            indexed(&format!("{BOARDS_DIR}/{name}.json")) || indexed(&format!("{BOARDS_DIR}/{name}.md"))
        }
        _ => target.path().is_none_or(indexed),
    }
}

/// What the status bar says when a result has gone between the search and
/// the choice: what is in the way, and the way out. Nothing opens instead.
pub fn gone_sentence(target: &Target) -> &'static str {
    match target {
        Target::Section { .. } => "That section is closed now. Search again to see what is open.",
        Target::Page { .. } => "That page is closed now. Search again to see what is open.",
        Target::Board { .. } => "That board is no longer in the folder. Search again to find it where it is now.",
        _ => "That file is no longer in the folder. Search again to find it where it is now.",
    }
}

/// A hit for a note found by no words: no line to show.
fn no_match(note: &Note) -> SearchHit {
    SearchHit {
        path: note.path.clone(),
        title: note.title.clone(),
        score: 0,
        snippets: Vec::new(),
    }
}

// --- The folder ---------------------------------------------------------

/// What a note of the folder is: a clip (`type: clip`), a post
/// (`type: post` in `posts/`), the text beside a board (`boards/<name>.md`)
/// or a plain note.
pub fn note_kind(note: &Note) -> Kind {
    let path = note.path.as_str();
    if board_of(path, ".md").is_some() {
        return Kind::Board;
    }
    match front_field(note, "type") {
        Some(kind) if kind.eq_ignore_ascii_case("clip") => Kind::Clip,
        Some(kind) if kind.eq_ignore_ascii_case("post") && is_under(path, POSTS_DIR) => Kind::Post,
        _ => Kind::Note,
    }
}

/// The board whose file (`ending` `.json`) or text beside it (`.md`) is
/// at `path`: `boards/<name><ending>`, right in `boards/`.
fn board_of<'a>(path: &'a str, ending: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(BOARDS_DIR)?.strip_prefix('/')?;
    let name = rest.strip_suffix(ending)?;
    (!name.is_empty() && !name.contains('/')).then_some(name)
}

fn is_under(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

/// The value of a top-level `key: value` line of the note's frontmatter,
/// without the quotes around it.
fn front_field<'a>(note: &'a Note, key: &str) -> Option<&'a str> {
    let block = note.text.get(note.parsed.frontmatter.clone()?)?;
    block.lines().skip(1).find_map(|line| {
        let value = line.strip_prefix(key)?.strip_prefix(':')?.trim();
        Some(unquote(value))
    })
}

fn unquote(value: &str) -> &str {
    for quote in ['"', '\''] {
        if let Some(inner) = value.strip_prefix(quote).and_then(|rest| rest.strip_suffix(quote)) {
            return inner;
        }
    }
    value
}

/// How many lines the frontmatter takes: a line before that is in it.
fn front_lines(note: &Note) -> usize {
    note.parsed
        .frontmatter
        .as_ref()
        .and_then(|range| note.text.get(..range.end))
        .map_or(0, |head| head.matches('\n').count())
}

/// The line to show and go to: the first that matched below the
/// frontmatter and is not the title heading itself, else none.
fn body_snippet<'a>(note: &Note, hit: &'a SearchHit) -> Option<&'a app_core::Snippet> {
    let body = front_lines(note);
    let heading = format!("# {}", note.title);
    hit.snippets
        .iter()
        .find(|snippet| snippet.line >= body && snippet.text != heading)
}

/// The row of a note of `kind` that `hit` found.
fn note_hit(kind: Kind, note: &Note, hit: &SearchHit) -> Hit {
    let path = note.path.as_str().to_string();
    let snippet = body_snippet(note, hit);
    let line = snippet.map(|snippet| snippet.text.clone());
    match kind {
        Kind::Clip => {
            let host = front_field(note, "url").and_then(host).unwrap_or_default().to_string();
            let title = if note.title.trim().is_empty() { host.clone() } else { note.title.clone() };
            Hit {
                kind,
                title,
                detail: line.unwrap_or(host),
                target: Target::Clip { path },
            }
        }
        Kind::Post => {
            let status = front_field(note, "status").and_then(PostStatus::parse).unwrap_or_default();
            let mut parts = vec![status.label().to_string()];
            if let Some(campaign) = front_field(note, "campaign").filter(|campaign| !campaign.is_empty()) {
                parts.push(campaign.to_string());
            }
            parts.extend(line);
            Hit {
                kind,
                title: note.title.clone(),
                detail: parts.join(" \u{b7} "),
                target: Target::Post { path },
            }
        }
        Kind::Board => {
            let name = board_of(&path, ".md").unwrap_or_default().to_string();
            Hit {
                kind,
                title: name.clone(),
                detail: line.unwrap_or_else(|| path.clone()),
                target: Target::Board { name },
            }
        }
        _ => Hit {
            kind: Kind::Note,
            title: note.title.clone(),
            detail: line.unwrap_or_else(|| path.clone()),
            target: Target::Note {
                line: snippet.map(|snippet| snippet.line),
                path,
            },
        },
    }
}

/// The site of a web address without `www.`; `None` for anything else.
fn host(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?.split(':').next()?;
    let host = host.strip_prefix("www.").unwrap_or(host);
    (!host.is_empty()).then_some(host)
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Boards (by name) and the other files (by name, then by path) that hold
/// every term, best first; all of them in path order for no terms.
/// `None` when cancelled.
fn match_files(vault: &Vault, terms: &[Term], filter: Filter, cancel: &AtomicBool) -> Option<(Vec<Hit>, Vec<Hit>)> {
    let mut boards: Vec<(u32, Hit)> = Vec::new();
    let mut files: Vec<(u32, Hit)> = Vec::new();
    for (index, path) in vault.files().enumerate() {
        if index % 1024 == 0 && cancel.load(Ordering::Relaxed) {
            return None;
        }
        let path = path.as_str();
        if let Some(name) = board_of(path, ".json") {
            if !filter.shows(Kind::Board) {
                continue;
            }
            let Some(score) = score(&[(&fold(name), NAME)], terms, Some(path)) else {
                continue;
            };
            boards.push((
                score,
                Hit {
                    kind: Kind::Board,
                    title: name.to_string(),
                    detail: path.to_string(),
                    target: Target::Board { name: name.to_string() },
                },
            ));
            continue;
        }
        if !filter.shows(Kind::File) {
            continue;
        }
        let name = file_name(path);
        let folded = fold(path);
        let Some(score) = score(&[(&fold(name), NAME), (&folded, PART)], terms, Some(path)) else {
            continue;
        };
        files.push((
            score,
            Hit {
                kind: Kind::File,
                title: name.to_string(),
                detail: path.to_string(),
                target: Target::File { path: path.to_string() },
            },
        ));
    }
    Some((best(boards, filter.limit(Kind::Board)), best(files, filter.limit(Kind::File))))
}

/// The `limit` best, highest score first; equal ones keep their order.
fn best(mut scored: Vec<(u32, Hit)>, limit: usize) -> Vec<Hit> {
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().take(limit).map(|(_, hit)| hit).collect()
}

// --- The app -------------------------------------------------------------

fn match_open(open: &[OpenEntry], terms: &[Term], limit: usize) -> Vec<Hit> {
    let scored = open
        .iter()
        .filter_map(|entry| match entry {
            OpenEntry::Section { id, name } => {
                let score = score(&[(&fold(name), NAME)], terms, None)?;
                Some((
                    score,
                    Hit {
                        kind: Kind::Open,
                        title: name.clone(),
                        detail: "Section".to_string(),
                        target: Target::Section { id: *id },
                    },
                ))
            }
            OpenEntry::Page {
                section,
                pane,
                tab,
                title,
                url,
            } => {
                let score = score(&[(&fold(title), NAME), (&fold(url), PART)], terms, None)?;
                Some((
                    score,
                    Hit {
                        kind: Kind::Open,
                        title: title.clone(),
                        detail: url.clone(),
                        target: Target::Page {
                            section: *section,
                            pane: *pane,
                            tab: *tab,
                        },
                    },
                ))
            }
        })
        .collect();
    best(scored, limit)
}

fn match_commands(commands: &[CommandEntry], terms: &[Term], limit: usize) -> Vec<Hit> {
    let scored = commands
        .iter()
        .filter_map(|entry| {
            let score = score(&[(&entry.folded_label, NAME), (&entry.folded_id, ID)], terms, None)?;
            Some((
                score,
                Hit {
                    kind: Kind::Command,
                    title: entry.label.clone(),
                    detail: String::new(),
                    target: Target::Command(entry.command),
                },
            ))
        })
        .collect();
    best(scored, limit)
}

/// One place of the guide a search can find: a page, or a heading of it.
struct GuidePlace {
    page: usize,
    lang: Lang,
    /// The slug of the heading; `None` for the page itself.
    heading: Option<String>,
    title: String,
    /// The page's title; for a page, its title in the other language too.
    page_title: &'static str,
    folded: Vec<String>,
}

/// The guide's pages and their headings in `lang`, made once: the guide is
/// compiled into the app.
fn guide_places(lang: Lang) -> &'static [GuidePlace] {
    static PLACES: OnceLock<[Vec<GuidePlace>; 2]> = OnceLock::new();
    let all = PLACES.get_or_init(|| Lang::ALL.map(guide_places_in));
    let at = Lang::ALL.iter().position(|other| *other == lang).unwrap_or(0);
    &all[at]
}

fn guide_places_in(lang: Lang) -> Vec<GuidePlace> {
    let mut places = Vec::new();
    for (index, page) in PAGES.iter().enumerate() {
        let title = page.title(lang);
        places.push(GuidePlace {
            page: index,
            lang,
            heading: None,
            title: title.to_string(),
            page_title: title,
            folded: vec![fold(title), fold(page.title(lang.other()))],
        });
        let shown = guide::shown(page, lang);
        if shown.fallback {
            continue;
        }
        for (slug, range) in guide::headings(&shown.text) {
            let line = shown.text.get(range).unwrap_or_default();
            let text = line.trim_start().trim_start_matches('#').trim().trim_end_matches('#').trim();
            if text.is_empty() || fold(text) == fold(title) {
                continue;
            }
            places.push(GuidePlace {
                page: index,
                lang,
                heading: Some(slug),
                title: text.to_string(),
                page_title: title,
                folded: vec![fold(text)],
            });
        }
    }
    places
}

/// Pages by their title (in either language), headings by their text, in
/// the guide's language; a page before its headings among equals.
fn match_guide(lang: Lang, terms: &[Term], limit: usize) -> Vec<Hit> {
    let scored = guide_places(lang)
        .iter()
        .filter(|place| !terms.is_empty() || place.heading.is_none())
        .filter_map(|place| {
            let weight = if place.heading.is_none() { NAME } else { PART };
            let fields: Vec<(&str, u32)> = place.folded.iter().map(|text| (text.as_str(), weight)).collect();
            let score = score(&fields, terms, None)?;
            Some((
                score,
                Hit {
                    kind: Kind::Guide,
                    title: place.title.clone(),
                    detail: match place.heading {
                        Some(_) => place.page_title.to_string(),
                        None => "Guide".to_string(),
                    },
                    target: Target::Guide {
                        page: place.page,
                        lang: place.lang,
                        heading: place.heading.clone(),
                    },
                },
            ))
        })
        .collect();
    best(scored, limit)
}

// --- Matching -------------------------------------------------------------

/// A match in a name (a title, a file name, a command).
const NAME: u32 = 100;
/// A match in a part around it (a path, an address, a heading).
const PART: u32 = 30;
/// A match in a command's id only.
const ID: u32 = 10;
/// Extra for a field that starts with the term, and for one that is it.
const PREFIX: u32 = 20;
const EXACT: u32 = 40;

/// A word of the query, folded. Split as the notes search splits it.
#[derive(Debug, PartialEq, Eq)]
enum Term {
    Text(String),
    /// `tag:name`: only notes have tags.
    Tag,
    /// `path:text`: matches the path of a file.
    Path(String),
}

/// The words of `query`: split on spaces; `"quoted phrases"` stay one;
/// unquoted `tag:` and `path:` make filters.
fn terms(query: &str) -> Vec<Term> {
    let mut terms = Vec::new();
    let mut chars = query.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        if chars.peek().is_none() {
            return terms;
        }
        let quoted = chars.peek() == Some(&'"');
        let mut token = String::new();
        while let Some(&c) = chars.peek() {
            if c == '"' {
                chars.next();
                for c in chars.by_ref() {
                    if c == '"' {
                        break;
                    }
                    token.push(c);
                }
            } else if c.is_whitespace() {
                break;
            } else {
                token.push(c);
                chars.next();
            }
        }
        let prefixed = |prefix: &str| {
            (!quoted && token.len() > prefix.len() && token.is_char_boundary(prefix.len()))
                .then(|| &token[..prefix.len()])
                .filter(|head| head.eq_ignore_ascii_case(prefix))
                .map(|_| token[prefix.len()..].to_string())
        };
        if prefixed("tag:").is_some() {
            terms.push(Term::Tag);
        } else if let Some(path) = prefixed("path:") {
            terms.push(Term::Path(fold(&path)));
        } else if !token.is_empty() {
            terms.push(Term::Text(fold(&token)));
        }
    }
}

/// Lower case, as the notes index folds (any script).
fn fold(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

/// The score of something whose folded `fields` hold every term (each in
/// its best field, a start or a whole field counting more), else `None`.
/// No terms: everything, at 0. `path`: what a `path:` term looks in; with
/// none, such a term finds nothing.
fn score(fields: &[(&str, u32)], terms: &[Term], path: Option<&str>) -> Option<u32> {
    let mut total = 0;
    for term in terms {
        match term {
            Term::Tag => return None,
            Term::Path(part) => {
                if !fold(path?).contains(part.as_str()) {
                    return None;
                }
            }
            Term::Text(text) => {
                let best = fields
                    .iter()
                    .filter(|(field, _)| field.contains(text.as_str()))
                    .map(|(field, weight)| {
                        let bonus = if *field == text {
                            EXACT
                        } else if field.starts_with(text.as_str()) {
                            PREFIX
                        } else {
                            0
                        };
                        weight + bonus
                    })
                    .max()?;
                total += best;
            }
        }
    }
    Some(total)
}

// --- Things opened lately ------------------------------------------------

/// What was opened lately, newest first: kept in memory for this run only
/// (nothing is written), one row per place.
#[derive(Clone, Debug, Default)]
pub struct Recent {
    hits: Vec<Hit>,
}

impl Recent {
    /// `hit` was opened now. A command is not a place and is not kept.
    pub fn opened(&mut self, hit: Hit) {
        if matches!(hit.target, Target::Command(_)) {
            return;
        }
        self.hits.retain(|other| !other.target.same_place(&hit.target));
        self.hits.insert(0, hit);
        self.hits.truncate(RECENT_KEEP);
    }

    pub fn list(&self) -> Vec<Hit> {
        self.hits.clone()
    }
}

// --- Searches as keys come ------------------------------------------------

/// The searches asked for as the user types: each new one makes the one
/// before it stale (its flag tells it to stop, and its results are not
/// shown), so typing never waits for an old search.
#[derive(Debug, Default)]
pub struct Requests {
    newest: u64,
    cancel: Option<Arc<AtomicBool>>,
}

impl Requests {
    /// A new search: its number, and the flag that stops it once a newer
    /// one is asked for.
    pub fn ask(&mut self) -> (u64, Arc<AtomicBool>) {
        if let Some(older) = self.cancel.take() {
            older.store(true, Ordering::Relaxed);
        }
        self.newest += 1;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        (self.newest, cancel)
    }

    /// Whether the search numbered `serial` is the newest asked for: only
    /// its results are shown.
    pub fn is_newest(&self, serial: u64) -> bool {
        serial == self.newest
    }

    /// Stops whatever runs (the box closed).
    pub fn stop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.newest += 1;
    }
}

/// The row for a file of the folder just opened: as the index knows it,
/// else (not indexed yet) by its name. `None` for a path that cannot be
/// one inside the folder.
pub fn opened_file(vault: &Vault, path: &str) -> Option<Hit> {
    let rel = app_core::RelPath::new(path).ok()?;
    if let Some(note) = vault.note(&rel) {
        let kind = note_kind(note);
        return Some(note_hit(kind, note, &no_match(note)));
    }
    let name = file_name(path);
    let hit = if let Some(board) = board_of(path, ".json") {
        Hit {
            kind: Kind::Board,
            title: board.to_string(),
            detail: path.to_string(),
            target: Target::Board { name: board.to_string() },
        }
    } else if let Some(stem) = [".md", ".markdown"].iter().find_map(|ending| name.strip_suffix(ending)) {
        Hit {
            kind: Kind::Note,
            title: stem.to_string(),
            detail: path.to_string(),
            target: Target::Note {
                path: path.to_string(),
                line: None,
            },
        }
    } else {
        Hit {
            kind: Kind::File,
            title: name.to_string(),
            detail: path.to_string(),
            target: Target::File { path: path.to_string() },
        }
    };
    Some(hit)
}

#[cfg(test)]
mod tests;
