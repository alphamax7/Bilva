//! The start menu — `TODO.md` Phase 4: the app list, grouped by letter and
//! filtered as you type.

/// One app in the menu.
#[derive(Debug, Clone, PartialEq)]
pub struct AppEntry {
    pub name: String,
    pub pinned: bool,
}

/// Group the apps by their first letter (A–Z; anything else under `#`),
/// sorted inside each group by name. Returns `(letter, indices)` pairs.
pub fn groups(apps: &[AppEntry]) -> Vec<(char, Vec<usize>)> {
    let mut out: Vec<(char, Vec<usize>)> = Vec::new();
    let mut order: Vec<usize> = (0..apps.len()).collect();
    order.sort_by_key(|&i| (letter(&apps[i].name), apps[i].name.to_lowercase()));

    for i in order {
        let c = letter(&apps[i].name);
        match out.last_mut() {
            Some((last, list)) if *last == c => list.push(i),
            _ => out.push((c, vec![i])),
        }
    }
    out
}

fn letter(name: &str) -> char {
    let c = name.chars().next().map(|c| c.to_ascii_uppercase());
    match c {
        Some(c) if c.is_ascii_alphabetic() => c,
        _ => '#',
    }
}

/// Filter the apps for a query, best match first (`crate::search::score`).
pub fn filter(apps: &[AppEntry], query: &str) -> Vec<usize> {
    let mut scored: Vec<(i32, usize)> = apps
        .iter()
        .enumerate()
        .filter_map(|(i, app)| crate::search::score(query, &app.name).map(|s| (s, i)))
        .collect();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| apps[a.1].name.cmp(&apps[b.1].name))
    });
    scored.into_iter().map(|(_, i)| i).collect()
}

/// The entries of one page (`page` counts from 0), or an empty slice past
/// the end.
pub fn page(items: &[usize], page: usize, page_size: usize) -> &[usize] {
    let size = page_size.max(1);
    let start = page.saturating_mul(size);
    if start >= items.len() {
        return &[];
    }
    let end = (start + size).min(items.len());
    &items[start..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> AppEntry {
        AppEntry {
            name: name.into(),
            pinned: false,
        }
    }

    #[test]
    fn apps_are_grouped_by_first_letter() {
        let apps = vec![app("Calculator"), app("Notepad"), app("Chrome")];
        let g = groups(&apps);
        let letters: Vec<char> = g.iter().map(|(c, _)| *c).collect();
        assert_eq!(letters, vec!['C', 'N']);
        assert_eq!(g[0].1.len(), 2); // Calculator and Chrome
    }

    #[test]
    fn a_name_that_is_not_a_letter_goes_under_hash() {
        let apps = vec![app("7-Zip"), app("Zoom")];
        let g = groups(&apps);
        assert_eq!(g[0].0, '#');
        assert_eq!(g[1].0, 'Z');
    }

    #[test]
    fn names_sort_case_insensitively_inside_a_group() {
        let apps = vec![app("chrome"), app("Calculator")];
        let g = groups(&apps);
        let names: Vec<&str> = g[0].1.iter().map(|&i| apps[i].name.as_str()).collect();
        assert_eq!(names, vec!["Calculator", "chrome"]);
    }

    #[test]
    fn filtering_puts_the_best_match_first() {
        let apps = vec![app("Paint"), app("Notepad"), app("Notepad++")];
        let found = filter(&apps, "notepad");
        assert_eq!(apps[found[0]].name, "Notepad");
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn an_empty_query_matches_every_app() {
        let apps = vec![app("A"), app("B")];
        assert_eq!(filter(&apps, "").len(), 2);
    }

    #[test]
    fn paging_walks_through_the_list() {
        let items: Vec<usize> = (0..7).collect();
        assert_eq!(page(&items, 0, 3), &[0, 1, 2]);
        assert_eq!(page(&items, 1, 3), &[3, 4, 5]);
        assert_eq!(page(&items, 2, 3), &[6]);
        assert!(page(&items, 3, 3).is_empty());
    }

    #[test]
    fn a_zero_page_size_still_makes_progress() {
        let items = [0usize, 1, 2];
        assert_eq!(page(&items, 0, 0), &[0]);
        assert_eq!(page(&items, 1, 0), &[1]);
    }
}
