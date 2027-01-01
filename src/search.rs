//! Quick search (`Alt+Space`) — `TODO.md` Phase 4: ranking a name against a
//! query. Pure scoring; the launcher that uses it is later.

/// How well `name` matches `query`: higher is better, `None` for no match.
///
/// A prefix beats a word-start substring, which beats a plain substring,
/// which beats a subsequence ("vs" finds "Visual Studio").
pub fn score(query: &str, name: &str) -> Option<i32> {
    let q = query.trim().to_lowercase();
    let n = name.to_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    if n.starts_with(&q) {
        return Some(1000 - n.len() as i32);
    }
    // a word start: after a space, a dash, a dot or an underscore
    for (i, _) in n.match_indices(&q) {
        let at_word = i == 0
            || matches!(
                n.as_bytes()[i - 1],
                b' ' | b'-' | b'_' | b'.' | b'/' | b'\\'
            );
        if at_word {
            return Some(800 - i as i32);
        }
    }
    if let Some(i) = n.find(&q) {
        return Some(500 - i as i32);
    }
    // a subsequence: every query letter in order
    let mut it = n.chars();
    for c in q.chars() {
        if !it.any(|x| x == c) {
            return None;
        }
    }
    Some(100)
}

/// The names sorted best first, dropping those that do not match.
pub fn rank<'a>(query: &str, names: &[&'a str]) -> Vec<&'a str> {
    let mut scored: Vec<(i32, &'a str)> = names
        .iter()
        .filter_map(|&name| score(query, name).map(|s| (s, name)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    scored.into_iter().map(|(_, name)| name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_query_matches_everything_equally() {
        assert_eq!(score("", "Notepad"), Some(0));
        assert_eq!(score("   ", "Notepad"), Some(0));
    }

    #[test]
    fn a_prefix_is_the_best_match() {
        let prefix = score("note", "Notepad").unwrap();
        let middle = score("ote", "Notepad").unwrap();
        assert!(prefix > middle);
    }

    #[test]
    fn a_word_start_beats_a_plain_substring() {
        let word_start = score("st", "Visual Studio").unwrap();
        let plain = score("tu", "Visual Studio").unwrap();
        assert!(word_start > plain);
    }

    #[test]
    fn a_subsequence_still_matches() {
        assert!(score("vs", "Visual Studio").is_some());
        assert!(score("xyz", "Visual Studio").is_none());
    }

    #[test]
    fn case_is_ignored() {
        assert_eq!(score("NOTE", "notepad"), score("note", "Notepad"));
    }

    #[test]
    fn rank_puts_the_best_first_and_drops_the_rest() {
        let names = ["Notepad", "Paint", "Calculator", "Settings"];
        let ranked = rank("not", &names);
        assert_eq!(ranked[0], "Notepad");
        assert_eq!(ranked.len(), 1);
    }

    #[test]
    fn rank_is_stable_for_equal_scores() {
        let names = ["Alpha", "Alpha"];
        assert_eq!(rank("al", &names).len(), 2);
    }
}
