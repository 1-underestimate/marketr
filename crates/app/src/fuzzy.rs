//! Fuzzy matching for the command palette: the query's characters must
//! appear in the text in order (a subsequence), ignoring case. A simple
//! score ranks the matches: characters at word starts and runs of
//! consecutive characters count most, skipped characters a little against.
//! Works on any Unicode text. Pure, tested without a window.

/// Every matched character.
const MATCH: i32 = 1;
/// A matched character that starts a word.
const WORD_START: i32 = 8;
/// A matched character right after the previous matched one.
const CONSECUTIVE: i32 = 5;
/// Skipped characters cost one point each, up to this many per gap.
const MAX_GAP_COST: i32 = 3;

/// Lower-case form for comparing: the first char of `to_lowercase`, which
/// is the whole of it for every letter a command title uses.
fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Whether `chars[index]` starts a word: the first character, one after a
/// separator, or a capital after a small letter (`camelCase`).
fn starts_word(chars: &[char], index: usize) -> bool {
    let Some(previous) = index.checked_sub(1).map(|i| chars[i]) else {
        return true;
    };
    let current = chars[index];
    !previous.is_alphanumeric() || (previous.is_lowercase() && current.is_uppercase())
}

/// How well `query` matches `text`, or `None` when its characters do not
/// all appear in order. Higher is better; an empty query scores 0. Finds
/// the best placement, not just the leftmost one, in time linear in the
/// text for each query character.
pub fn score(query: &str, text: &str) -> Option<i32> {
    let query: Vec<char> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(fold)
        .collect();
    if query.is_empty() {
        return Some(0);
    }
    let original: Vec<char> = text.chars().collect();
    let folded: Vec<char> = original.iter().copied().map(fold).collect();
    let n = folded.len();
    if query.len() > n {
        return None;
    }
    let bonus = |j: usize| {
        MATCH
            + if starts_word(&original, j) {
                WORD_START
            } else {
                0
            }
    };

    // best[j]: best score with the current query character placed at j.
    let mut best: Vec<Option<i32>> = (0..n)
        .map(|j| (folded[j] == query[0]).then(|| bonus(j) - (j as i32).min(MAX_GAP_COST)))
        .collect();
    for &wanted in &query[1..] {
        let mut next = vec![None; n];
        // Best of the previous row far enough back to pay the full gap cost.
        let mut far: Option<i32> = None;
        for j in 0..n {
            if j > MAX_GAP_COST as usize {
                far = far.max(best[j - 1 - MAX_GAP_COST as usize]);
            }
            if folded[j] != wanted {
                continue;
            }
            let mut from = far.map(|score| score - MAX_GAP_COST);
            for skipped in 0..MAX_GAP_COST as usize {
                let Some(k) = j.checked_sub(skipped + 1) else {
                    break;
                };
                let step = if skipped == 0 {
                    CONSECUTIVE
                } else {
                    -(skipped as i32)
                };
                from = from.max(best[k].map(|score| score + step));
            }
            next[j] = from.map(|score| score + bonus(j));
        }
        best = next;
    }
    best.into_iter().flatten().max()
}

