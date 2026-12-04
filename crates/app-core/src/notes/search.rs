//! Full-text search and the quick-switcher / `[[` suggestions.

use std::cmp::Ordering;
use std::ops::Range;

use crate::path::RelPath;

use super::util::{
    char_end, fold, fold_char, fold_with_map, path_cmp, strip_note_ext, trim_cr, window,
};
use super::vault::{Indexed, Note, Vault, tag_matches};

/// Longest snippet, in characters.
const SNIPPET_CHARS: usize = 160;
/// Snippets per hit.
const MAX_SNIPPETS: usize = 3;
/// Body matches beyond this many add nothing to the score.
const MAX_BODY_MATCHES: usize = 50;

// Score weights: a title or alias match outranks any number of heading
// matches, which outrank body matches.
const TITLE: u32 = 1000;
const TITLE_EXACT: u32 = 500;
const TITLE_PREFIX: u32 = 200;
const ALIAS: u32 = 800;
const ALIAS_EXACT: u32 = 300;
const HEADING: u32 = 100;
const MAX_HEADINGS: u32 = 5;
const TAG: u32 = 60;
const PATH: u32 = 30;

/// One note found by [`Vault::search`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub path: RelPath,
    pub title: String,
    pub score: u32,
    /// Up to three matching lines, in document order (none when only the
    /// title, aliases, path or tags matched).
    pub snippets: Vec<Snippet>,
}

/// A matching line of a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snippet {
    /// 0-based line number in the note's text.
    pub line: usize,
    /// The line, trimmed, cut to about 160 characters around the first
    /// match (`…` marks a cut).
    pub text: String,
    /// The matches: sorted, non-overlapping byte ranges into `text`.
    pub ranges: Vec<Range<usize>>,
}

/// Which part of a note a [`Suggestion`] matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SuggestField {
    Title,
    Alias,
    Path,
}

/// One note offered by [`Vault::suggest`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub path: RelPath,
    pub title: String,
    pub field: SuggestField,
    /// The string that matched: the title, the alias (for `[[path|alias]]`)
    /// or the path.
    pub text: String,
    /// The matched characters: sorted byte ranges into `text`.
    pub ranges: Vec<Range<usize>>,
    pub score: u32,
}

/// A search term, folded.
#[derive(Debug, PartialEq, Eq)]
enum Term {
    Text(String),
    Tag(String),
    Path(String),
}

/// Splits a query on whitespace; `"quoted phrases"` stay together (also
/// after a prefix: `path:"my folder"`). Unquoted `tag:` and `path:`
/// prefixes make filters.
fn parse_query(query: &str) -> Vec<Term> {
    let mut terms = Vec::new();
    let mut chars = query.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        if chars.peek().is_none() {
            return terms;
        }
        let mut token = String::new();
        let quoted = chars.peek() == Some(&'"');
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
        let filter = |prefix: &str| {
            (!quoted && token.len() > prefix.len() && token.is_char_boundary(prefix.len()))
                .then(|| &token[..prefix.len()])
                .filter(|p| p.eq_ignore_ascii_case(prefix))
                .map(|_| &token[prefix.len()..])
        };
        if let Some(tag) = filter("tag:") {
            let tag = fold(tag.trim_start_matches('#').trim_end_matches('/'));
            if !tag.is_empty() {
                terms.push(Term::Tag(tag));
            }
        } else if let Some(path) = filter("path:") {
            terms.push(Term::Path(fold(path)));
        } else if !token.is_empty() {
            terms.push(Term::Text(fold(&token)));
        }
    }
}

