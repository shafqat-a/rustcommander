//! Editor searches use character offsets, including when UTF-8 matches follow wide characters.
use super::{byte_index, Editor};

#[derive(Clone, Debug, Default)]
pub(crate) struct SearchOptions {
    pub case_sensitive: bool,
    pub whole_words: bool,
    pub select_found: bool,
    pub cursor_at_end: bool,
    pub regex: bool,
    pub preserve_style: bool,
    pub error: Option<String>,
    pending: std::collections::VecDeque<Hit>,
    last: Option<(usize, usize, usize)>,
}

fn positions(line: &str, needle: &[char], options: &SearchOptions) -> Vec<usize> {
    if needle.is_empty() {
        return Vec::new();
    }
    let chars = line.chars().collect::<Vec<_>>();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    chars
        .windows(needle.len())
        .enumerate()
        .filter_map(|(i, window)| {
            let equal = window.iter().zip(needle).all(|(&a, &b)| {
                if options.case_sensitive {
                    a == b
                } else {
                    a.to_lowercase().eq(b.to_lowercase())
                }
            });
            let boundaries = !options.whole_words
                || (i.checked_sub(1).is_none_or(|p| !word(chars[p]))
                    && chars.get(i + needle.len()).is_none_or(|c| !word(*c)));
            (equal && boundaries).then_some(i)
        })
        .collect()
}
#[derive(Clone, Debug)]
struct Hit {
    row: usize,
    start: usize,
    end: usize,
    replacement: String,
}

enum Pattern {
    Literal(Vec<char>),
    Regex(fancy_regex::Regex),
    Style(fancy_regex::Regex),
}

impl Pattern {
    fn compile(ed: &Editor, replacing: bool) -> Result<Self, String> {
        let opts = &ed.search_options;
        if opts.regex {
            crate::search_regex::compile(&ed.search, opts.case_sensitive).map(Self::Regex)
        } else if replacing && opts.preserve_style {
            super::style::pattern(&ed.search, opts.case_sensitive).map(Self::Style)
        } else {
            Ok(Self::Literal(ed.search.chars().collect()))
        }
    }

