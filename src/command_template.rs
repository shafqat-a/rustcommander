//! Far command substitutions. Scan the template exactly once so punctuation
//! inside a filename is never reprocessed as a Far token.
use crate::platform::command_list::CommandList;
use crate::state::ShellCmd;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) struct PanelNames<'a> {
    pub current: &'a Path,
    pub selected: &'a [PathBuf],
    pub directory: &'a Path,
}

fn list_contents(names: &[PathBuf], modifiers: &str) -> Vec<u8> {
    let mut text = String::new();
    for path in names {
        let name = if modifiers.contains('F') {
            path.as_os_str()
        } else {
            path.file_name().unwrap_or_default()
        };
        let name = name.to_string_lossy();
        if modifiers.contains('Q') {
            text.push('"');
        }
        if modifiers.contains('S') {
            text.push_str(&name.replace('\\', "/"));
        } else {
            text.push_str(&name);
        }
        if modifiers.contains('Q') {
            text.push('"');
        }
        text.push_str(if cfg!(windows) { "\r\n" } else { "\n" });
    }
    if modifiers.chars().rev().find(|c| "AUW".contains(*c)) == Some('W') {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    } else {
        text.into_bytes()
    }
}

#[derive(Default)]
struct ShellWord {
    quote: Option<char>,
}

impl ShellWord {
    fn scan(&mut self, literal: &str) {
        let mut chars = literal.chars().peekable();
        while let Some(ch) = chars.next() {
            match (self.quote, ch) {
                (Some('\''), '\'') | (Some('"'), '"') => self.quote = None,
                (None, '\'' | '"') => self.quote = Some(ch),
                (None, '\\') => {
                    chars.next();
                }
                (Some('"'), '\\') if chars.peek().is_some_and(|c| "\"\\$`\n".contains(*c)) => {
                    chars.next();
                }
                _ => {}
            }
        }
    }

    fn insert(&self, out: &mut String, value: &str, shell: bool) {
        if !shell || !cfg!(unix) {
            out.push_str(value);
            return;
        }
        match self.quote {
            Some('"') => {
                for ch in value.chars() {
                    if "\"\\$`".contains(ch) {
                        out.push('\\');
                    }
                    out.push(ch);
                }
            }
            Some('\'') => out.push_str(&value.replace('\'', "'\\''")),
            _ if !value.is_empty()
                && value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_./:+,-".contains(&b)) =>
            {
                out.push_str(value)
            }
            _ => {
                out.push('\'');
                out.push_str(&value.replace('\'', "'\\''"));
                out.push('\'');
            }
        }
    }
}

pub(crate) fn expand(
    mut template: &str,
    active: &PanelNames<'_>,
    passive: &PanelNames<'_>,
    mut owner: Option<&mut ShellCmd>,
) -> io::Result<String> {
    let mut panel = active;
    let mut word = ShellWord::default();
    let shell = owner.is_some();
    let mut line = String::new();
    while let Some(index) = template.find('!') {
        word.scan(&template[..index]);
        line.push_str(&template[..index]);
        template = &template[index + 1..];
        let file = panel.current;
        if let Some(tail) = template.strip_prefix(".!") {
            word.insert(
                &mut line,
                &file.file_name().unwrap_or_default().to_string_lossy(),
                shell,
            );
            template = tail;
        } else if let Some(tail) = template.strip_prefix('!') {
            line.push('!');
            template = tail;
        } else if let Some(tail) = template.strip_prefix('^') {
            panel = active;
            template = tail;
        } else if let Some(tail) = template.strip_prefix('#') {
            panel = passive;
            template = tail;
        } else if let Some(tail) = template.strip_prefix('`') {
            word.insert(
                &mut line,
                &file.extension().unwrap_or_default().to_string_lossy(),
                shell,
            );
            template = tail;
        } else if let Some(tail) = template.strip_prefix('\\') {
            let mut directory = panel.directory.to_string_lossy().into_owned();
            if !directory.ends_with(std::path::MAIN_SEPARATOR) {
                directory.push(std::path::MAIN_SEPARATOR);
            }
            word.insert(&mut line, &directory, shell);
            template = tail;
        } else if let Some((modifiers, tail)) =
            template.strip_prefix('@').and_then(|s| s.split_once('!'))
        {
            if let Some(cmd) = owner.as_mut() {
                let list = Arc::new(CommandList::write(&list_contents(
                    panel.selected,
                    modifiers,
                ))?);
                word.insert(&mut line, &list.0.to_string_lossy(), shell);
                cmd.lists.push(list);
            } else {
                line.push_str("!@");
                line.push_str(modifiers);
                line.push('!');
            }
            template = tail;
        } else {
            word.insert(
                &mut line,
                &file.file_stem().unwrap_or_default().to_string_lossy(),
                shell,
            );
        }
    }
    line.push_str(template);
    Ok(line)
}

