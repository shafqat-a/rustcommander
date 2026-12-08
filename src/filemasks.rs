//! Far-style file masks: `*`, `?`, lists separated by `,` `;` or space, and `|` exclusions.
//! Named groups expand from the active profile before the include/exclude split.

use crate::platform::fs::names_case_sensitive;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};

#[derive(Clone, Debug)]
pub struct MaskGroups(Arc<HashMap<String, String>>);

impl Default for MaskGroups {
    fn default() -> Self {
        static DEFAULTS: LazyLock<MaskGroups> = LazyLock::new(|| {
            MaskGroups::from_rows([
                ("arc".into(), crate::config::MASK_GROUP_ARC.into()),
                ("temp".into(), crate::config::MASK_GROUP_TEMP.into()),
                ("exec".into(), crate::config::MASK_GROUP_EXEC.into()),
            ])
        });
        DEFAULTS.clone()
    }
}

impl MaskGroups {
    pub fn from_rows(rows: impl IntoIterator<Item = (String, String)>) -> Self {
        Self(Arc::new(rows.into_iter().collect()))
    }

    // Far replaces all exact occurrences of each group before choosing the next
    // name. An unknown or previously expanded group has an empty replacement.
    fn expand<'a>(&self, spec: &'a str) -> Option<std::borrow::Cow<'a, str>> {
        use std::borrow::Cow;
        const MAX_BYTES: usize = 256 * 1024;
        const MAX_PASSES: usize = 512;
        let mut text = Cow::Borrowed(spec);
        let mut used = HashSet::new();
        let mut start = 0;
        let mut passes = 0;
        while let Some(left) = text[start..].find('<').map(|i| start + i) {
            let Some(right) = text[left..].find('>').map(|i| left + i) else {
                break;
            };
            let name = &text[left + 1..right];
            if name.eq_ignore_ascii_case("dir") && !self.0.contains_key(name) {
                start = right + 1;
                continue;
            }
            passes += 1;
            if passes > MAX_PASSES || text.len() > MAX_BYTES {
                return None;
            }
            let value = if used.insert(name.to_owned()) {
                self.0.get(name).map(String::as_str).unwrap_or("")
            } else {
                ""
            };
            let token = &text[left..=right];
            let count = text.matches(token).count();
            if value
                .len()
                .saturating_sub(token.len())
                .saturating_mul(count)
                > MAX_BYTES - text.len()
            {
                return None;
            }
            text = Cow::Owned(text.replace(token, value));
            start = 0;
        }
        Some(text)
    }
}

/// Far `filemasks`. `set` rejects a blank mask. `compare` is the name check.
#[derive(Clone, Debug)]
pub struct FileMasks {
    include: Vec<Pattern>,
    exclude: Vec<Pattern>,
    valid: bool,
}

/// Panel filters still construct a mask in one step. A blank filter matches every name.
#[derive(Clone, Debug)]
pub struct Mask(FileMasks);

#[derive(Clone, Debug)]
enum Pattern {
    Glob(String),
    Dir,
}

impl FileMasks {
    pub fn new() -> Self {
        Self {
            include: Vec::new(),
            exclude: Vec::new(),
            valid: false,
        }
    }

    pub fn set(&mut self, text: &str) -> bool {
        self.set_with_groups(text, &MaskGroups::default())
    }

    pub fn set_with_groups(&mut self, text: &str, groups: &MaskGroups) -> bool {
        self.include.clear();
        self.exclude.clear();
        self.valid = false;
        let Some(text) = groups.expand(text) else {
            return false;
        };
        let (include, exclude) = split_exclude(&text);
        self.include = parse_list(include);
        self.exclude = parse_list(exclude);
        if self.include.is_empty() && self.exclude.is_empty() {
            return false;
        }
        if self.include.is_empty() {
            self.include.push(Pattern::Glob("*".to_string()));
        }
        self.valid = true;
        true
    }