    fn hits(&self, ed: &Editor, row: usize, replacing: bool) -> Result<Vec<Hit>, String> {
        let line = &ed.lines[row];
        let re = match self {
            Self::Literal(needle) => {
                return Ok(positions(line, needle, &ed.search_options)
                    .into_iter()
                    .map(|start| Hit {
                        row,
                        start,
                        end: start + needle.len(),
                        replacement: if replacing {
                            ed.replace.clone()
                        } else {
                            String::new()
                        },
                    })
                    .collect())
            }
            Self::Regex(re) | Self::Style(re) => re,
        };
        let mut hits = Vec::new();
        let (mut byte, mut col) = (0, 0);
        let word = |c: char| c.is_alphanumeric() || c == '_';
        for captures in re.captures_iter(line) {
            let captures = captures.map_err(|e| e.to_string())?;
            let m = captures.get(0).unwrap();
            if ed.search_options.whole_words
                && (line[..m.start()].chars().next_back().is_some_and(word)
                    || line[m.end()..].chars().next().is_some_and(word))
            {
                continue;
            }
            let start = col + line[byte..m.start()].chars().count();
            let end = start + m.as_str().chars().count();
            let replacement = match self {
                Self::Style(_) => {
                    match super::style::replacement(line, m.range(), &ed.search, &ed.replace) {
                        Some(text) => text,
                        None => continue,
                    }
                }
                Self::Regex(re) if replacing => {
                    crate::search_regex::expand(re, &captures, &ed.replace)?
                }
                _ => String::new(),
            };
            hits.push(Hit {
                row,
                start,
                end,
                replacement,
            });
            (byte, col) = (m.end(), end);
        }
        Ok(hits)
    }
}
impl Editor {
    pub fn search_next(&mut self) -> bool {
        self.find_direction(false, true)
    }
    pub(crate) fn find_direction(&mut self, backward: bool, repeat: bool) -> bool {
        self.search_options.error = None;
        if self.search.is_empty() {
            return false;
        }
        let pattern = match Pattern::compile(self, false) {
            Ok(p) => p,
            Err(e) => {
                self.search_options.error = Some(e);
                return false;
            }
        };
        let mut current = (self.row, self.col);
        if repeat
            && self.search_options.last.is_some_and(|(r, s, e)| {
                r == self.row
                    && self.col
                        == if self.search_options.cursor_at_end {
                            e
                        } else {
                            s
                        }
            })
        {
            let (r, s, _) = self.search_options.last.unwrap();
            current = (r, s);
        }
        let len = self.lines.len();
        for delta in 0..=len {
            let row = if backward {
                (current.0 + len - delta) % len
            } else {
                (current.0 + delta) % len
            };
            let p = match pattern.hits(self, row, false) {
                Ok(p) => p,
                Err(e) => {
                    self.search_options.error = Some(e);
                    return false;
                }
            };
            let mut matches = p.into_iter().filter(|hit| {
                let at = hit.start;
                if delta == 0 {
                    if backward {
                        at < current.1 || (!repeat && at == current.1)
                    } else {
                        at > current.1 || (!repeat && at == current.1)
                    }
                } else {
                    true
                }
            });
            if let Some(hit) = if backward {
                matches.next_back()
            } else {
                matches.next()
            } {
                let (start, end) = (hit.start, hit.end);
                self.row = row;
                self.col = if self.search_options.cursor_at_end {
                    end
                } else {
                    start
                };
                self.search_options.last = Some((row, start, end));
                self.highlight_match(row, start, end);
                return true;
            }
        }
        false
    }
    pub(crate) fn prepare_replacement(&mut self) -> bool {
        self.search_options.pending.clear();
        self.search_options.error = None;
        if self.search.is_empty() {
            return false;
        }
        let pattern = match Pattern::compile(self, true) {
            Ok(p) => p,
            Err(e) => {
                self.search_options.error = Some(e);
                return false;
            }
        };
        let mut matches = Vec::new();
        for row in 0..self.lines.len() {
            let mut next = 0;
            let hits = match pattern.hits(self, row, true) {
                Ok(p) => p,
                Err(e) => {
                    self.search_options.error = Some(e);
                    return false;
                }
            };
            for hit in hits {
                if hit.start >= next {
                    next = hit.end;
                    matches.push(hit);
                }
            }
        }
        let pivot = matches.partition_point(|p| (p.row, p.start) < (self.row, self.col));
        matches.rotate_left(pivot);
        self.search_options.pending = matches.into();
        self.position_replacement()
    }
    pub(crate) fn replacement_preview(&self) -> Option<(&str, &str)> {
        let hit = self.search_options.pending.front()?;
        let line = &self.lines[hit.row];
        Some((
            &line[byte_index(line, hit.start)..byte_index(line, hit.end)],
            &hit.replacement,
        ))
    }
    fn position_replacement(&mut self) -> bool {
        let Some(hit) = self.search_options.pending.front() else {
            return false;
        };
        self.row = hit.row;
        self.col = hit.start;
        true
    }
    pub(crate) fn answer_replacement(&mut self, button: usize) -> bool {
        let Some(hit) = self.search_options.pending.pop_front() else {
            return false;
        };
        let (row, col, length) = (hit.row, hit.start, hit.end - hit.start);
        let new_len = hit.replacement.chars().count();
        match button {
            0 | 1 => {
                let mut hits = vec![hit];
                if button == 1 {
                    hits.extend(self.search_options.pending.drain(..));
                }
                hits.sort_unstable_by_key(|h| (h.row, h.start));
                let range = hits[0].row..hits.last().unwrap().row + 1;
                self.change_rows(range, |ed| {
                    for hit in hits.into_iter().rev() {
                        let line = &mut ed.lines[hit.row];
                        line.replace_range(
                            byte_index(line, hit.start)..byte_index(line, hit.end),
                            &hit.replacement,
                        );
                    }
                    ed.col = col + new_len;
                    ed.clamp_col();
                    ed.highlight_match(ed.row, ed.col, ed.col);
                });
                let delta = new_len as isize - length as isize;
                for h in &mut self.search_options.pending {
                    if h.row == row && h.start > col {
                        h.start = h.start.saturating_add_signed(delta);
                        h.end = h.end.saturating_add_signed(delta);
                    }
                }
            }
            2 => {}
            _ => {
                self.search_options.pending.clear();
                return false;
            }
        }
        self.position_replacement()
    }
    pub fn replace_one(&mut self) -> bool {
        if !self.prepare_replacement() {
            return false;
        }
        self.answer_replacement(0);
        self.search_options.pending.clear();
        true
    }
    pub(crate) fn replace_all(&mut self) -> usize {
        self.prepare_replacement();
        let count = self.search_options.pending.len();
        self.answer_replacement(1);
        count
    }
}