impl Vault {
    /// Notes matching every term of `query`, best first, at most `limit`.
    ///
    /// Terms match case-insensitively as substrings (so Japanese works
    /// without word breaks) in the title, aliases, path, tags or text.
    /// `"quoted phrases"` are one term; `tag:name` keeps notes with the tag
    /// (or one nested under it) and `path:text` notes whose path contains
    /// the text. Title and alias matches rank above heading matches, which
    /// rank above body matches; more matches rank higher; then newer
    /// notes, then path order. An empty query finds nothing.
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        let terms = parse_query(query);
        if terms.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut scored: Vec<(u32, &Indexed)> = self
            .notes
            .values()
            .filter_map(|e| score(e, &terms).map(|s| (s, e)))
            .collect();
        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| newer_first(&a.1.note, &b.1.note))
                .then_with(|| path_cmp(&a.1.note.path, &b.1.note.path))
        });
        let texts: Vec<&str> = terms
            .iter()
            .filter_map(|t| match t {
                Term::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect();
        scored
            .into_iter()
            .take(limit)
            .map(|(score, e)| SearchHit {
                path: e.note.path.clone(),
                title: e.note.title.clone(),
                score,
                snippets: snippets(&e.note, &texts),
            })
            .collect()
    }

    /// [`Vault::search`] with the notes sorted into groups, for a box that
    /// finds notes of several kinds at once: `group` names the group of a
    /// note (`None` leaves it out, before its text is searched), and each
    /// group keeps its best `limit`. The hits come best first, ranked as
    /// `search` ranks them, each with its group.
    pub fn search_grouped<G: Copy + PartialEq>(
        &self,
        query: &str,
        limit: usize,
        group: impl Fn(&Note) -> Option<G>,
    ) -> Vec<(G, SearchHit)> {
        let terms = parse_query(query);
        if terms.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut scored: Vec<(u32, G, &Indexed)> = self
            .notes
            .values()
            .filter_map(|e| {
                let g = group(&e.note)?;
                score(e, &terms).map(|s| (s, g, e))
            })
            .collect();
        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| newer_first(&a.2.note, &b.2.note))
                .then_with(|| path_cmp(&a.2.note.path, &b.2.note.path))
        });
        let texts: Vec<&str> = terms
            .iter()
            .filter_map(|t| match t {
                Term::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect();
        let mut kept: Vec<(G, usize)> = Vec::new();
        let mut out = Vec::new();
        for (score, g, e) in scored {
            let count = match kept.iter_mut().find(|(k, _)| *k == g) {
                Some((_, count)) => count,
                None => {
                    kept.push((g, 0));
                    &mut kept.last_mut().expect("just pushed").1
                }
            };
            if *count >= limit {
                continue;
            }
            *count += 1;
            out.push((
                g,
                SearchHit {
                    path: e.note.path.clone(),
                    title: e.note.title.clone(),
                    score,
                    snippets: snippets(&e.note, &texts),
                },
            ));
        }
        out
    }

    /// Notes for a quick switcher or `[[` completion, best first, at most
    /// `limit`: those whose title, an alias or the path contains the
    /// characters of `text` in order (case-insensitive). Whole-word and
    /// prefix matches rank above scattered ones, titles above aliases above
    /// paths. An empty `text` gives the most recently modified notes.
    pub fn suggest(&self, text: &str, limit: usize) -> Vec<Suggestion> {
        let query: Vec<char> = text.trim().chars().map(fold_char).collect();
        let mut out: Vec<(Suggestion, &Note)> = Vec::new();
        for e in self.notes.values() {
            let note = &e.note;
            let best = if query.is_empty() {
                Some((SuggestField::Title, note.title.clone(), Vec::new(), 0))
            } else {
                best_field(note, &query)
            };
            if let Some((field, text, ranges, score)) = best {
                out.push((
                    Suggestion {
                        path: note.path.clone(),
                        title: note.title.clone(),
                        field,
                        text,
                        ranges,
                        score,
                    },
                    note,
                ));
            }
        }
        out.sort_by(|a, b| {
            b.0.score
                .cmp(&a.0.score)
                .then_with(|| newer_first(a.1, b.1))
                .then_with(|| path_cmp(&a.0.path, &b.0.path))
        });
        out.into_iter().take(limit).map(|(s, _)| s).collect()
    }
}