    pub fn compare(&self, name: &str) -> bool {
        self.matches(name, false)
    }

    pub fn matches(&self, name: &str, is_dir: bool) -> bool {
        if !self.valid {
            return false;
        }
        if self.exclude.iter().any(|p| p.matches(name, is_dir)) {
            return false;
        }
        self.include.iter().any(|p| p.matches(name, is_dir))
    }
}

impl Default for FileMasks {
    fn default() -> Self {
        Self::new()
    }
}

impl Mask {
    pub fn new(spec: &str) -> Self {
        Self::with_groups(spec, &MaskGroups::default())
    }
    pub fn with_groups(spec: &str, groups: &MaskGroups) -> Self {
        let mut masks = FileMasks::new();
        if spec.trim().is_empty() {
            let _ = masks.set("*");
        } else {
            let _ = masks.set_with_groups(spec, groups);
        }
        Self(masks)
    }

    pub fn matches(&self, name: &str, is_dir: bool) -> bool {
        self.0.matches(name, is_dir)
    }
}

fn split_exclude(spec: &str) -> (&str, &str) {
    let mut quoted = false;
    for (index, ch) in spec.char_indices() {
        match ch {
            '"' => quoted = !quoted,
            '|' if !quoted => return (&spec[..index], &spec[index + 1..]),
            _ => {}
        }
    }
    (spec, "")
}

fn parse_list(spec: &str) -> Vec<Pattern> {
    let mut patterns = Vec::new();
    let mut token = String::new();
    let mut quoted = false;
    for ch in spec.chars() {
        match ch {
            '"' => quoted = !quoted,
            ',' | ';' | ' ' if !quoted => {
                if !token.is_empty() {
                    patterns.push(Pattern::parse(&token));
                    token.clear();
                }
            }
            _ => token.push(ch),
        }
    }
    if !token.is_empty() {
        patterns.push(Pattern::parse(&token));
    }
    patterns
}

impl Pattern {
    fn parse(raw: &str) -> Self {
        match raw.to_ascii_lowercase().as_str() {
            "%pathext%" if cfg!(unix) => return Self::Glob("*.sh".into()),
            "<dir>" => return Self::Dir,
            _ => {}
        }
        let raw = if raw == "*.*" { "*" } else { raw };
        Self::Glob(collapse_stars(raw))
    }

    fn matches(&self, name: &str, is_dir: bool) -> bool {
        match self {
            Self::Dir => is_dir,
            Self::Glob(pattern) => cmp_name_folded(pattern, name),
        }
    }
}

fn collapse_stars(mask: &str) -> String {
    let mut out = String::new();
    let mut prev_star = false;
    for ch in mask.chars() {
        if ch == '*' {
            if prev_star {
                continue;
            }
            prev_star = true;
        } else {
            prev_star = false;
        }
        out.push(ch);
    }
    out
}

pub fn is_archive_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with(".zip")
        || n.ends_with(".tar")
        || n.ends_with(".tar.gz")
        || n.ends_with(".tgz")
        || n.ends_with(".tar.bz2")
        || n.ends_with(".rar")
        || n.ends_with(".7z")
        || n.ends_with(".gz")
}

pub fn is_exec_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with(".exe")
        || n.ends_with(".bat")
        || n.ends_with(".cmd")
        || n.ends_with(".com")
        || n.ends_with(".sh")
}

fn cmp_name_folded(pattern: &str, name: &str) -> bool {
    if names_case_sensitive() {
        cmp_name(pattern, name)
    } else {
        cmp_name(&pattern.to_ascii_lowercase(), &name.to_ascii_lowercase())
    }
}

