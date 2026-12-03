//! What opening a file from the tree shows.
//!
//! Text files open in a Notes pane, everything else in a Preview pane. This
//! module decides which, and reads a text file's content off the UI thread.

use std::path::{Path, PathBuf};

use crate::panes::PaneKind;

/// How a file is shown, decided from its name alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Markdown,
    Text,
    Image,
    Video,
    Audio,
    Pdf,
    Other,
}

impl FileKind {
    /// The pane a file of this kind opens in.
    pub fn pane(self) -> PaneKind {
        match self {
            FileKind::Markdown | FileKind::Text => PaneKind::Notes,
            _ => PaneKind::Preview,
        }
    }

    /// Whether its content is read and shown as text.
    pub fn is_text(self) -> bool {
        matches!(self, FileKind::Markdown | FileKind::Text)
    }

    pub fn label(self) -> &'static str {
        match self {
            FileKind::Markdown => "Markdown",
            FileKind::Text => "Text",
            FileKind::Image => "Image",
            FileKind::Video => "Video",
            FileKind::Audio => "Audio",
            FileKind::Pdf => "PDF",
            FileKind::Other => "File",
        }
    }

    /// What a Preview pane says of a file of this kind it does not show.
    pub fn not_shown(self) -> String {
        match self {
            // "File" names no kind: "File file." would say nothing.
            FileKind::Other => "This kind of file is not shown here yet.".to_string(),
            kind => format!("{} file. It is not played or shown here yet.", kind.label()),
        }
    }

    pub fn icon_path(self) -> &'static str {
        match self {
            FileKind::Markdown | FileKind::Text | FileKind::Pdf => "icons/file-text.svg",
            FileKind::Image => "icons/file-image.svg",
            FileKind::Video => "icons/file-video-camera.svg",
            FileKind::Audio => "icons/file-music.svg",
            FileKind::Other => "icons/file.svg",
        }
    }
}

/// The kind of the file called `name`, from its extension (any letter case).
/// A name without an extension is `Other`.
pub fn classify(name: &str) -> FileKind {
    let extension = match name.rsplit_once('.') {
        // A leading dot alone (".gitignore") is a name, not an extension.
        Some((stem, extension)) if !stem.is_empty() => extension.to_ascii_lowercase(),
        _ => return FileKind::Other,
    };
    match extension.as_str() {
        "md" | "markdown" | "mdx" => FileKind::Markdown,
        "txt" | "text" | "log" | "csv" | "tsv" | "json" | "yaml" | "yml" | "toml" | "srt"
        | "vtt" => FileKind::Text,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "ico" | "avif" => {
            FileKind::Image
        }
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" => FileKind::Video,
        "mp3" | "wav" | "m4a" | "aac" | "flac" | "ogg" | "opus" => FileKind::Audio,
        "pdf" => FileKind::Pdf,
        _ => FileKind::Other,
    }
}

/// Text files bigger than this are not read into a pane.
pub const MAX_TEXT_BYTES: u64 = 1_000_000;

/// A text file's content, or why there is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    /// Not text: the pane shows the file itself or its details.
    None,
    Loading,
    Text(String),
    /// Bigger than `MAX_TEXT_BYTES`; the size in bytes.
    TooLarge(u64),
    Failed(String),
}

/// The file the tree last opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenedFile {
    /// Path inside the open folder, with forward slashes.
    pub rel: String,
    pub name: String,
    pub abs: PathBuf,
    pub kind: FileKind,
    /// Size in bytes, once read from disk.
    pub size: Option<u64>,
    pub content: Content,
}

impl OpenedFile {
    /// The file at `rel` inside `folder`, before anything is read.
    pub fn new(folder: &str, rel: &str) -> Self {
        let name = rel.rsplit('/').next().unwrap_or(rel).to_string();
        let kind = classify(&name);
        Self {
            rel: rel.to_string(),
            abs: Path::new(folder).join(rel),
            content: if kind.is_text() {
                Content::Loading
            } else {
                Content::None
            },
            name,
            kind,
            size: None,
        }
    }
}

