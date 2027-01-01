//! The file manager — `TODO.md` Phase 4: sorting and selection for a
//! directory listing.

/// One entry in a listing.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Kind,
}

/// Sort a listing: directories first, then by the key (name comparisons
/// ignore case).
pub fn sort(entries: &mut [Entry], key: SortKey, ascending: bool) {
    entries.sort_by(|a, b| {
        let dir = b.is_dir.cmp(&a.is_dir); // directories first
        if dir != std::cmp::Ordering::Equal {
            return dir;
        }
        let by_key = match key {
            SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortKey::Size => a.size.cmp(&b.size),
            SortKey::Kind => extension(a.name.as_str()).cmp(extension(b.name.as_str())),
        };
        if ascending {
            by_key.then_with(|| a.name.cmp(&b.name))
        } else {
            by_key.reverse().then_with(|| a.name.cmp(&b.name))
        }
    });
}

fn extension(name: &str) -> &str {
    name.rsplit_once('.').map(|(_, e)| e).unwrap_or("")
}

/// The inclusive range a shift-click selects between two indices.
pub fn select_range(anchor: usize, to: usize) -> (usize, usize) {
    if anchor <= to {
        (anchor, to)
    } else {
        (to, anchor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, is_dir: bool, size: u64) -> Entry {
        Entry {
            name: name.into(),
            is_dir,
            size,
        }
    }

    #[test]
    fn directories_come_first_even_when_sorting_descending() {
        let mut entries = vec![e("zebra.txt", false, 10), e("alpha", true, 0)];
        sort(&mut entries, SortKey::Name, false);
        assert!(entries[0].is_dir);
    }

    #[test]
    fn names_sort_case_insensitively() {
        let mut entries = vec![e("beta.txt", false, 1), e("Alpha.txt", false, 1)];
        sort(&mut entries, SortKey::Name, true);
        assert_eq!(entries[0].name, "Alpha.txt");
    }

    #[test]
    fn size_sorting_goes_both_ways() {
        let mut entries = vec![e("a", false, 10), e("b", false, 300), e("c", false, 50)];
        sort(&mut entries, SortKey::Size, true);
        assert_eq!(
            entries.iter().map(|e| e.size).collect::<Vec<_>>(),
            vec![10, 50, 300]
        );
        sort(&mut entries, SortKey::Size, false);
        assert_eq!(
            entries.iter().map(|e| e.size).collect::<Vec<_>>(),
            vec![300, 50, 10]
        );
    }

    #[test]
    fn kind_sorting_groups_extensions() {
        let mut entries = vec![
            e("a.png", false, 1),
            e("b.txt", false, 1),
            e("c.png", false, 1),
        ];
        sort(&mut entries, SortKey::Kind, true);
        assert_eq!(entries[0].name, "a.png");
        assert_eq!(entries[2].name, "b.txt");
    }

    #[test]
    fn a_shift_click_range_is_ordered() {
        assert_eq!(select_range(2, 5), (2, 5));
        assert_eq!(select_range(5, 2), (2, 5));
        assert_eq!(select_range(3, 3), (3, 3));
    }
}
