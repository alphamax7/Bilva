//! Everything search syntax — the small pure part of the Everything lookup
//! (the DLL calls live in the shell; `FINDINGS/flow-launcher.md`).

/// Prepare a typed query for Everything: trimmed, inner quotes removed, and
/// wrapped in quotes when it contains a space so the whole phrase is matched
/// instead of each word separately.
pub fn escape_query(query: &str) -> String {
    let q = query.trim().replace('"', "");
    if q.is_empty() {
        return String::new();
    }
    if q.contains(char::is_whitespace) {
        format!("\"{q}\"")
    } else {
        q
    }
}

/// Is a result a file path (has a drive letter or a separator)? Everything
/// can also return volume and folder entries.
pub fn looks_like_a_path(s: &str) -> bool {
    s.len() > 2 && s.as_bytes()[1] == b':'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_word_is_left_alone() {
        assert_eq!(escape_query("report"), "report");
    }

    #[test]
    fn a_phrase_gets_quotes() {
        assert_eq!(escape_query("annual report"), "\"annual report\"");
    }

    #[test]
    fn quotes_are_removed_and_spaces_trimmed() {
        assert_eq!(escape_query("  my \"file\"  "), "\"my file\"");
        assert_eq!(escape_query("   "), "");
    }

    #[test]
    fn a_drive_path_is_recognised() {
        assert!(looks_like_a_path("C:\\Users\\me\\a.txt"));
        assert!(!looks_like_a_path("a.txt"));
        assert!(!looks_like_a_path("C:"));
    }
}