/// The files the panes show: the last text file in Notes panes and the last
/// other file in Preview panes. Opening one kind leaves the other in place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Opened {
    pub note: Option<OpenedFile>,
    pub preview: Option<OpenedFile>,
}

impl Opened {
    /// Shows `file` in the pane its kind opens in.
    pub fn set(&mut self, file: OpenedFile) {
        if file.kind.is_text() {
            self.note = Some(file);
        } else {
            self.preview = Some(file);
        }
    }

    /// Stores what was read for the file at `path`. False when that file is
    /// no longer shown, so a late result changes nothing.
    pub fn loaded(&mut self, path: &Path, size: Option<u64>, content: Content) -> bool {
        let shown = [&mut self.note, &mut self.preview]
            .into_iter()
            .flatten()
            .find(|file| file.abs == path);
        match shown {
            Some(file) => {
                file.size = size;
                file.content = content;
                true
            }
            None => false,
        }
    }

    /// Drops the files that are not inside `folder` (all of them when no
    /// folder is open).
    pub fn retain_under(&mut self, folder: Option<&str>) {
        for slot in [&mut self.note, &mut self.preview] {
            let kept = match (slot.as_ref(), folder) {
                (Some(file), Some(folder)) => file.abs.starts_with(folder),
                _ => false,
            };
            if !kept {
                *slot = None;
            }
        }
    }
}

/// Reads what a pane needs: the size, and for text kinds the content.
/// Touches the disk, so it runs on the background executor.
pub fn load(path: &Path, kind: FileKind) -> (Option<u64>, Content) {
    let size = std::fs::metadata(path).ok().map(|meta| meta.len());
    if !kind.is_text() {
        return (size, Content::None);
    }
    match size {
        Some(bytes) if bytes > MAX_TEXT_BYTES => return (size, Content::TooLarge(bytes)),
        _ => {}
    }
    let content = match std::fs::read(path) {
        Ok(bytes) => Content::Text(decode(&bytes)),
        Err(error) => Content::Failed(error.kind().to_string()),
    };
    (size, content)
}

/// Bytes as text: UTF-8 with a leading byte-order mark dropped; bytes that
/// are not UTF-8 show as replacement characters rather than failing.
fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

