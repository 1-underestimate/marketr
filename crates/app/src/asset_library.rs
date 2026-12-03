//! The Asset Library without a window: which files of the open folder it
//! lists, how the search, the kind filter and the sort pick and order them,
//! how the selection moves through the grid, and the lines it shows and
//! copies. The view is `shell/asset_library.rs`; thumbnails are
//! `thumbnail`.

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::SystemTime;

use app_core::{FsError, WalkLimits, natural_cmp, walk_files};

use crate::ui;
use crate::viewer::{self, FileKind};

/// The walk of the folder looks at this many entries at most...
pub const MAX_SEEN: usize = 20_000;
/// ...and keeps this many files at most; past either, the list says it was
/// cut.
pub const MAX_KEPT: usize = 5_000;

/// What the library lists: the kinds of file the Preview pane shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaKind {
    Image,
    Video,
    Audio,
    Pdf,
}

impl MediaKind {
    /// In the order of the filters.
    pub const ALL: [MediaKind; 4] = [
        MediaKind::Image,
        MediaKind::Video,
        MediaKind::Audio,
        MediaKind::Pdf,
    ];

    /// The kind of the file called `name`, if the library lists it.
    pub fn of(name: &str) -> Option<MediaKind> {
        match viewer::classify(name) {
            FileKind::Image => Some(MediaKind::Image),
            FileKind::Video => Some(MediaKind::Video),
            FileKind::Audio => Some(MediaKind::Audio),
            FileKind::Pdf => Some(MediaKind::Pdf),
            FileKind::Markdown | FileKind::Text | FileKind::Other => None,
        }
    }

    pub fn file_kind(self) -> FileKind {
        match self {
            MediaKind::Image => FileKind::Image,
            MediaKind::Video => FileKind::Video,
            MediaKind::Audio => FileKind::Audio,
            MediaKind::Pdf => FileKind::Pdf,
        }
    }

    pub fn icon_path(self) -> &'static str {
        self.file_kind().icon_path()
    }

    /// The name of its filter.
    pub fn filter_label(self) -> &'static str {
        match self {
            MediaKind::Image => "Images",
            MediaKind::Video => "Video",
            MediaKind::Audio => "Audio",
            MediaKind::Pdf => "PDF",
        }
    }

    /// Files of this kind, in a sentence.
    pub fn plural(self) -> &'static str {
        match self {
            MediaKind::Image => "images",
            MediaKind::Video => "videos",
            MediaKind::Audio => "sounds",
            MediaKind::Pdf => "PDFs",
        }
    }
}

/// One file the library lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    /// Path inside the open folder, with forward slashes.
    pub rel: String,
    /// The file's name, the last part of `rel`.
    pub name: String,
    pub kind: MediaKind,
    /// Size in bytes.
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// `rel` in lower case: what the search looks in.
    search: String,
}

impl Asset {
    pub fn new(rel: &str, kind: MediaKind, size: u64, modified: Option<SystemTime>) -> Self {
        Self {
            name: rel.rsplit('/').next().unwrap_or(rel).to_string(),
            rel: rel.to_string(),
            search: rel.to_lowercase(),
            kind,
            size,
            modified,
        }
    }

    /// The extension in capitals ("MP4"), or nothing.
    pub fn extension(&self) -> String {
        match self.name.rsplit_once('.') {
            Some((stem, extension)) if !stem.is_empty() => extension.to_uppercase(),
            _ => String::new(),
        }
    }
}

/// What a walk of the folder found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    pub assets: Vec<Asset>,
    /// The folder has more than the walk looked at or kept.
    pub cut: bool,
}

/// Walks `root` for the files the library lists (see `app_core::walk_files`
/// for what it leaves out). Touches the disk: run it off the UI thread.
pub fn scan(root: &Path, cancel: &AtomicBool) -> Result<Scan, FsError> {
    let limits = WalkLimits {
        max_seen: MAX_SEEN,
        max_kept: MAX_KEPT,
    };
    let walked = walk_files(root, limits, cancel, MediaKind::of)?;
    let assets = walked
        .files
        .into_iter()
        .map(|file| Asset::new(file.path.as_str(), file.kind, file.size, file.modified))
        .collect();
    Ok(Scan {
        assets,
        cut: walked.cut,
    })
}

