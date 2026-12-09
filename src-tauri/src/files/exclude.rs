//! Folders the user keeps out of file results.
//!
//! A pattern is either a folder (`D:\Backups`: that folder and everything in
//! it) or `**\name` (any folder called `name`, at any depth).

/// Whether `path` is inside one of the excluded folders (or is one).
pub fn is_excluded(patterns: &[String], path: &str) -> bool {
    patterns.iter().any(|p| matches(p.trim(), path))
}

fn matches(pattern: &str, path: &str) -> bool {
    let norm = |s: &str| s.replace('/', "\\").to_lowercase();
    let (pattern, path) = (norm(pattern), norm(path));
    if let Some(name) = pattern.strip_prefix("**\\") {
        let name = name.trim_matches('\\');
        return !name.is_empty() && path.split('\\').any(|part| part == name);
    }
    let folder = pattern.trim_end_matches('\\');
    if folder.is_empty() {
        return false;
    }
    path == folder
        || path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('\\'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ex(patterns: &[&str], path: &str) -> bool {
        is_excluded(&patterns.iter().map(|s| s.to_string()).collect::<Vec<_>>(), path)
    }

    #[test]
    fn a_folder_covers_what_is_inside_it() {
        assert!(ex(&[r"D:\Backups"], r"d:\backups\2024\a.txt"));
        assert!(ex(&[r"D:\Backups\"], r"D:\Backups"));
        assert!(!ex(&[r"D:\Backups"], r"D:\Backups2\a.txt"));
        assert!(!ex(&[r"D:\Backups"], r"C:\D\Backups\a.txt"));
    }

    #[test]
    fn a_name_pattern_matches_at_any_depth() {
        assert!(ex(&[r"**\vendor"], r"C:\code\app\vendor\lib.rs"));
        assert!(!ex(&[r"**\vendor"], r"C:\code\vendors\lib.rs"));
    }

    #[test]
    fn nothing_matches_an_empty_pattern() {
        assert!(!ex(&["", "  ", r"**\"], r"C:\a\b"));
        assert!(!ex(&[], r"C:\a"));
    }
}