/// The indices of `items` that `query` matches, best first. An item is one
/// or more texts, its shown title first and then aliases; its best text
/// counts. Equal scores keep shorter titles first, then the given order.
pub fn rank<T: AsRef<str>, I: AsRef<[T]>>(query: &str, items: &[I]) -> Vec<usize> {
    let mut scored: Vec<(i32, usize, usize)> = items
        .iter()
        .enumerate()
        .filter_map(|(index, texts)| {
            let texts = texts.as_ref();
            let best = texts
                .iter()
                .filter_map(|text| score(query, text.as_ref()))
                .max()?;
            let title = texts
                .first()
                .map_or(0, |title| title.as_ref().chars().count());
            Some((best, title, index))
        })
        .collect();
    if query.trim().is_empty() {
        // Nothing typed: the given order, untouched.
        return scored.into_iter().map(|(_, _, index)| index).collect();
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    scored.into_iter().map(|(_, _, index)| index).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranked<'a>(query: &str, texts: &[&'a str]) -> Vec<&'a str> {
        let items: Vec<[&str; 1]> = texts.iter().map(|text| [*text]).collect();
        rank(query, &items)
            .into_iter()
            .map(|index| texts[index])
            .collect()
    }

    #[test]
    fn matches_are_case_insensitive_subsequences() {
        assert!(score("notes", "View: Open Notes").is_some());
        assert!(score("NOTES", "view: open notes").is_some());
        assert!(score("vON", "View: Open Notes").is_some());
        assert!(score("tbd", "Dock: Toggle Bottom Dock").is_some());
        // Order matters, and every character must be there.
        assert_eq!(score("seton", "View: Open Notes"), None);
        assert_eq!(score("notesx", "View: Open Notes"), None);
        assert_eq!(score("zzz", "Quit"), None);
        assert_eq!(score("quitting", "Quit"), None);
    }

    #[test]
    fn spaces_in_the_query_are_ignored() {
        assert_eq!(
            score("open notes", "View: Open Notes"),
            score("opennotes", "View: Open Notes")
        );
        assert_eq!(score("   ", "Anything"), Some(0));
    }

    #[test]
    fn an_empty_query_matches_everything_in_order() {
        let texts = ["b", "a", "c"];
        assert_eq!(ranked("", &texts), ["b", "a", "c"]);
        assert_eq!(score("", ""), Some(0));
    }

    #[test]
    fn word_starts_beat_letters_inside_words() {
        // "ob": O-pen B-oard against the inside of j-ob, o-b...
        let texts = ["Job board", "Open Board"];
        assert_eq!(ranked("ob", &texts), ["Open Board", "Job board"]);
        assert!(score("ob", "Open Board") > score("ob", "Job board"));
        // camelCase humps count as word starts.
        assert!(score("pe", "postEditor") > score("pe", "pipeline"));
    }

    #[test]
    fn consecutive_letters_beat_scattered_ones() {
        // Neither placement starts a word; only the run differs.
        assert!(score("abc", "xabcx") > score("abc", "xaxbxcx"));
        // A word start and a run beat a run inside a word.
        assert!(score("log", "Show Log") > score("log", "Show Dialog"));
        let texts = ["Section: Close Section", "View: Open Notes"];
        assert_eq!(ranked("note", &texts), ["View: Open Notes"]);
    }

    #[test]
    fn the_best_placement_wins_not_the_first() {
        // The leftmost "n" is inside "Open"; the best one starts "Notes".
        let best = score("notes", "View: Open Notes").unwrap();
        let leftmost_only = score("notes", "Opennotes").unwrap();
        assert!(best > leftmost_only);
    }

    #[test]
    fn ties_prefer_shorter_texts_then_the_given_order() {
        let items = [["Show Log Files"], ["Show Log"], ["Show Log"]];
        assert_eq!(rank("log", &items), [1, 2, 0]);
    }

    #[test]
    fn an_alias_can_match_where_the_title_does_not() {
        let items = [
            ["View: Toggle File Tree", "view.toggle-file-tree"],
            ["Dock: Show AI", "dock.show.ai"],
        ];
        // "dock.show" only spells the second item's id.
        assert_eq!(rank("dock.show", &items), [1]);
        // The best of title and alias counts.
        assert_eq!(rank("ai", &items)[0], 1);
        let none: [[&str; 2]; 0] = [];
        assert!(rank("x", &none).is_empty());
    }

    #[test]
    fn works_on_text_that_is_not_ascii() {
        assert!(score("ノート", "表示: ノートを開く").is_some());
        assert!(score("ﾉｰﾄ", "ノート").is_none());
        assert!(score("ÉT", "café: état").is_some());
    }

    #[test]
    fn the_palette_puts_the_obvious_command_first() {
        let texts = [
            "View: Open Notes",
            "View: Toggle File Tree",
            "Dock: Toggle Bottom Dock",
            "Dock: Toggle Right Dock",
            "Dock: Show Terminal",
            "Section: Switch to Contents",
            "App: Quit",
        ];
        assert_eq!(ranked("term", &texts)[0], "Dock: Show Terminal");
        assert_eq!(ranked("tbd", &texts)[0], "Dock: Toggle Bottom Dock");
        assert_eq!(ranked("trd", &texts)[0], "Dock: Toggle Right Dock");
        assert_eq!(ranked("quit", &texts), ["App: Quit"]);
        assert_eq!(ranked("cont", &texts)[0], "Section: Switch to Contents");
        assert_eq!(ranked("tree", &texts)[0], "View: Toggle File Tree");
    }
}