/// The order of the grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// Last changed first.
    #[default]
    Newest,
    /// By file name, numbers in counting order.
    Name,
}

impl Sort {
    pub const ALL: [Sort; 2] = [Sort::Newest, Sort::Name];

    pub fn label(self) -> &'static str {
        match self {
            Sort::Newest => "Newest",
            Sort::Name => "Name",
        }
    }
}

/// What the grid shows of the list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    /// Words that must all be in the file's path inside the folder.
    pub query: String,
    /// `None` shows every kind.
    pub kind: Option<MediaKind>,
    pub sort: Sort,
}

/// The query's words in lower case. A backslash counts as a slash, as
/// Windows writes paths.
fn terms(query: &str) -> Vec<String> {
    query
        .to_lowercase()
        .replace('\\', "/")
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

fn matches(asset: &Asset, terms: &[String]) -> bool {
    terms.iter().all(|term| asset.search.contains(term.as_str()))
}

/// What `filter` shows of `assets`, as indexes into it, in its order.
pub fn shown(assets: &[Asset], filter: &Filter) -> Vec<usize> {
    let terms = terms(&filter.query);
    let mut picked: Vec<usize> = (0..assets.len())
        .filter(|&ix| {
            let asset = &assets[ix];
            filter.kind.is_none_or(|kind| asset.kind == kind) && matches(asset, &terms)
        })
        .collect();
    let by_name = |a: &Asset, b: &Asset| natural_cmp(&a.name, &b.name).then_with(|| a.rel.cmp(&b.rel));
    match filter.sort {
        Sort::Name => picked.sort_by(|&a, &b| by_name(&assets[a], &assets[b])),
        // Newest first; a file without a date goes last.
        Sort::Newest => picked.sort_by(|&a, &b| {
            let (a, b) = (&assets[a], &assets[b]);
            b.modified.cmp(&a.modified).then_with(|| by_name(a, b))
        }),
    }
    picked
}

/// How many files of each kind match the search, whatever kind filter is
/// on: the numbers beside the filters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub all: usize,
    pub image: usize,
    pub video: usize,
    pub audio: usize,
    pub pdf: usize,
}

impl Counts {
    /// The number beside a filter; `None` is All.
    pub fn of(self, kind: Option<MediaKind>) -> usize {
        match kind {
            None => self.all,
            Some(MediaKind::Image) => self.image,
            Some(MediaKind::Video) => self.video,
            Some(MediaKind::Audio) => self.audio,
            Some(MediaKind::Pdf) => self.pdf,
        }
    }
}

pub fn counts(assets: &[Asset], query: &str) -> Counts {
    let terms = terms(query);
    let mut counts = Counts::default();
    for asset in assets.iter().filter(|asset| matches(asset, &terms)) {
        counts.all += 1;
        match asset.kind {
            MediaKind::Image => counts.image += 1,
            MediaKind::Video => counts.video += 1,
            MediaKind::Audio => counts.audio += 1,
            MediaKind::Pdf => counts.pdf += 1,
        }
    }
    counts
}

/// The three thumbnail sizes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TileSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl TileSize {
    pub const ALL: [TileSize; 3] = [TileSize::Small, TileSize::Medium, TileSize::Large];

    pub fn label(self) -> &'static str {
        match self {
            TileSize::Small => "Small thumbnails",
            TileSize::Medium => "Medium thumbnails",
            TileSize::Large => "Large thumbnails",
        }
    }

    /// The narrowest a tile of this size gets; tiles grow to fill a row.
    pub fn min_width(self) -> f32 {
        match self {
            TileSize::Small => ui::ASSET_TILE_SMALL,
            TileSize::Medium => ui::ASSET_TILE_MEDIUM,
            TileSize::Large => ui::ASSET_TILE_LARGE,
        }
    }

    /// The side in device pixels its thumbnails are decoded at, for a
    /// screen of `scale` device pixels per point.
    pub fn thumb_pixels(self, scale: f32) -> u32 {
        (self.min_width() * ui::ASSET_THUMB_OVERSAMPLE * scale.max(1.)).ceil() as u32
    }
}

/// How many tiles at least `tile` wide fit in `width` with `gap` between
/// them; always one or more.
pub fn columns(width: f32, tile: f32, gap: f32) -> usize {
    if width <= tile || tile <= 0. {
        return 1;
    }
    (((width + gap) / (tile + gap)).floor() as usize).max(1)
}

