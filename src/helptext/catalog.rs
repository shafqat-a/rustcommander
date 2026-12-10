use std::{collections::HashMap, sync::OnceLock};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

#[derive(Clone, Copy, Debug, Default)]
pub(super) enum LineLayout {
    #[default]
    Text,
    Rule(char),
    Center,
    WrapIndent,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Segment {
    pub text: String,
    pub link: Option<usize>,
    pub highlight: bool,
    pub(super) layout: LineLayout,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Page {
    pub title: String,
    pub links: Vec<String>,
    pub macro_areas: Vec<(usize, String)>,
    pub(super) lines: Vec<Vec<Segment>>,
}

impl Page {
    pub fn add_link(&mut self, label: &str, target: &str) {
        let link = Some(self.links.len());
        self.links.push(target.into());
        self.lines.push(vec![Segment {
            text: label.into(),
            link,
            highlight: false,
            layout: LineLayout::Text,
        }]);
    }
    pub fn add_line(&mut self, source: &str) {
        let mut line = Vec::new();
        let mut text = String::new();
        let mut highlight = false;
        let mut s = source;
        if s.starts_with('^') && !s.starts_with("^<wrap>") {
            line.push(Segment {
                layout: LineLayout::Center,
                ..Default::default()
            });
            s = &s[1..];
        }
        let flush = |line: &mut Vec<Segment>, text: &mut String, highlight| {
            if !text.is_empty() {
                line.push(Segment {
                    text: std::mem::take(text),
                    link: None,
                    highlight,
                    layout: LineLayout::Text,
                });
            }
        };
        while !s.is_empty() {
            let ch = s.chars().next().unwrap();
            s = &s[ch.len_utf8()..];
            if matches!(ch, '~' | '#' | '@') && s.starts_with(ch) {
                text.push(ch);
                s = &s[ch.len_utf8()..];
                continue;
            }
            if ch == '^' && s.starts_with("<wrap>") {
                flush(&mut line, &mut text, highlight);
                line.push(Segment {
                    layout: LineLayout::WrapIndent,
                    ..Default::default()
                });
                s = &s[6..];
                continue;
            }
            if ch == '#' {
                flush(&mut line, &mut text, highlight);
                highlight = !highlight;
                continue;
            }
            if ch == '~' {
                if let Some((label, rest)) = s.split_once("~@") {
                    if let Some((target, tail)) = rest.split_once('@') {
                        flush(&mut line, &mut text, highlight);
                        let link = Some(self.links.len());
                        self.links.push(target.into());
                        line.push(Segment {
                            text: label.replace("~~", "~").replace("##", "#"),
                            link,
                            highlight,
                            layout: LineLayout::Text,
                        });
                        s = tail;
                        continue;
                    }
                }
            }
            text.push(ch);
        }
        flush(&mut line, &mut text, highlight);
        self.lines.push(line);
    }
    pub fn contains(&self, needle: &str) -> bool {
        self.title.to_lowercase().contains(needle)
            || self.lines.iter().any(|r| {
                r.iter()
                    .map(|s| s.text.as_str())
                    .collect::<String>()
                    .to_lowercase()
                    .contains(needle)
            })
    }
    pub fn wrap(&self, width: usize) -> Vec<Vec<Segment>> {
        let mut rows = Vec::new();
        for line in &self.lines {
            if let Some(LineLayout::Rule(symbol)) = line.first().map(|segment| segment.layout) {
                let count = width / symbol.width().unwrap_or(1).max(1);
                rows.push(vec![Segment {
                    text: symbol.to_string().repeat(count),
                    ..Default::default()
                }]);
                continue;
            }
            let first = rows.len();
            let mut row = Vec::new();
            let mut col = 0;
            let mut indent = 0;
            let new_row = |row: &mut Vec<Segment>, rows: &mut Vec<Vec<Segment>>, indent| {
                rows.push(std::mem::take(row));
                if indent > 0 {
                    row.push(Segment {
                        text: " ".repeat(indent),
                        ..Default::default()
                    });
                }
                indent
            };
            for part in line {
                if matches!(part.layout, LineLayout::WrapIndent) {
                    indent = col.min(width.saturating_sub(2));
                    continue;
                }
                for word in part.text.split_inclusive(char::is_whitespace) {
                    let len = word.trim_end().width();
                    if len > 0 && col > indent && col + len > width {
                        col = new_row(&mut row, &mut rows, indent);
                    }
                    let mut text = String::new();
                    for c in word.chars() {
                        let w = c.width().unwrap_or(0);
                        if col + w > width {
                            if !text.is_empty() {
                                row.push(Segment {
                                    text: std::mem::take(&mut text),
                                    highlight: part.highlight,
                                    link: part.link,
                                    layout: LineLayout::Text,
                                });
                            }
                            if c.is_whitespace() {
                                continue;
                            }
                            if col > indent {
                                col = new_row(&mut row, &mut rows, indent);
                            }
                        }
                        text.push(c);
                        col += w;
                    }
                    if !text.is_empty() {
                        row.push(Segment {
                            text,
                            highlight: part.highlight,
                            link: part.link,
                            layout: LineLayout::Text,
                        });
                    }
                }
            }
            rows.push(row);
            if line
                .first()
                .is_some_and(|s| matches!(s.layout, LineLayout::Center))
            {
                for row in &mut rows[first..] {
                    let used: usize = row.iter().map(|s| s.text.width()).sum();
                    let margin = width.saturating_sub(used) / 2;
                    if margin > 0 {
                        row.insert(
                            0,
                            Segment {
                                text: " ".repeat(margin),
                                ..Default::default()
                            },
                        );
                    }
                }
            }
        }
        rows
    }
}
#[derive(Debug, Default)]
pub(super) struct Catalog {
    pub pages: HashMap<String, Page>,
    names: HashMap<String, String>,
}
impl Catalog {
    pub(super) fn parse(input: &str) -> Self {
        let mut cat = Self::default();
        let mut current = String::new();
        let mut paragraph = String::new();
        let mut formatted = true;
        for line in input.lines().map(str::trim_end) {
            let centered = line.starts_with('^') && !line.starts_with("^<wrap>");
            let directive =
                centered || line.starts_with(['@', '$']) || line.starts_with("<!Macro:");
            if !paragraph.is_empty()
                && (directive || line.is_empty() || line.starts_with(char::is_whitespace))
            {
                if let Some(page) = cat.pages.get_mut(&current) {
                    page.add_line(&paragraph);
                }
                paragraph.clear();
            }
            if let Some(id) = line.strip_prefix('@') {
                if id == "-" || id == "+" {
                    formatted = id == "+";
                    continue;
                }
                if let Some(symbol) = id.strip_prefix('=') {
                    if let Some(page) = cat.pages.get_mut(&current) {
                        page.lines.push(vec![Segment {
                            layout: LineLayout::Rule(symbol.chars().next().unwrap_or('─')),
                            ..Default::default()
                        }]);
                    }
                    continue;
                }
                if !id.is_empty()
                    && id
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '='))
                {
                    if let Some((from, to)) = id.split_once('=') {
                        cat.names.insert(from.to_lowercase(), to.into());
                        continue;
                    }
                    formatted = true;
                    current = id.into();
                    cat.names.insert(id.to_lowercase(), id.into());
                    cat.pages.entry(current.clone()).or_default();
                    continue;
                }
            }
            let Some(page) = cat.pages.get_mut(&current) else {
                continue;
            };
            if let Some(title) = line.strip_prefix('$') {
                let text = title.trim_start_matches(['^', ' ']).trim_matches('#');
                if page.title.is_empty() {
                    page.title = text.into();
                } else {
                    page.add_line(text);
                }
            } else if let Some(area) = line
                .strip_prefix("<!Macro:")
                .and_then(|s| s.strip_suffix("!>"))
            {
                page.macro_areas.push((page.lines.len(), area.to_owned()));
            } else if formatted && !centered && !line.is_empty() {
                if !paragraph.is_empty() {
                    paragraph.push(' ');
                }
                paragraph.push_str(line);
            } else {
                page.add_line(line);
            }
        }
        if !paragraph.is_empty() {
            if let Some(page) = cat.pages.get_mut(&current) {
                page.add_line(&paragraph);
            }
        }
        cat
    }
    pub fn resolve(&self, id: &str) -> Option<&str> {
        let name = self.names.get(&id.to_lowercase())?;
        self.pages.get_key_value(name).map(|(k, _)| k.as_str())
    }
}
pub(super) fn language(name: &str) -> &'static Catalog {
    macro_rules! book {
        ($code:literal) => {{
            static BOOK: OnceLock<Catalog> = OnceLock::new();
            BOOK.get_or_init(|| {
                Catalog::parse(include_str!(concat!(
                    env!("OUT_DIR"),
                    "/Far",
                    $code,
                    ".hlf"
                )))
            })
        }};
    }
    match name {
        "Czech" => book!("Cze"),
        "German" => book!("Ger"),
        "Hungarian" => book!("Hun"),
        "Polish" => book!("Pol"),
        "Russian" => book!("Rus"),
        "Slovak" => book!("Sky"),
        "Ukrainian" => book!("Ukr"),
        _ => book!("Eng"),
    }
}