/// A size for people: "512 B", "1.4 MB".
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.;
    let mut unit = 0;
    while value >= 1024. && unit < UNITS.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_come_from_the_extension_in_any_case() {
        assert_eq!(classify("idea.md"), FileKind::Markdown);
        assert_eq!(classify("IDEA.MD"), FileKind::Markdown);
        assert_eq!(classify("notes.txt"), FileKind::Text);
        assert_eq!(classify("photo.PNG"), FileKind::Image);
        assert_eq!(classify("central cee edit.mp4"), FileKind::Video);
        assert_eq!(classify("voice.m4a"), FileKind::Audio);
        assert_eq!(classify("Report.PDF"), FileKind::Pdf);
        assert_eq!(classify("board.excalidraw"), FileKind::Other);
    }

    #[test]
    fn names_without_an_extension_are_other() {
        assert_eq!(classify("README"), FileKind::Other);
        assert_eq!(classify(".gitignore"), FileKind::Other);
        assert_eq!(classify("archive.tar.md"), FileKind::Markdown);
        assert_eq!(classify(""), FileKind::Other);
    }

    #[test]
    fn a_file_that_is_not_shown_is_named_by_its_kind() {
        assert_eq!(
            classify("data.xyz").not_shown(),
            "This kind of file is not shown here yet."
        );
        assert_eq!(
            FileKind::Video.not_shown(),
            "Video file. It is not played or shown here yet."
        );
        assert!(!FileKind::Other.not_shown().contains("File file"));
    }

    #[test]
    fn text_opens_in_notes_and_the_rest_in_preview() {
        assert_eq!(FileKind::Markdown.pane(), PaneKind::Notes);
        assert_eq!(FileKind::Text.pane(), PaneKind::Notes);
        for kind in [
            FileKind::Image,
            FileKind::Video,
            FileKind::Audio,
            FileKind::Pdf,
            FileKind::Other,
        ] {
            assert_eq!(kind.pane(), PaneKind::Preview);
        }
    }

    #[test]
    fn an_opened_file_knows_its_name_and_place() {
        let file = OpenedFile::new("C:/work", "notes/idea.md");
        assert_eq!(file.name, "idea.md");
        assert_eq!(file.kind, FileKind::Markdown);
        assert_eq!(file.content, Content::Loading);
        assert!(file.abs.ends_with("notes/idea.md"));

        let image = OpenedFile::new("C:/work", "cover.png");
        assert_eq!(image.name, "cover.png");
        assert_eq!(image.content, Content::None);
    }

    #[test]
    fn a_note_and_a_preview_are_shown_side_by_side() {
        let mut opened = Opened::default();
        opened.set(OpenedFile::new("C:/work", "idea.md"));
        opened.set(OpenedFile::new("C:/work", "cover.png"));
        // The image did not take the note's place.
        assert_eq!(opened.note.as_ref().unwrap().name, "idea.md");
        assert_eq!(opened.preview.as_ref().unwrap().name, "cover.png");

        // Another note replaces the note only.
        opened.set(OpenedFile::new("C:/work", "plan.txt"));
        assert_eq!(opened.note.as_ref().unwrap().name, "plan.txt");
        assert_eq!(opened.preview.as_ref().unwrap().name, "cover.png");
    }

    #[test]
    fn a_late_result_for_a_replaced_file_is_dropped() {
        let mut opened = Opened::default();
        let first = OpenedFile::new("C:/work", "idea.md");
        let first_path = first.abs.clone();
        opened.set(first);
        opened.set(OpenedFile::new("C:/work", "plan.md"));
        assert!(!opened.loaded(&first_path, Some(3), Content::Text("old".into())));
        assert_eq!(opened.note.as_ref().unwrap().content, Content::Loading);

        let path = opened.note.as_ref().unwrap().abs.clone();
        assert!(opened.loaded(&path, Some(3), Content::Text("new".into())));
        assert_eq!(
            opened.note.as_ref().unwrap().content,
            Content::Text("new".into())
        );
    }

    #[test]
    fn files_outside_the_open_folder_are_dropped() {
        let mut opened = Opened::default();
        opened.set(OpenedFile::new("C:/work", "idea.md"));
        opened.set(OpenedFile::new("C:/work", "cover.png"));
        opened.retain_under(Some("C:/work"));
        assert!(opened.note.is_some() && opened.preview.is_some());
        opened.retain_under(Some("C:/other"));
        assert_eq!(opened, Opened::default());

        opened.set(OpenedFile::new("C:/work", "idea.md"));
        opened.retain_under(None);
        assert_eq!(opened, Opened::default());
    }

    #[test]
    fn text_is_read_and_a_byte_order_mark_is_dropped() {
        let dir = std::env::temp_dir().join(format!("viewer-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.md");
        std::fs::write(&path, b"\xEF\xBB\xBF# Title\n").unwrap();
        let (size, content) = load(&path, FileKind::Markdown);
        assert_eq!(size, Some(11));
        assert_eq!(content, Content::Text("# Title\n".into()));

        // Not text: only the size is read.
        assert_eq!(load(&path, FileKind::Image), (Some(11), Content::None));
        // Missing: no size, and a reason instead of content.
        let (size, content) = load(&dir.join("missing.md"), FileKind::Markdown);
        assert_eq!(size, None);
        assert!(matches!(content, Content::Failed(_)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn big_text_files_are_not_read() {
        let dir = std::env::temp_dir().join(format!("viewer-big-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("big.txt");
        std::fs::write(&path, vec![b'a'; MAX_TEXT_BYTES as usize + 1]).unwrap();
        let (_, content) = load(&path, FileKind::Text);
        assert_eq!(content, Content::TooLarge(MAX_TEXT_BYTES + 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sizes_read_naturally() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1024), "1.0 KB");
        assert_eq!(format_size(2_180_052), "2.1 MB");
        assert_eq!(format_size(5 * 1024 * 1024 * 1024), "5.0 GB");
    }
}