/// The width of each of `columns` tiles sharing `width` with `gap` between
/// them.
pub fn tile_width(width: f32, columns: usize, gap: f32) -> f32 {
    let columns = columns.max(1) as f32;
    ((width - gap * (columns - 1.)) / columns).max(1.)
}

/// An arrow key in the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Left,
    Right,
    Up,
    Down,
}

/// Where the selection goes from `from` (a place in the shown list) in a
/// grid of `columns` holding `len` tiles. With nothing selected any arrow
/// picks the first tile. Down from a row with no tile under it goes to the
/// last tile, as file managers do; past an edge it stays.
pub fn step(from: Option<usize>, step: Step, len: usize, columns: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let columns = columns.max(1);
    let Some(from) = from.filter(|&from| from < len) else {
        return Some(0);
    };
    let to = match step {
        Step::Left => from.saturating_sub(1),
        Step::Right => (from + 1).min(len - 1),
        Step::Up => from.checked_sub(columns).unwrap_or(from),
        Step::Down if from + columns < len => from + columns,
        // A last row is below that is too short to have a tile here.
        Step::Down if from / columns < (len - 1) / columns => len - 1,
        Step::Down => from,
    };
    Some(to)
}

/// The path written so a Markdown link keeps it whole: spaces, brackets,
/// parentheses, `%`, `#`, `?` and `|` are percent-encoded. Other characters,
/// Japanese included, stay readable.
pub fn encode_link_path(rel: &str) -> String {
    let mut out = String::with_capacity(rel.len());
    for c in rel.chars() {
        match c {
            ' ' | '(' | ')' | '[' | ']' | '<' | '>' | '%' | '#' | '?' | '|' | '"' => {
                out.push_str(&format!("%{:02X}", c as u32));
            }
            c if c.is_control() => {
                let mut bytes = [0; 4];
                for byte in c.encode_utf8(&mut bytes).bytes() {
                    out.push_str(&format!("%{byte:02X}"));
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// What Copy as Markdown copies: `![](path)` for a picture, `[name](path)`
/// for anything else. The path is the one inside the open folder.
pub fn markdown_link(asset: &Asset) -> String {
    let path = encode_link_path(&asset.rel);
    match asset.kind {
        MediaKind::Image => format!("![]({path})"),
        _ => {
            let mut label = String::with_capacity(asset.name.len());
            for c in asset.name.chars() {
                if matches!(c, '\\' | '[' | ']') {
                    label.push('\\');
                }
                label.push(c);
            }
            format!("[{label}]({path})")
        }
    }
}

/// When a file changed, by the local clock: "2026-12-03 14:05".
pub fn changed_label(modified: SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(modified)
        .format("%Y-%m-%d %H:%M")
        .to_string()
}

/// The line at the bottom for the selected file: where it is, its size and
/// when it changed.
pub fn detail_line(asset: &Asset) -> String {
    let mut line = format!("{} \u{b7} {}", asset.rel, viewer::format_size(asset.size));
    if let Some(modified) = asset.modified {
        line.push_str(&format!(" \u{b7} Changed {}", changed_label(modified)));
    }
    line
}

/// The line at the bottom with nothing selected: how many files show, and
/// of how many.
pub fn count_line(shown: usize, total: usize) -> String {
    let files = |n: usize| if n == 1 { "1 file".to_string() } else { format!("{n} files") };
    if shown == total {
        files(total)
    } else {
        format!("{} of {total}", files(shown))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(seconds: u64) -> Option<SystemTime> {
        Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
    }

    fn asset(rel: &str, modified: u64) -> Asset {
        Asset::new(rel, MediaKind::of(rel).unwrap(), 10, at(modified))
    }

    fn sample() -> Vec<Asset> {
        vec![
            asset("shots/b 10.png", 300),
            asset("shots/b 9.png", 100),
            asset("clips/intro.mp4", 200),
            asset("voice/メモ.m4a", 400),
            asset("docs/brief.pdf", 50),
            Asset::new("A.JPG", MediaKind::Image, 1, None),
        ]
    }

    fn names(assets: &[Asset], shown: &[usize]) -> Vec<String> {
        shown.iter().map(|&ix| assets[ix].name.clone()).collect()
    }

    #[test]
    fn lists_pictures_video_sound_and_pdf_only() {
        assert_eq!(MediaKind::of("cover.PNG"), Some(MediaKind::Image));
        assert_eq!(MediaKind::of("drawing.svg"), Some(MediaKind::Image));
        assert_eq!(MediaKind::of("cut.MOV"), Some(MediaKind::Video));
        assert_eq!(MediaKind::of("take.wav"), Some(MediaKind::Audio));
        assert_eq!(MediaKind::of("deck.pdf"), Some(MediaKind::Pdf));
        assert_eq!(MediaKind::of("idea.md"), None);
        assert_eq!(MediaKind::of("data.json"), None);
        assert_eq!(MediaKind::of("board.excalidraw"), None);
        assert_eq!(MediaKind::of("README"), None);
        for kind in MediaKind::ALL {
            assert_eq!(MediaKind::of(&format!("x.{}", ext(kind))), Some(kind));
            assert!(kind.icon_path().starts_with("icons/"));
        }
    }

    fn ext(kind: MediaKind) -> &'static str {
        match kind {
            MediaKind::Image => "webp",
            MediaKind::Video => "webm",
            MediaKind::Audio => "flac",
            MediaKind::Pdf => "PDF",
        }
    }

    #[test]
    fn an_asset_knows_its_name_and_extension() {
        let a = asset("shots/2024/b 10.png", 1);
        assert_eq!(a.name, "b 10.png");
        assert_eq!(a.extension(), "PNG");
        assert_eq!(Asset::new("x/.png", MediaKind::Image, 0, None).extension(), "");
    }

    #[test]
    fn newest_first_then_by_name() {
        let assets = sample();
        let all = shown(&assets, &Filter::default());
        // The file without a date goes last.
        assert_eq!(
            names(&assets, &all),
            ["メモ.m4a", "b 10.png", "intro.mp4", "b 9.png", "brief.pdf", "A.JPG"]
        );
    }

    #[test]
    fn by_name_counts_numbers_and_ignores_case() {
        let assets = sample();
        let filter = Filter {
            sort: Sort::Name,
            ..Filter::default()
        };
        assert_eq!(
            names(&assets, &shown(&assets, &filter)),
            ["A.JPG", "b 9.png", "b 10.png", "brief.pdf", "intro.mp4", "メモ.m4a"]
        );
    }

    #[test]
    fn the_search_looks_in_names_and_folders_every_word() {
        let assets = sample();
        let find = |query: &str| {
            let filter = Filter {
                query: query.into(),
                sort: Sort::Name,
                ..Filter::default()
            };
            names(&assets, &shown(&assets, &filter))
        };
        assert_eq!(find("SHOTS"), ["b 9.png", "b 10.png"]);
        assert_eq!(find("shots 10"), ["b 10.png"]);
        assert_eq!(find("  intro  "), ["intro.mp4"]);
        assert_eq!(find("voice/メモ"), ["メモ.m4a"]);
        // As Windows writes a path.
        assert_eq!(find(r"docs\brief"), ["brief.pdf"]);
        assert!(find("nothing").is_empty());
        assert_eq!(find("").len(), assets.len());
    }

    #[test]
    fn a_kind_filter_keeps_one_kind_and_counts_follow_the_search() {
        let assets = sample();
        let filter = Filter {
            kind: Some(MediaKind::Image),
            sort: Sort::Name,
            ..Filter::default()
        };
        assert_eq!(names(&assets, &shown(&assets, &filter)), ["A.JPG", "b 9.png", "b 10.png"]);

        let all = counts(&assets, "");
        assert_eq!(
            all,
            Counts {
                all: 6,
                image: 3,
                video: 1,
                audio: 1,
                pdf: 1
            }
        );
        assert_eq!(all.of(None), 6);
        assert_eq!(all.of(Some(MediaKind::Video)), 1);
        let searched = counts(&assets, "b");
        // "b 10", "b 9" and "brief" (and nothing else has a b).
        assert_eq!((searched.all, searched.image, searched.pdf), (3, 2, 1));
    }

    #[test]
    fn columns_fill_the_width() {
        assert_eq!(columns(0., 100., 10.), 1);
        assert_eq!(columns(99., 100., 10.), 1);
        assert_eq!(columns(209., 100., 10.), 1);
        assert_eq!(columns(210., 100., 10.), 2);
        assert_eq!(columns(1000., 100., 10.), 9);
        assert_eq!(tile_width(210., 2, 10.), 100.);
        assert_eq!(tile_width(300., 2, 10.), 145.);
        assert_eq!(tile_width(50., 1, 10.), 50.);
    }

    #[test]
    fn thumbnails_are_decoded_for_the_size_and_the_screen() {
        assert!(TileSize::Small.thumb_pixels(1.) < TileSize::Medium.thumb_pixels(1.));
        assert!(TileSize::Medium.thumb_pixels(1.) < TileSize::Large.thumb_pixels(1.));
        assert_eq!(
            TileSize::Large.thumb_pixels(2.),
            (TileSize::Large.min_width() * ui::ASSET_THUMB_OVERSAMPLE * 2.).ceil() as u32
        );
        // Never below one pixel per point.
        assert_eq!(TileSize::Small.thumb_pixels(0.5), TileSize::Small.thumb_pixels(1.));
    }

    #[test]
    fn arrows_move_through_the_grid() {
        // Three columns, eight tiles:
        // 0 1 2
        // 3 4 5
        // 6 7
        let go = |from, step_to| step(Some(from), step_to, 8, 3).unwrap();
        assert_eq!(step(None, Step::Down, 8, 3), Some(0));
        assert_eq!(step(Some(1), Step::Up, 0, 3), None);
        assert_eq!(go(0, Step::Left), 0);
        assert_eq!(go(0, Step::Right), 1);
        assert_eq!(go(7, Step::Right), 7);
        assert_eq!(go(4, Step::Up), 1);
        assert_eq!(go(1, Step::Up), 1);
        assert_eq!(go(1, Step::Down), 4);
        assert_eq!(go(4, Step::Down), 7);
        // Nothing under 5: the last tile.
        assert_eq!(go(5, Step::Down), 7);
        assert_eq!(go(7, Step::Down), 7);
        // A selection past the end (the list shrank) starts over.
        assert_eq!(step(Some(20), Step::Left, 8, 3), Some(0));
    }

    #[test]
    fn markdown_keeps_odd_paths_whole() {
        let image = Asset::new("shots/My Photo (1) [final].png", MediaKind::Image, 1, None);
        assert_eq!(markdown_link(&image), "![](shots/My%20Photo%20%281%29%20%5Bfinal%5D.png)");
        let video = Asset::new("動画/告知 #2.mp4", MediaKind::Video, 1, None);
        assert_eq!(markdown_link(&video), "[告知 #2.mp4](動画/告知%20%232.mp4)");
        let pdf = Asset::new("a[1].pdf", MediaKind::Pdf, 1, None);
        assert_eq!(markdown_link(&pdf), r"[a\[1\].pdf](a%5B1%5D.pdf)");
        assert_eq!(encode_link_path("100%?|x"), "100%25%3F%7Cx");
    }

    #[test]
    fn lines_say_where_how_big_and_when() {
        let a = Asset::new("shots/a.png", MediaKind::Image, 2_180_052, None);
        assert_eq!(detail_line(&a), "shots/a.png \u{b7} 2.1 MB");
        let dated = Asset::new("a.png", MediaKind::Image, 10, at(0));
        let line = detail_line(&dated);
        assert!(line.starts_with("a.png \u{b7} 10 B \u{b7} Changed "), "{line}");
        // "YYYY-MM-DD HH:MM" in the local zone.
        let when = line.rsplit("Changed ").next().unwrap();
        assert_eq!(when.len(), 16, "{when}");
        assert_eq!(count_line(1, 1), "1 file");
        assert_eq!(count_line(42, 42), "42 files");
        assert_eq!(count_line(3, 42), "3 files of 42");
    }

    #[test]
    fn a_scan_lists_the_media_of_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for rel in ["a.png", "notes.md", "clips/b.mp4", ".obsidian/c.png", "deck.pdf"] {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"x").unwrap();
        }
        let scan = scan(root, &AtomicBool::new(false)).unwrap();
        let rels: Vec<&str> = scan.assets.iter().map(|asset| asset.rel.as_str()).collect();
        assert_eq!(rels, ["a.png", "deck.pdf", "clips/b.mp4"]);
        assert_eq!(scan.assets[2].kind, MediaKind::Video);
        assert!(!scan.cut);
    }
}
