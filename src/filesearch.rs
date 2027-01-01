//! File search for Quick Search — the walk backend of the Flow Launcher
//! split (Everything, then the Windows Index, then a walk; `FINDINGS/flow-launcher.md`).
//!
//! Pure logic over `std::fs`: a depth- and budget-limited walk of a root
//! directory, scoring file names against the query.

use std::path::Path;

/// One file found by the walk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// Full path.
    pub path: String,
    /// File name alone.
    pub name: String,
    /// Match score, higher is better.
    pub score: i32,
}

/// How deep the walk goes below the root.
pub const MAX_DEPTH: usize = 4;
/// How many directory entries the walk looks at before it stops.
pub const BUDGET: usize = 20_000;

/// Directories that are never worth walking.
fn skipped_dir(name: &str) -> bool {
    matches!(
        name,
        "AppData"
            | "node_modules"
            | "target"
            | ".git"
            | "$RECYCLE.BIN"
            | "System Volume Information"
            | "Windows"
            | "ProgramData"
    ) || name.starts_with('.')
}

/// Score a file name against the query: 100 exact, 80 prefix, 60 substring,
/// 30 subsequence, 0 no match. Case-insensitive.
pub fn score(name: &str, query: &str) -> i32 {
    let n = name.to_lowercase();
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return 0;
    }
    if n == q {
        return 100;
    }
    if n.starts_with(&q) {
        return 80;
    }
    if n.contains(&q) {
        return 60;
    }
    // a subsequence of the characters, in order ("vs" → "Visual Studio")
    let mut it = n.chars();
    if q.chars().all(|c| it.any(|x| x == c)) {
        return 30;
    }
    0
}

/// Walk `root` and return the best `limit` matches, best first.
pub fn search(root: &Path, query: &str, limit: usize) -> Vec<Hit> {
    if query.trim().is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut hits: Vec<Hit> = Vec::new();
    let mut budget = BUDGET;
    walk(root, query, 0, &mut budget, &mut hits);
    hits.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    hits.truncate(limit);
    hits
}

fn walk(dir: &Path, query: &str, depth: usize, budget: &mut usize, out: &mut Vec<Hit>) {
    if depth > MAX_DEPTH || *budget == 0 {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries {
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if is_dir {
            if !skipped_dir(&name) {
                walk(&path, query, depth + 1, budget, out);
            }
        } else {
            let s = score(&name, query);
            if s > 0 {
                out.push(Hit {
                    path: path.to_string_lossy().to_string(),
                    name,
                    score: s,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_root(tag: &str) -> std::path::PathBuf {
        let root =
            std::env::temp_dir().join(format!("bilva-filesearch-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("docs/deep")).unwrap();
        fs::create_dir_all(root.join(".hidden")).unwrap();
        fs::write(root.join("report.txt"), "x").unwrap();
        fs::write(root.join("docs/Report-2026.txt"), "x").unwrap();
        fs::write(root.join("docs/deep/notes.md"), "x").unwrap();
        fs::write(root.join(".hidden/secret.txt"), "x").unwrap();
        root
    }

    #[test]
    fn the_scores_rank_exact_then_prefix_then_substring() {
        assert_eq!(score("report.txt", "report.txt"), 100);
        assert_eq!(score("report.txt", "rep"), 80);
        assert_eq!(score("report.txt", "port"), 60);
        assert_eq!(score("report.txt", "rpt"), 30);
        assert_eq!(score("report.txt", "zzz"), 0);
        assert_eq!(score("report.txt", ""), 0);
    }

    #[test]
    fn a_walk_finds_files_in_subdirectories_best_first() {
        let root = temp_root("walk");
        let hits = search(&root, "report", 10);
        let names: Vec<&str> = hits.iter().map(|h| h.name.as_str()).collect();
        assert!(names.contains(&"report.txt"), "{names:?}");
        assert!(names.contains(&"Report-2026.txt"), "{names:?}");
        // both start with "report": the two top hits, in name order
        assert_eq!(hits.len(), 2, "{names:?}");
        assert!(hits[0].name.to_lowercase().starts_with("report"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn hidden_directories_are_skipped() {
        let root = temp_root("hidden");
        let hits = search(&root, "secret", 10);
        assert!(hits.is_empty(), "{hits:?}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_empty_query_finds_nothing_and_the_limit_holds() {
        let root = temp_root("limit");
        assert!(search(&root, "  ", 10).is_empty());
        let hits = search(&root, "t", 1);
        assert!(hits.len() <= 1);
        let _ = fs::remove_dir_all(&root);
    }
}
