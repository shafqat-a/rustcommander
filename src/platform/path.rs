//! Path display and user-typed path parsing.
//! Panels call these helpers and never branch on the host separator.

use std::path::{Component, Path, PathBuf};

pub fn display(path: &Path) -> String {
    let text = path.to_string_lossy().to_string();
    if text.is_empty() {
        separator_str().to_string()
    } else {
        text
    }
}

pub fn separator() -> char {
    std::path::MAIN_SEPARATOR
}

pub fn separator_str() -> &'static str {
    std::path::MAIN_SEPARATOR_STR
}

pub fn root_of(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => {
                out.push(c);
                break;
            }
            _ => break,
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(separator_str())
    } else {
        out
    }
}

pub fn is_root(path: &Path) -> bool {
    let root = root_of(path);
    path == root || display(path) == display(&root)
}

pub fn parent(path: &Path) -> Option<PathBuf> {
    if is_root(path) {
        return Some(path.to_path_buf());
    }
    path.parent().map(|p| {
        if p.as_os_str().is_empty() {
            root_of(path)
        } else {
            p.to_path_buf()
        }
    })
}

/// Accept both `/` and `\` from the command line or a dialog, then join with `base` when relative.
pub fn parse_user(base: &Path, input: &str) -> PathBuf {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return base.to_path_buf();
    }
    base.join(typed_path(trimmed))
}

/// Converts Far separators without stripping quoted leading or trailing spaces.
pub fn typed_path(input: &str) -> PathBuf {
    let native: String = input
        .chars()
        .map(|c| {
            if c == '/' || c == '\\' {
                separator()
            } else {
                c
            }
        })
        .collect();
    PathBuf::from(native)
}

pub fn ends_with_separator(input: &str) -> bool {
    let t = input.trim();
    t.ends_with('/') || t.ends_with('\\')
}

/// Final path component. A trailing separator yields an empty name, as `PointToName` does.
pub fn point_to_name(path: &str) -> &str {
    match path.rfind(['/', '\\']) {
        Some(index) => &path[index + 1..],
        None => path,
    }
}

/// Append the path's own separator when it does not already end with one. Far's `AddEndSlash`.
pub fn append_with_slash(path: &str) -> String {
    if path.is_empty() {
        return separator_str().to_string();
    }
    if ends_with_separator(path) {
        return path.to_string();
    }
    let slash = path
        .rfind(['/', '\\'])
        .map(|i| path[i..].chars().next().unwrap())
        .unwrap_or(separator());
    let mut out = path.to_string();
    out.push(slash);
    out
}

/// Directory prefix including its trailing separator. `None` when the text has no separator.
/// This is `CutToSlash` with the slash kept.
pub fn cut_to_name(path: &str) -> Option<&str> {
    path.rfind(['/', '\\']).map(|index| &path[..=index])
}

pub fn prompt(path: &Path) -> String {
    format!("{}>", display(path))
}

/// Expand a prompt format. `$p` is [`display`], `$g` is `>`, `$$` is `$`.
/// Any other `$` and the next character stay as those two characters.
pub fn expand_prompt(path: &Path, format: &str) -> String {
    let shown = display(path);
    let mut out = String::new();
    let mut chars = format.chars();
    while let Some(ch) = chars.next() {
        if ch != '$' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('p') => out.push_str(&shown),
            Some('g') => out.push('>'),
            Some('$') => out.push('$'),
            Some(other) => {
                out.push('$');
                out.push(other);
            }
            None => out.push('$'),
        }
    }
    out
}

pub fn quote_if_needed(name: &str) -> String {
    if name.contains(' ') || name.contains('\t') || name.contains('&') || name.contains('(') {
        format!("\"{name}\"")
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_and_parent() {
        let root = root_of(Path::new("/tmp/a"));
        assert!(is_root(&root) || display(&root) == "/");
        let parent = parent(Path::new("/tmp/a")).unwrap();
        assert_eq!(display(&parent), display(Path::new("/tmp")));
    }

    #[test]
    fn parse_relative_and_slashes() {
        let base = Path::new("/work");
        let p = parse_user(base, "sub\\dir");
        assert!(display(&p).ends_with("dir"));
        assert!(p.is_absolute() || p.starts_with(base));
    }

    #[test]
    fn parse_user_accepts_both_slashes() {
        let base = Path::new("/work");
        assert_eq!(display(&parse_user(base, "a/b")), "/work/a/b");
        assert_eq!(display(&parse_user(base, "a\\b")), "/work/a/b");
    }

    #[test]
    fn dotdot_from_root_stays_root() {
        let up = parent(Path::new("/")).unwrap();
        assert!(is_root(&up));
        assert_eq!(display(&up), "/");
    }

    #[test]
    fn separators_mark_copy_into_directory_and_names_split() {
        assert!(ends_with_separator("dir/"));
        assert!(ends_with_separator("dir\\"));
        assert!(ends_with_separator("/"));
        assert!(ends_with_separator("\\"));
        assert!(!ends_with_separator("dir"));
        assert_eq!(point_to_name("/a/b/c.txt"), "c.txt");
        assert_eq!(point_to_name("c.txt"), "c.txt");
        assert_eq!(point_to_name("/a/b/"), "");
        assert_eq!(append_with_slash("/a/b"), "/a/b/");
        assert_eq!(append_with_slash("/a/b/"), "/a/b/");
        assert_eq!(append_with_slash("a\\b"), "a\\b\\");
        assert_eq!(cut_to_name("/a/b/c.txt"), Some("/a/b/"));
        assert_eq!(cut_to_name("c.txt"), None);
    }
}
