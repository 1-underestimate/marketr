//! Notes: Obsidian-compatible Markdown files and the index over them.
//!
//! - [`parse`] reads links, headings, tags and a little frontmatter from
//!   one note (pure, never fails).
//! - [`Vault`] indexes all notes and other files of a workspace folder in
//!   memory: link resolution as Obsidian does it, backlinks, unresolved
//!   links, tags, the link graph, full-text search and suggestions. It is
//!   updated note by note ([`Vault::upsert_note`], [`Vault::remove`],
//!   [`Vault::rename`]) and stays consistent in any order of updates.
//! - [`load_vault`] builds a vault from a folder in one parallel walk.
//!
//! The Markdown files on disk are the truth; the vault is a cache that can
//! always be rebuilt. Nothing here writes to disk.

pub(crate) mod frontmatter;
mod load;
mod parse;
mod search;
mod util;
mod vault;

pub use load::{LoadControl, load_vault, load_vault_with};
pub use parse::{Heading, Link, LinkKind, ParsedNote, parse};
pub use search::{SearchHit, Snippet, SuggestField, Suggestion};
pub use vault::{
    Backlink, Graph, GraphNode, MAX_NOTE_TEXT, NodeKind, Note, Resolved, ResolvedLink, Vault,
};
