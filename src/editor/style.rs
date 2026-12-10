//! Far identifier styles use lower-to-upper transitions or a common _, - or . separator.
use fancy_regex::{Regex, RegexBuilder};

fn tokens(s: &str) -> (Vec<&str>, &str) {
    let mut words = Vec::new();
    let mut start = 0;
    let mut previous = None;
    let mut separator = None;
    for (i, c) in s.char_indices() {
        let explicit = matches!(c, '_' | '-' | '.')
            && !previous.is_some_and(|c| matches!(c, '_' | '-' | '.'))
            && i > start
            && i + 1 < s.len()
            && !s[i + 1..].starts_with(['_', '-', '.']);
        if explicit || (previous.is_some_and(char::is_lowercase) && c.is_uppercase()) {
            let sep = if explicit { &s[i..i + 1] } else { "" };
            if separator.is_some_and(|old| old != sep) {
                return (vec![s], "");
            }
            separator = Some(sep);
            words.push(&s[start..i]);
            start = i + sep.len();
        }
        previous = Some(c);
    }
    words.push(&s[start..]);
    (words, separator.unwrap_or(""))
}

pub(super) fn pattern(find: &str, case_sensitive: bool) -> Result<Regex, String> {
    let (words, _) = tokens(find);
    let join = r"(?:[_.-]|(?-i:(?<=\p{Ll})(?=\p{Lu})))";
    let pattern = words
        .iter()
        .map(|w| fancy_regex::escape(w))
        .collect::<Vec<_>>()
        .join(join);
    let pattern = format!("(?:{pattern}|{})", fancy_regex::escape(find));
    RegexBuilder::new(&pattern)
        .case_insensitive(!case_sensitive)
        .build()
        .map_err(|e| e.to_string())
}

const UPPER: u8 = 1;
const LOWER: u8 = 2;
const TITLE: u8 = 4;

fn case_mask(source: &str) -> u8 {
    let mut mask = 0;
    if source.chars().all(char::is_uppercase) {
        mask |= UPPER;
    }
    if source.chars().all(char::is_lowercase) {
        mask |= LOWER;
    }
    let mut chars = source.chars();
    if chars.next().is_some_and(char::is_uppercase) && chars.all(char::is_lowercase) {
        mask |= TITLE;
    }
    mask
}

fn apply_case(word: &str, mask: u8) -> String {
    if mask & TITLE != 0 {
        let mut chars = word.chars();
        return chars
            .next()
            .map(|c| c.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase())
            .unwrap_or_default();
    }
    if mask & LOWER != 0 {
        return word.to_lowercase();
    }
    if mask & UPPER != 0 {
        return word.to_uppercase();
    }
    word.into()
}

// When a single matched token expands, Far first samples the identifier to its right,
// then its left. Only the adjoining token contributes separator and case information.
fn neighboring_style(line: &str, range: std::ops::Range<usize>) -> Option<(&str, u8)> {
    let identifier = |c: char| c.is_alphanumeric() || matches!(c, '.' | '-' | '_');
    let mut right = line[range.end..].char_indices();
    if let Some((_, mut prev)) = right.next().filter(|(_, c)| identifier(*c)) {
        let length = right
            .find(|&(_, c)| {
                let stop = !c.is_alphanumeric() || (prev.is_lowercase() && c.is_uppercase());
                prev = c;
                stop
            })
            .map_or(line.len(), |(i, _)| range.end + i);
        let (words, sep) = tokens(&line[range.start..length]);
        if words.len() > 1 {
            return Some((sep, case_mask(words.last()?)));
        }
    }
    let mut left = line[..range.start].char_indices().rev();
    if let Some((mut begin, mut next)) = left.next().filter(|(_, c)| identifier(*c)) {
        for (i, c) in left {
            if !c.is_alphanumeric() || (c.is_lowercase() && next.is_uppercase()) {
                break;
            }
            begin = i;
            next = c;
        }
        let (words, sep) = tokens(&line[begin..range.end]);
        if words.len() > 1 {
            return Some((sep, case_mask(words.last()?)));
        }
    }
    None
}

pub(super) fn replacement(
    line: &str,
    range: std::ops::Range<usize>,
    find: &str,
    replacement: &str,
) -> Option<String> {
    let (source, separator) = tokens(&line[range.clone()]);
    let (query, _) = tokens(find);
    if !source
        .iter()
        .map(|s| s.chars().count())
        .eq(query.iter().map(|s| s.chars().count()))
    {
        let found = &line[range];
        if found.to_lowercase() != find.to_lowercase() {
            return None;
        }
        let mut chars = replacement.chars();
        let mut first = chars.next().map(|c| c.to_string()).unwrap_or_default();
        if let Some(model) = found.chars().next() {
            if model.is_uppercase() {
                first = first.to_uppercase();
            }
            if model.is_lowercase() {
                first = first.to_lowercase();
            }
        }
        return Some(first + chars.as_str());
    }
    let (words, original_separator) = tokens(replacement);
    let mask = |words: &[&str]| words.iter().map(|s| case_mask(s)).reduce(|a, b| a & b);
    if source.len() == words.len() {
        let common = mask(&source).unwrap_or(0);
        return Some(
            words
                .iter()
                .zip(source)
                .map(|(word, model)| {
                    apply_case(
                        word,
                        if common != 0 {
                            common
                        } else {
                            case_mask(model)
                        },
                    )
                })
                .collect::<Vec<_>>()
                .join(separator),
        );
    }
    let initial = case_mask(source[0]);
    let (sep, tail) = if let Some(tail) = mask(&source[1..]) {
        (separator, tail)
    } else {
        neighboring_style(line, range).unwrap_or((original_separator, initial))
    };
    Some(
        words
            .iter()
            .enumerate()
            .map(|(i, w)| apply_case(w, if i == 0 { initial } else { tail }))
            .collect::<Vec<_>>()
            .join(sep),
    )
}