/// Far `CmpName` with legacy mode on. A trailing `.*` matches a finished name,
/// and a trailing `.` matches a name that never contained a dot.
fn cmp_name(pattern: &str, name: &str) -> bool {
    if pattern == "*" || pattern == "*.*" {
        return true;
    }
    if pattern.is_empty() || name.is_empty() {
        return pattern.is_empty() && name.is_empty();
    }
    let pat: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = name.chars().collect();
    let mut pi = 0usize;
    let mut si = 0usize;
    let mut star_pi: Option<usize> = None;
    let mut star_si = 0usize;
    let mut has_dot = false;
    loop {
        if si < text.len() && text[si] == '.' {
            has_dot = true;
        }
        if pi >= pat.len() {
            if si == text.len() {
                return true;
            }
            if !backtrack(&mut pi, &mut si, &mut star_si, star_pi, text.len()) {
                return false;
            }
            continue;
        }
        let pc = pat[pi];
        if pc == '*' {
            pi += 1;
            star_pi = Some(pi);
            star_si = si;
            continue;
        }
        if pc == '?' {
            if si == text.len() {
                return false;
            }
            pi += 1;
            si += 1;
            continue;
        }
        if pc == '[' {
            if let Some(set_end) = pat[pi + 1..].iter().position(|c| *c == ']') {
                let set_start = pi + 1;
                let set_end = set_start + set_end;
                if set_end == set_start {
                    pi = set_end + 1;
                    continue;
                }
                if si == text.len() {
                    return false;
                }
                if char_in_set(&pat, set_start, set_end, text[si]) {
                    pi = set_end + 1;
                    si += 1;
                    continue;
                }
                if !backtrack(&mut pi, &mut si, &mut star_si, star_pi, text.len()) {
                    return false;
                }
                continue;
            }
        }
        if si < text.len() && pc == text[si] {
            pi += 1;
            si += 1;
            continue;
        }
        if si == text.len() {
            let rest: String = pat[pi..].iter().collect();
            if rest == ".*" || (!has_dot && rest == ".") {
                return true;
            }
        }
        if !backtrack(&mut pi, &mut si, &mut star_si, star_pi, text.len()) {
            return false;
        }
    }
}

fn backtrack(
    pi: &mut usize,
    si: &mut usize,
    star_si: &mut usize,
    star_pi: Option<usize>,
    len: usize,
) -> bool {
    let Some(star) = star_pi else {
        return false;
    };
    if *star_si >= len {
        return false;
    }
    *star_si += 1;
    *si = *star_si;
    *pi = star;
    true
}

