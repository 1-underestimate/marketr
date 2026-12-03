//! A post written out for someone to review: a Markdown file in
//! `exports/review/` with each platform's final text, its count, the
//! replies and the files, and an empty `## Review` section for the notes.
//! The post itself is not changed here.

use std::fs;

use super::count;
use super::{MAX_COPY_ATTEMPTS, Post, numbered};
use crate::error::{FsError, Result};
use crate::path::RelPath;
use crate::text_file::TextFile;
use crate::workspace::Workspace;

/// The folder review files are written to, relative to the workspace root.
pub const REVIEW_DIR: &str = "exports/review";

/// The review file's text for `post`, whose file is `path`: its title, day
/// and campaign, each chosen platform's final text with its count and its
/// reply, the files, and an empty `## Review` section.
pub fn review_markdown(post: &Post, path: &str, platforms: &[(&str, &str)]) -> String {
    let title = post.title.trim();
    let mut out = String::from("---\ntype: review\n");
    out.push_str(&format!("post: {}\n", quote(path)));
    out.push_str("---\n");
    out.push_str(&format!("# {}\n\n", if title.is_empty() { "Untitled post" } else { title }));
    match post.date {
        Some(day) => out.push_str(&format!("Day: {day}\n")),
        None => out.push_str("Day: not set\n"),
    }
    if !post.campaign.is_empty() {
        out.push_str(&format!("Campaign: {}\n", post.campaign));
    }
    for id in &post.platforms {
        let name = platforms
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(id))
            .map_or(id.as_str(), |(_, name)| name);
        let text = post.text_for(id);
        out.push_str(&format!("\n## {name}\n"));
        if !text.is_empty() {
            out.push_str(text);
            out.push('\n');
        }
        out.push_str(&format!("\n_{}_\n", count_line(id, text)));
        if let Some(reply) = post.reply(id) {
            out.push_str(&format!("\n### Reply\n{reply}\n\n_{}_\n", count_line(id, reply)));
        }
    }
    if !post.assets.is_empty() {
        out.push_str("\n## Files\n");
        for asset in &post.assets {
            out.push_str(&format!("- {asset}\n"));
        }
    }
    out.push_str("\n## Review\n\n");
    out
}

/// `123 / 280 characters, 2 hashtags`, as the platform counts.
fn count_line(platform: &str, text: &str) -> String {
    let counted = count::count(platform, text);
    let mut parts: Vec<String> = counted
        .measures
        .iter()
        .map(|measure| {
            let label = if measure.label.is_empty() {
                String::new()
            } else {
                format!("{} ", measure.label)
            };
            format!("{label}{} / {} characters", measure.used, measure.max)
        })
        .collect();
    if parts.is_empty() {
        parts.push(format!("{} characters", count::characters(text)));
    }
    parts.push(format!("hashtags: {}", counted.hashtags));
    parts.join(", ")
}

/// A YAML double-quoted string.
fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

impl Workspace {
    /// Writes `text` as a new file `<name>.md` in [`REVIEW_DIR`] (made when
    /// missing) and returns its path. A taken name gets a number
    /// (`Launch teaser 2.md`): no file is ever overwritten. The name is
    /// reserved by creating an empty file, which is then replaced
    /// atomically with the text.
    pub fn create_review(&self, name: &str, text: &str) -> Result<RelPath> {
        let dir = RelPath::new(REVIEW_DIR)?;
        self.create_dir_all(&dir)?;
        let base = format!("{}.md", name.trim().trim_end_matches(".md"));
        let mut reserved = None;
        for n in 1..=MAX_COPY_ATTEMPTS {
            let name = if n == 1 { base.clone() } else { numbered(&base, n) };
            match self.create_file(REVIEW_DIR, &name) {
                Ok(rel) => {
                    reserved = Some(rel);
                    break;
                }
                Err(FsError::AlreadyExists(_)) => continue,
                Err(e) => return Err(e),
            }
        }
        let rel = reserved.ok_or_else(|| FsError::AlreadyExists(format!("{REVIEW_DIR}/{base}")))?;
        let empty = TextFile::new("").stamp;
        if let Err(e) = self.write_text(&rel, &TextFile::new(text), Some(&empty)) {
            if let Ok(Some(now)) = self.stamp(&rel)
                && now.same_content(&empty)
                && let Ok(abs) = self.resolve(rel.as_str())
            {
                let _ = fs::remove_file(abs);
            }
            return Err(e);
        }
        Ok(rel)
    }
}