#[cfg(test)]
mod tests {
    use super::Catalog;
    #[test]
    fn hanging_indents_and_centered_text_follow_the_current_page_width() {
        let book = Catalog::parse(".Options CtrlStartPosChar=^<wrap>\n@Contents\n$ #Help#\n - ^<wrap>one two three\n^#Key#\n@=*");
        let rows = book.pages["Contents"].wrap(11);
        let text: Vec<String> = rows
            .iter()
            .map(|row| row.iter().map(|s| s.text.as_str()).collect())
            .collect();
        assert_eq!(text, [" - one two ", "   three", "    Key", "***********"]);
    }
    #[test]
    fn formatted_continuations_share_a_paragraph_and_verbatim_rows_keep_their_breaks() {
        let book = Catalog::parse("@Contents\n$ #Help#\n First paragraph\ncontinues ~here~@Contents@.\n Next one\n@-\nfirst example\nsecond example\n@+\n More text\ncontinues.\n");
        let page = &book.pages["Contents"];
        let rows: Vec<String> = page
            .wrap(80)
            .iter()
            .map(|row| row.iter().map(|s| s.text.as_str()).collect())
            .collect();
        assert_eq!(
            rows,
            [
                " First paragraph continues here.",
                " Next one",
                "first example",
                "second example",
                " More text continues."
            ]
        );
        assert_eq!(page.links, ["Contents"]);
    }
}