fn keyword<'a>(input: &'a str, word: &str) -> Option<&'a str> {
    let (head, rest) = input.split_at_checked(word.len())?;
    head.eq_ignore_ascii_case(word)
        .then_some(rest)?
        .strip_prefix(' ')
}

fn exists(cwd: &Path, expression: &str) -> bool {
    use crate::platform::{env, fs};
    let path = cwd.join(env::expand_percent(expression));
    if fs::exists(&path) {
        return true;
    }
    let Some(pattern) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if !pattern.contains(['*', '?']) {
        return false;
    }
    let mask = crate::filemasks::Mask::new(pattern);
    fs::read_directory(path.parent().unwrap_or(cwd)).is_ok_and(|entries| {
        entries
            .iter()
            .any(|entry| mask.matches(&entry.name, entry.is_dir))
    })
}

/// Strip a sequence of Far IF [NOT] EXIST / DEFINED guards before shell execution.
pub(crate) fn guarded<'a>(original: &'a str, cwd: &Path) -> Option<&'a str> {
    guarded_by(original, |exist, arg| predicate(cwd, exist, arg))
}

fn predicate(cwd: &Path, exist: bool, arg: &str) -> bool {
    if exist {
        exists(cwd, arg)
    } else {
        crate::platform::env::is_defined(arg)
    }
}

pub(crate) fn guarded_template<'a>(
    original: &'a str,
    active: &PanelNames<'_>,
    passive: &PanelNames<'_>,
) -> Option<&'a str> {
    guarded_by(original, |exist, arg| {
        let expanded = expand(arg, active, passive, None).expect("preview does not write lists");
        predicate(active.directory, exist, &expanded)
    })
}

fn guarded_by(original: &str, test: impl Fn(bool, &str) -> bool) -> Option<&str> {
    let mut remaining = original.trim_start_matches('@').trim_start();
    let mut command = original;
    while let Some(tail) = keyword(remaining, "if") {
        let condition = tail.trim_start();
        let negative = keyword(condition, "not");
        let condition = negative.unwrap_or(condition).trim_start();
        let exist = keyword(condition, "exist");
        let Some(expression) = exist.or_else(|| keyword(condition, "defined")) else {
            break;
        };
        let expression = expression.trim_start();
        let mut quoted = false;
        let end = expression.find(|ch: char| {
            if ch == '"' {
                quoted = !quoted;
            }
            !quoted && ch == ' '
        });
        let Some(end) = end else { break };
        let arg = expression[..end].trim_matches('"');
        let matches = test(exist.is_some(), arg);
        if matches == negative.is_some() {
            return None;
        }
        remaining = expression[end..].trim_start();
        command = remaining;
    }
    (!command.is_empty()).then_some(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_os_if_exist_evaluates_chained_conditions_in_the_command_directory() {
        let scratch = crate::platform::fs::TestScratchDir::new();
        crate::platform::fs::write_bytes(&scratch.file("report one.txt"), b"").unwrap();
        for (input, expected) in [
            ("if exist \"report one.txt\" echo ok", Some("echo ok")),
            (
                "@@IF EXIST *.txt if NOT defined RC_UNUSED_GUARD_TEST echo ok",
                Some("echo ok"),
            ),
            ("if exist *.pdf echo hidden", None),
            ("if not exist *.txt echo hidden", None),
            (
                "if exist *.txt if defined RC_UNUSED_GUARD_TEST echo hidden",
                None,
            ),
            ("if defined", Some("if defined")),
            (
                "if [ -f file ]; then echo OK; fi",
                Some("if [ -f file ]; then echo OK; fi"),
            ),
            ("", None),
        ] {
            assert_eq!(guarded(input, &scratch.0), expected, "{input}");
        }
    }

    #[test]
    fn make_list_file_uses_the_requested_encoding_quotes_and_path_style() {
        let files = [PathBuf::from("/items/α.txt"), PathBuf::from("/items/b.txt")];
        assert_eq!(list_contents(&files, "U"), "α.txt\nb.txt\n".as_bytes());
        let utf16: Vec<u8> = "\"/items/α.txt\"\n\"/items/b.txt\"\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(list_contents(&files, "FUQW"), utf16);
    }
}
