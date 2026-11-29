//! What the app did and what went wrong, for the Log panel: the newest
//! entries, kept in memory. Things the user must see at once are shown as
//! notifications too; the log is where to look afterwards. Pure, tested
//! without a window.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Entries kept; older ones are dropped.
pub const MAX_ENTRIES: usize = 500;
/// Longest text of one entry, in characters.
const MAX_TEXT_CHARS: usize = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Warning,
    Error,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub at: Instant,
    pub level: Level,
    /// One line.
    pub text: String,
}

#[derive(Debug, Default)]
pub struct Log {
    entries: VecDeque<Entry>,
}

impl Log {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an entry as one line of bounded length; the oldest entry goes
    /// when there are `MAX_ENTRIES`.
    pub fn push(&mut self, level: Level, text: &str) {
        let line: String = text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(MAX_TEXT_CHARS)
            .collect();
        if line.is_empty() {
            return;
        }
        if self.entries.len() >= MAX_ENTRIES {
            self.entries.pop_front();
        }
        self.entries.push_back(Entry {
            at: Instant::now(),
            level,
            text: line,
        });
    }

    /// The entries, newest first.
    pub fn newest_first(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().rev()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// How long ago, in a few characters: "now", "12s", "3m", "2h", "5d".
pub fn age(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    match seconds {
        0..=2 => "now".to_string(),
        3..=59 => format!("{seconds}s"),
        60..=3599 => format!("{}m", seconds / 60),
        3600..=86_399 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_come_back_newest_first_as_single_lines() {
        let mut log = Log::new();
        assert!(log.is_empty());
        log.push(Level::Info, "first");
        log.push(Level::Error, "second\nwith  a   break");
        log.push(Level::Warning, "   ");
        let seen: Vec<(Level, &str)> = log
            .newest_first()
            .map(|entry| (entry.level, entry.text.as_str()))
            .collect();
        assert_eq!(
            seen,
            [(Level::Error, "second with a break"), (Level::Info, "first")]
        );
    }

    #[test]
    fn the_log_keeps_the_newest_entries_and_bounds_their_length() {
        let mut log = Log::new();
        for n in 0..MAX_ENTRIES + 10 {
            log.push(Level::Info, &format!("entry {n}"));
        }
        assert_eq!(log.len(), MAX_ENTRIES);
        assert_eq!(log.newest_first().next().unwrap().text, format!("entry {}", MAX_ENTRIES + 9));
        assert_eq!(log.newest_first().last().unwrap().text, "entry 10");

        log.push(Level::Info, &"日本語".repeat(1000));
        assert_eq!(log.newest_first().next().unwrap().text.chars().count(), MAX_TEXT_CHARS);
    }

    #[test]
    fn ages_read_in_a_few_characters() {
        let age_of = |seconds: u64| age(Duration::from_secs(seconds));
        assert_eq!(age_of(0), "now");
        assert_eq!(age_of(2), "now");
        assert_eq!(age_of(12), "12s");
        assert_eq!(age_of(59), "59s");
        assert_eq!(age_of(60), "1m");
        assert_eq!(age_of(3599), "59m");
        assert_eq!(age_of(7200), "2h");
        assert_eq!(age_of(5 * 86_400), "5d");
    }
}