/// Newest first; notes without a time last.
fn newer_first(a: &Note, b: &Note) -> Ordering {
    match (a.modified, b.modified) {
        (Some(x), Some(y)) => y.cmp(&x),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// The score of a note that matches every term, else `None`.
fn score(e: &Indexed, terms: &[Term]) -> Option<u32> {
    let f = &e.folded;
    let mut total = 0;
    for term in terms {
        match term {
            Term::Tag(tag) => {
                if !f.tags.iter().any(|t| tag_matches(t, tag)) {
                    return None;
                }
            }
            Term::Path(path) => {
                if !f.path.contains(path.as_str()) {
                    return None;
                }
            }
            Term::Text(t) => {
                let t = t.as_str();
                let mut s = 0;
                if f.title.contains(t) {
                    s += TITLE;
                    if f.title == t {
                        s += TITLE_EXACT;
                    } else if f.title.starts_with(t) {
                        s += TITLE_PREFIX;
                    }
                }
                if f.aliases.iter().any(|a| a.contains(t)) {
                    s += ALIAS;
                    if f.aliases.iter().any(|a| a == t) {
                        s += ALIAS_EXACT;
                    }
                }
                let bare = t.trim_start_matches('#');
                if !bare.is_empty() && f.tags.iter().any(|tag| tag.contains(bare)) {
                    s += TAG;
                }
                if f.path.contains(t) {
                    s += PATH;
                }
                let headings = f.headings.iter().filter(|h| h.contains(t)).count() as u32;
                s += headings.min(MAX_HEADINGS) * HEADING;
                let body = f
                    .text(&e.note)
                    .match_indices(t)
                    .take(MAX_BODY_MATCHES)
                    .count() as u32;
                s += body;
                if s == 0 {
                    return None;
                }
                total += s;
            }
        }
    }
    Some(total)
}

/// The first lines of `note` that contain any of `terms`.
fn snippets(note: &Note, terms: &[&str]) -> Vec<Snippet> {
    let mut out = Vec::new();
    if terms.is_empty() {
        return out;
    }
    for (line_no, line) in note.text.split('\n').enumerate() {
        if out.len() == MAX_SNIPPETS {
            break;
        }
        let line = trim_cr(line).trim();
        if line.is_empty() {
            continue;
        }
        let ranges = find_all(line, terms);
        let Some(first) = ranges.first() else {
            continue;
        };
        let w = window(line, first.start, SNIPPET_CHARS);
        let ranges = ranges.iter().filter_map(|r| w.map(r)).collect();
        out.push(Snippet {
            line: line_no,
            text: w.text,
            ranges,
        });
    }
    out
}

/// Byte ranges in `line` of every case-insensitive occurrence of the
/// (folded) terms, sorted and merged.
fn find_all(line: &str, terms: &[&str]) -> Vec<Range<usize>> {
    let (folded, map) = fold_with_map(line);
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for term in terms {
        for (start, m) in folded.match_indices(term) {
            let end = start + m.len();
            ranges.push(map[start]..char_end(line, map[end - 1]));
        }
    }
    ranges.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
    for r in ranges {
        match merged.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => merged.push(r),
        }
    }
    merged
}

/// The best-matching field of a note for the folded `query`.
fn best_field(
    note: &Note,
    query: &[char],
) -> Option<(SuggestField, String, Vec<Range<usize>>, u32)> {
    let mut best: Option<(SuggestField, String, Vec<Range<usize>>, u32)> = None;
    let mut consider = |field, text: &str, penalty: u32| {
        if let Some((score, ranges)) = fuzzy(text, query) {
            let score = score.saturating_sub(penalty);
            if best.as_ref().is_none_or(|b| score > b.3) {
                best = Some((field, text.to_owned(), ranges, score));
            }
        }
    };
    consider(SuggestField::Title, &note.title, 0);
    for alias in &note.parsed.aliases {
        consider(SuggestField::Alias, alias, 10);
    }
    let path = note.path.as_str();
    consider(SuggestField::Path, strip_note_ext(path), 150);
    best.map(|(field, text, ranges, score)| {
        // A path match shows the whole path, extension included.
        if field == SuggestField::Path {
            (field, path.to_owned(), ranges, score)
        } else {
            (field, text, ranges, score)
        }
    })
}

/// How well `candidate` contains the folded `query`: as a whole (exact,
/// prefix, at a word start, anywhere) or as a subsequence; with the byte
/// ranges of the matched characters.
fn fuzzy(candidate: &str, query: &[char]) -> Option<(u32, Vec<Range<usize>>)> {
    let chars: Vec<(usize, char)> = candidate
        .char_indices()
        .map(|(i, c)| (i, fold_char(c)))
        .collect();
    let (n, m) = (chars.len(), query.len());
    if m == 0 || m > n {
        return None;
    }
    let end_of = |ci: usize| char_end(candidate, chars[ci].0);
    let length_penalty = ((n - m).min(100) / 2) as u32;
    let boundary = |ci: usize| ci == 0 || !chars[ci - 1].1.is_alphanumeric();
    if let Some(pos) = (0..=n - m).find(|&s| {
        chars[s..s + m]
            .iter()
            .map(|c| c.1)
            .eq(query.iter().copied())
    }) {
        let base = if m == n {
            1000
        } else if pos == 0 {
            900
        } else if boundary(pos) {
            800
        } else {
            700
        };
        let score = base - length_penalty - (pos.min(100) / 4) as u32;
        let matched = chars[pos].0..end_of(pos + m - 1);
        return Some((score, vec![matched]));
    }
    // Greedy subsequence.
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let (mut qi, mut gaps, mut bonus) = (0, 0u32, 0u32);
    let mut last: Option<usize> = None;
    for (ci, &(byte, c)) in chars.iter().enumerate() {
        if qi == m {
            break;
        }
        if c != query[qi] {
            continue;
        }
        if last.is_some_and(|l| ci != l + 1) {
            gaps += 1;
        }
        if boundary(ci) {
            bonus += 10;
        }
        let end = end_of(ci);
        match ranges.last_mut() {
            Some(r) if r.end == byte => r.end = end,
            _ => ranges.push(byte..end),
        }
        last = Some(ci);
        qi += 1;
    }
    if qi < m {
        return None;
    }
    let score = (500 + bonus.min(90))
        .saturating_sub(gaps * 15 + length_penalty)
        .max(1);
    Some((score, ranges))
}

#[cfg(test)]
mod tests;