fn char_in_set(pat: &[char], start: usize, end: usize, ch: char) -> bool {
    let mut i = start;
    while i < end {
        if i + 2 < end && pat[i + 1] == '-' {
            if ch >= pat[i] && ch <= pat[i + 2] {
                return true;
            }
            i += 3;
            continue;
        }
        if ch == pat[i] {
            return true;
        }
        i += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_and_lists() {
        let m = Mask::new("*.txt,*.md");
        assert!(m.matches("a.txt", false));
        assert!(m.matches("b.MD", false) || names_case_sensitive());
        assert!(!m.matches("a.rs", false));
    }

    #[test]
    fn exclude() {
        let m = Mask::new("*|*.bak");
        assert!(m.matches("a.txt", false));
        assert!(!m.matches("a.bak", false));
    }

    #[test]
    fn quoted_tokens_keep_separators_and_pipe_literal() {
        let m = Mask::new("\"a b.txt\",\"a,b.txt\";\"a;b.txt\";\"a|b.txt\"");
        for name in ["a b.txt", "a,b.txt", "a;b.txt", "a|b.txt"] {
            assert!(m.matches(name, false), "{name}");
        }
        assert!(!m.matches("a.txt", false));
    }

    #[test]
    fn groups() {
        let m = Mask::new("<arc>");
        assert!(m.matches("x.zip", false));
        assert!(!m.matches("x.txt", false));
    }

    #[test]
    fn profile_groups_expand_as_far_text_and_bound_recursive_growth() {
        let mut rows: Vec<(String, String)> = [
            ("letters", "a,b"),
            ("again", "<letters>"),
            ("cycle", "<cycle>,c"),
            ("left", "<right>,d"),
            ("right", "<left>,e"),
            ("dir", "*.directory"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
        for i in 0..24 {
            rows.push((format!("x{i}"), format!("<x{}>,<x{}>", i + 1, i + 1)));
        }
        let groups = MaskGroups::from_rows(rows);
        let mut mask = FileMasks::new();
        assert!(mask.set_with_groups(
            "<letters>,<again>,<letters>,<cycle>,<left>,<unknown>|b",
            &groups
        ));
        for name in ["a", "c", "d", "e"] {
            assert!(mask.compare(name), "{name}");
        }
        assert!(!mask.compare("b"));
        assert!(!mask.compare("<unknown>"));
        assert!(mask.set_with_groups("<dir>", &groups));
        assert!(!mask.matches("folder", true));
        assert!(mask.compare("name.directory"));
        assert!(!mask.set_with_groups("<arc>", &groups));
        assert!(!mask.set_with_groups("<x0>", &groups));
        assert!(!mask.compare("a"));
        assert!(mask.set_with_groups("<dir>", &MaskGroups::default()));
        assert!(mask.matches("folder", true));
    }

    fn must_set(spec: &str) -> FileMasks {
        let mut masks = FileMasks::new();
        assert!(masks.set(spec), "{spec}");
        masks
    }

    #[test]
    fn star_dot_star_matches_names_without_a_dot() {
        let masks = must_set("*.*");
        assert!(masks.compare("Makefile"));
        assert!(masks.compare("a.txt"));
        let any = must_set("*");
        assert!(any.compare("Makefile"));
    }

    #[test]
    fn star_dot_matches_only_names_without_an_extension() {
        let masks = must_set("*.");
        assert!(masks.compare("Makefile"));
        assert!(masks.compare("file"));
        assert!(!masks.compare("a.txt"));
    }

    #[test]
    fn file_dot_star_matches_far_cases() {
        let masks = must_set("file.*");
        assert!(masks.compare("file"));
        assert!(masks.compare("file.."));
        assert!(masks.compare("file.bin"));
        assert!(masks.compare("file..bin"));
        let excluded = must_set("file.*|*b*");
        assert!(!excluded.compare("file.bin"));
        assert!(excluded.compare("file"));
    }

    #[test]
    fn lists_split_on_comma_semicolon_and_space() {
        let masks = must_set("*.txt,*.md;*.rs *.toml");
        assert!(masks.compare("a.txt"));
        assert!(masks.compare("a.md"));
        assert!(masks.compare("a.rs"));
        assert!(masks.compare("a.toml"));
        assert!(!masks.compare("a.c"));
    }

    #[test]
    fn pipe_excludes() {
        let masks = must_set("*|*.bak");
        assert!(masks.compare("a.txt"));
        assert!(!masks.compare("a.bak"));
    }

    #[test]
    fn builtin_groups() {
        let arc = must_set("<arc>");
        assert!(arc.compare("x.zip"));
        assert!(!arc.compare("x.txt"));
        let exec = must_set("<exec>");
        assert!(exec.compare("run.sh"));
        assert!(!exec.compare("run.txt"));
        let mut dirs = FileMasks::new();
        assert!(dirs.set("<dir>"));
        assert!(dirs.matches("folder", true));
        assert!(!dirs.matches("folder", false));
    }

    #[test]
    fn whitespace_mask_is_rejected() {
        let mut masks = FileMasks::new();
        assert!(!masks.set("   "));
        assert!(!masks.compare("a.txt"));
        assert!(!masks.set(""));
        assert!(!masks.compare("Makefile"));
    }

    #[test]
    fn case_follows_the_platform() {
        let masks = must_set("*.md");
        assert!(masks.compare("b.md"));
        if names_case_sensitive() {
            assert!(!masks.compare("b.MD"));
        } else {
            assert!(masks.compare("b.MD"));
        }
    }
}
