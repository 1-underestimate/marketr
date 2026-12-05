//! UI-independent backend for the workspace file tree.
//!
//! - [`Workspace`] opens a folder as the root. Every path in the API is a
//!   [`RelPath`]: relative to the root, `/`-separated, never escaping it
//!   (`..`, absolute paths and symlinks pointing outside are refused).
//! - [`Workspace::list_dir`] lists one level, lazily, with ignore/hidden
//!   flags, folders first in natural order. File contents are never read.
//! - [`Workspace::watch`] reports coalesced changes as folders to re-read.
//! - File operations (`create_file`, `create_dir`, `rename`, `move_to`,
//!   `duplicate`, `trash`) never overwrite and never delete permanently
//!   (a failed folder copy only removes what it created itself).
//! - [`plain_path`] turns the verbatim Windows paths of [`Workspace::root`]
//!   and [`Workspace::resolve`] into the form other programs accept.
//! - [`Workspace::read_text`] and [`Workspace::write_text`] read and save
//!   text files with their line endings and BOM, atomically, refusing to
//!   overwrite a file that changed on disk ([`FsError::Conflict`]).
//! - [`notes`]: Markdown notes and the [`Vault`] index over them (links,
//!   backlinks, tags, graph, search), built by [`load_vault`].
//! - [`Clip`]: a clipped web page as a Markdown note in `clips/`, saved
//!   with [`Workspace::save_clip`] and read back with [`Clip::from_markdown`];
//!   [`clean_url`] and [`quote_markdown`] keep sign-ins and page markup out.
//! - [`Extract`]: a page's text, links, tables or picked items as a clip
//!   note with `extract:`, saved with [`Workspace::save_extract`].
//! - [`PostClip`]: one post of a timeline as a clip note with `author:` and
//!   `posted:`, saved with [`Workspace::save_post_clip`] (once per post).
//! - [`boards`]: the whiteboard of a folder as data (items, hit tests, undo)
//!   and its JSON file.
//! - [`walk_files`]: a capped walk of a folder for the files a caller picks
//!   by name (the Asset Library's media).
//! - [`posts`]: a post as a Markdown file in `posts/` (base text, a version
//!   per platform, status and day), read and written back keeping what the
//!   user wrote, and how long a text is on each platform.
//!
//! No GPUI or other UI dependency: the shell calls this from a background
//! thread and renders the results.

pub mod boards;
mod clips;
mod error;
mod extract;
mod name;
pub mod notes;
mod path;
mod platform;
pub mod posts;
mod rules;
mod text_file;
mod walk;
mod watch;
mod workspace;

pub use clips::{CLIPS_DIR, Clip, clean_url, markdown_link, quote_markdown};
// A post clipped from its own Clip button on a social site's timeline.
pub use clips::{
    MAX_POST_PAGE_BYTES, MAX_POST_TEXT_CHARS, PostAuthor, PostClip, PostClipError, PostCounts,
    QuotedPost, SavedPost, x_post,
};
// Labels on clips: the `tags` of their frontmatter.
pub use clips::{MAX_LABELS, MAX_LABEL_CHARS, TagsError, clean_label, frontmatter_close_line, is_label, read_tags, set_tags};
// The engagement score of a post (X Score's formula).
pub use clips::{EngagementScore, ScoreInput, engagement_score, js_length};
pub use error::{FsError, NameError, Result};
pub use extract::{
    Extract, ExtractError, ExtractKind, MAX_EXTRACT_BYTES, MAX_EXTRACT_RESULT_BYTES,
};
pub use name::{copy_name, natural_cmp, validate_name};
pub use notes::{
    Backlink, Graph, GraphNode, Heading, Link, LinkKind, LoadControl, NodeKind, Note, ParsedNote,
    Resolved, ResolvedLink, SearchHit, Snippet, SuggestField, Suggestion, Vault, load_vault,
    load_vault_with, parse as parse_note,
};
pub use path::RelPath;
pub use platform::plain_path;
pub use text_file::{FileStamp, LineEnding, TextFile};
pub use walk::{FoundFile, WalkLimits, Walked, walk_files};
pub use watch::{Changes, WatchConfig, WatchEvent, Watcher};
pub use workspace::{Entry, EntryKind, Workspace};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_is_shareable_across_threads() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Workspace>();
        assert_send_sync::<Vault>();
        assert_send_sync::<LoadControl>();
        fn assert_send<T: Send>() {}
        assert_send::<Watcher>();
    }
}
