//! English column of `old/far/farlang.templ.m4`.
//!
//! `include_str!` embeds the template, so the binary does not read `old/` at
//! runtime. Russian is quoted-string index 0. English is index 1. Thirteen
//! language strings follow each id. An `upd:` prefix still counts.

use std::collections::HashMap;
use std::sync::OnceLock;

const TEMPLATE: &str = include_str!("../old/far/farlang.templ.m4");
const LANGUAGES: usize = 13;
const ENGLISH: usize = 1;

/// English text for a Far language id. An unknown id is returned unchanged.
pub fn msg(id: &str) -> String {
    table().get(id).cloned().unwrap_or_else(|| id.to_string())
}

fn table() -> &'static HashMap<&'static str, String> {
    static TABLE: OnceLock<HashMap<&'static str, String>> = OnceLock::new();
    TABLE.get_or_init(parse_english)
}

fn parse_english() -> HashMap<&'static str, String> {
    let mut table = HashMap::new();
    let mut id: Option<&str> = None;
    let mut index = 0usize;
    let mut english: Option<String> = None;

    for line in TEMPLATE.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') || is_directive(line) {
            continue;
        }
        if is_id(line) {
            id = Some(line);
            index = 0;
            english = None;
            continue;
        }
        if id.is_none() {
            continue;
        }
        let Some(text) = language_string(line) else {
            continue;
        };
        if index == ENGLISH {
            english = Some(text);
        }
        index += 1;
        if index == LANGUAGES {
            if let (Some(name), Some(text)) = (id, english.take()) {
                table.insert(name, text);
            }
            id = None;
            index = 0;
        }
    }
    table
}

fn is_directive(line: &str) -> bool {
    const PREFIXES: &[&str] = &["l:", "ls:", "lse:", "le:", "h:", "he:", "m4_", "enum"];
    if PREFIXES.iter().any(|prefix| line.starts_with(prefix)) {
        return true;
    }
    // `FarEng.lng` and the other language-file headers. The description
    // quote on that line is not one of the 13 language strings.
    line.split_whitespace()
        .next()
        .is_some_and(|token| token.ends_with(".lng"))
}

fn is_id(line: &str) -> bool {
    let mut chars = line.chars();
    if chars.next() != Some('M') {
        return false;
    }
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub(crate) fn language_string(line: &str) -> Option<String> {
    let line = line.strip_prefix("upd:").unwrap_or(line).trim();
    let inner = line.strip_prefix('"')?.strip_suffix('"')?;
    Some(decode(inner))
}

fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{decode, msg};

    #[test]
    fn english_yes_no_and_unknown_id() {
        assert_eq!(msg("MYes"), "Yes");
        assert_eq!(msg("MNo"), "No");
        assert_eq!(msg("NoSuchLangId"), "NoSuchLangId");
    }

    #[test]
    fn upd_prefix_does_not_shift_english() {
        // Russian is `upd:"boolean"`. Dropping that line makes English "logiczny".
        assert_eq!(msg("MConfigEditorBoolean"), "boolean");
    }

    #[test]
    fn escapes_and_empty_strings() {
        assert_eq!(msg("MConfigShowDotsInRoot"), "Show \"&..\" in root folders");
        assert_eq!(msg("MViewConfigVisible0x00"), "Visible '\\&0'");
        assert_eq!(msg("MKeyAlt"), "");
        assert_eq!(
            msg("MNewFileName"),
            "New_File_{0:04}-{1:02}-{2:02}_{3:02}.{4:02}.{5:02}.{6:03}.txt"
        );
    }

    #[test]
    fn decode_known_escapes_and_leaves_other_text() {
        assert_eq!(decode("a\\\\b\\\"c\\n\\t\\r"), "a\\b\"c\n\t\r");
        assert_eq!(decode("\\D\\B"), "\\D\\B");
        assert_eq!(decode("\\"), "\\");
    }
}
