//! Line-oriented regular expressions shared by viewer and editor search.
use fancy_regex::{Regex, RegexBuilder};

pub(crate) fn compile(text: &str, case_sensitive: bool) -> Result<Regex, String> {
    let (pattern, options) = if let Some(rest) = text.strip_prefix('/') {
        rest.rsplit_once('/')
            .ok_or("Missing closing / in regular expression")?
    } else {
        (text, "")
    };
    if !options.chars().all(|c| matches!(c, 'i' | 'm' | 's' | 'x')) {
        return Err("Unknown regular expression option".into());
    }
    RegexBuilder::new(&translate(pattern)?)
        .case_insensitive(!case_sensitive || options.contains('i'))
        .multi_line(options.contains('m'))
        .dot_matches_new_line(options.contains('s'))
        .ignore_whitespace(options.contains('x'))
        .build()
        .map_err(|e| e.to_string())
}

fn group_name(name: &str) -> String {
    use std::fmt::Write;
    let mut result = String::from("far");
    for b in name.bytes() {
        write!(result, "{b:02x}").unwrap();
    }
    result
}

fn translate(pattern: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = pattern.chars();
    let mut class = false;
    while let Some(c) = chars.next() {
        if !class && c == '(' && chars.as_str().starts_with("?{") {
            let (name, rest) = chars.as_str()[2..]
                .split_once('}')
                .ok_or("Missing } in capture name")?;
            if name.is_empty()
                || !name
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c.is_whitespace())
            {
                return Err("Invalid capture name".into());
            }
            out.push_str("(?P<");
            out.push_str(&group_name(name));
            out.push('>');
            chars = rest.chars();
        } else if c == '\\' {
            // The Far slash delimiter is literal within a pattern when escaped.
            match chars.next() {
                Some('/') => out.push('/'),
                Some(next) => {
                    out.push(c);
                    out.push(next);
                }
                None => out.push(c),
            }
        } else {
            match c {
                '[' => class = true,
                ']' => class = false,
                _ => {}
            }
            out.push(c);
        }
    }
    Ok(out)
}

pub(crate) fn expand(
    regex: &Regex,
    captures: &fancy_regex::Captures<'_>,
    mut template: &str,
) -> Result<String, String> {
    let mut result = String::new();
    while let Some((prefix, rest)) = template.split_once('$') {
        result.push_str(prefix);
        template = rest;
        if let Some(after) = rest.strip_prefix('$') {
            result.push('$');
            template = after;
            continue;
        }
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let reference = if digits != 0 {
            template = &rest[digits..];
            &rest[..digits]
        } else if let Some((name, after)) = rest
            .strip_prefix('{')
            .or_else(|| rest.strip_prefix("+{"))
            .and_then(|s| s.split_once('}'))
        {
            template = after;
            name
        } else {
            result.push('$');
            continue;
        };
        let group = if !reference.is_empty() && reference.bytes().all(|c| c.is_ascii_digit()) {
            reference
                .parse::<usize>()
                .ok()
                .filter(|n| *n < captures.len())
                .ok_or_else(|| format!("Invalid group number: {reference}"))?
        } else {
            let encoded = group_name(reference);
            regex
                .capture_names()
                .position(|n| n == Some(&encoded) || n == Some(reference))
                .ok_or_else(|| format!("Invalid group name: {reference}"))?
        };
        if let Some(m) = captures.get(group) {
            result.push_str(m.as_str());
        }
    }
    result.push_str(template);
    Ok(result)
}
