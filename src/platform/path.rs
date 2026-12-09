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

/// Expand the configured Far prompt for callers that only need its text.
pub fn expand_prompt(path: &Path, format: &str) -> String {
    format_prompt(path, format, 0).0
}

/// Far's `$#nn` limits the prompt to a percentage of the command row.
pub(crate) fn format_prompt(path: &Path, format: &str, stack_depth: usize) -> (String, usize) {
    let (spans, width) = crate::cmdline::prompt::segments(path, format, stack_depth);
    (spans.into_iter().map(|span| span.content.into_owned()).collect(), width)
}

pub(crate) fn expand_segment(path: &Path, format: &str, stack_depth: usize, width: &mut usize,
    spans: &mut Vec<ratatui::text::Span<'static>>, style: ratatui::style::Style) {
    let mut out = String::new();
    let expanded = super::env::expand_percent(format);
    let mut chars = expanded.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '$' {
            out.push(ch);
            continue;
        }
        let Some(code) = chars.next() else {
            out.push('$');
            break;
        };
        match code.to_ascii_uppercase() {
            'M' => {
                if let Some((_, fs, device)) = super::panel_info::volume(path) {
                    if matches!(fs.as_str(), "nfs" | "nfs4" | "cifs" | "smb3" | "fuse.sshfs") {
                        out.push_str(&device);
                    }
                }
            }
            'N' => {
                let drive = match path.components().next() {
                    Some(std::path::Component::Prefix(prefix)) => match prefix.kind() {
                        std::path::Prefix::Disk(drive) | std::path::Prefix::VerbatimDisk(drive) => char::from(drive).to_ascii_uppercase(),
                        _ => '?',
                    },
                    _ => '?',
                };
                out.push(drive);
            }
            '@' => {
                if let (Some(left), Some(right)) = (chars.next(), chars.next()) {
                    if super::panel_info::access().is_some_and(|(_, elevated)| elevated) {
                        out.push(left);
                        out.push_str(&crate::lang::msg("MConfigCmdlinePromptFormatAdmin"));
                        out.push(right);
                    }
                }
            }
            '+' => out.extend(std::iter::repeat_n('+', stack_depth)),
            'P' => out.push_str(&display(path)),
            'W' => out.push_str(&path.file_name().unwrap_or_default().to_string_lossy()),
            'H' => {
                if out.pop().is_none() {
                    if let Some(last) = spans.iter_mut().rev().find(|span| !span.content.is_empty()) {
                        last.content.to_mut().pop();
                    }
                }
            }
            'D' => out.push_str(&super::chrono::format_date(Some(super::chrono::now()))),
            'T' => out.push_str(&super::chrono::format_clock(super::chrono::now())),
            'A' => out.push('&'),
            'B' => out.push('|'),
            'C' => out.push('('),
            'F' => out.push(')'),
            'G' => out.push('>'),
            'L' => out.push('<'),
            'Q' => out.push('='),
            'S' => out.push(' '),
            '$' => out.push('$'),
            '#' if chars.peek().is_some_and(char::is_ascii_digit) => {
                let mut value = 0usize;
                while let Some(digit) = chars.next_if(char::is_ascii_digit) {
                    value = (value * 10 + (digit as usize - '0' as usize)).min(100);
                }
                *width = if value == 0 { 50 } else { value.clamp(5, 95) };
            }
            _ => {}
        }
    }
    if !out.is_empty() { spans.push(ratatui::text::Span::styled(out, style)); }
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
    fn far_prompt_expands_stack_drive_elevation_and_consumes_unknown_codes() {
        let path = Path::new("/");
        let (text, _) = format_prompt(path, "$+$n$@[]$z", 3);
        let mut wanted = String::from("+++?");
        if crate::platform::panel_info::access().is_some_and(|(_, elevated)| elevated) {
            wanted.push_str(&format!("[{}]", crate::lang::msg("MConfigCmdlinePromptFormatAdmin")));
        }
        assert_eq!(text, wanted);
    }

    #[test]
    fn far_prompt_escapes_are_case_insensitive_and_backspace_removes_one_character() {
        let dir = Path::new("/tmp/café");
        assert_eq!(expand_prompt(dir, "$W$H$S$A$B$C$F$G$L$Q$$"), "caf &|()><=$");
        assert_eq!(expand_prompt(dir, "$H$P$g"), "/tmp/café>");
    }

    #[test]
    fn configured_prompt_expands_environment_date_and_time() {
        let dir = Path::new("/tmp");
        let user_home = crate::platform::env::var("HOME").unwrap();
        assert_eq!(expand_prompt(dir, "[%HOME%]"), format!("[{user_home}]"));
        let rendered = expand_prompt(dir, "$D $T");
        let (date, time) = rendered.split_once(' ').unwrap();
        assert!(::chrono::NaiveDate::parse_from_str(date, "%d.%m.%y").is_ok());
        assert!(::chrono::NaiveTime::parse_from_str(time, "%H:%M:%S").is_ok());
    }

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
