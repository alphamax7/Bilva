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
            SortKey::Name => natural_cmp(&a.name, &b.name),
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

/// Explorer's ordering (`StrCmpLogicalW`): runs of digits compare as numbers,
/// the rest case-insensitively, so `file2` sorts before `file10`.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        let (ca, cb) = (a[i], b[j]);
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            // compare the two digit runs as numbers (leading zeros ignored)
            let (si, sj) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let na = trim_zeros(&a[si..i]);
            let nb = trim_zeros(&b[sj..j]);
            let ord = na.len().cmp(&nb.len()).then_with(|| na.cmp(nb));
            if ord != std::cmp::Ordering::Equal {
                return ord;
            }
        } else {
            let la = ca.to_ascii_lowercase();
            let lb = cb.to_ascii_lowercase();
            if la != lb {
                return la.cmp(&lb);
            }
            i += 1;
            j += 1;
        }
    }
    // both ran out together → equal (so file007 == file7); the shorter is less
    if i >= a.len() && j >= b.len() {
        std::cmp::Ordering::Equal
    } else if i >= a.len() {
        std::cmp::Ordering::Less
    } else {
        std::cmp::Ordering::Greater
    }
}

fn trim_zeros(digits: &[u8]) -> &[u8] {
    let mut k = 0;
    while k + 1 < digits.len() && digits[k] == b'0' {
        k += 1;
    }
    &digits[k..]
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

    #[test]
    fn names_sort_naturally_file2_before_file10() {
        let mut entries = vec![
            e("file10", false, 0),
            e("file2", false, 0),
            e("file1", false, 0),
        ];
        sort(&mut entries, SortKey::Name, true);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["file1", "file2", "file10"]);
    }

    #[test]
    fn natural_compare_ignores_case_and_leading_zeros() {
        assert_eq!(natural_cmp("File2", "file10"), std::cmp::Ordering::Less);
        assert_eq!(natural_cmp("file007", "file7"), std::cmp::Ordering::Equal);
        assert_eq!(natural_cmp("a", "b"), std::cmp::Ordering::Less);
        assert_eq!(natural_cmp("b", "a"), std::cmp::Ordering::Greater);
        assert_eq!(natural_cmp("abc", "abc"), std::cmp::Ordering::Equal);
        assert_eq!(natural_cmp("abc", "abcd"), std::cmp::Ordering::Less);
    }
}
