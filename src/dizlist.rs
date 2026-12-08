//! Ordered Far-style file descriptions.

pub(crate) mod jobs;

use crate::config::DizSettings;
use crate::platform::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Cp1252,
    Cp437,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlushOutcome {
    Unchanged,
    Saved,
    Declined,
}

#[derive(Clone, Debug, Default)]
pub struct DizList {
    entries: Vec<(String, Vec<String>)>,
    path: Option<PathBuf>,
    encoding: Option<Encoding>,
    fallback_codepage: Option<u32>,
    modified: bool,
}

impl DizList {
    pub fn new() -> Self {
        Self::default()
    }
    /// Explicit legacy code page for a known description source. Unsupported pages fail visibly.
    pub fn with_fallback_codepage(codepage: u32) -> io::Result<Self> {
        encoding_for_codepage(codepage)?;
        Ok(Self {
            fallback_codepage: Some(codepage),
            ..Self::default()
        })
    }
    pub fn reset(&mut self) {
        let fallback_codepage = self.fallback_codepage;
        *self = Self {
            fallback_codepage,
            ..Self::default()
        };
    }
    pub fn diz_name(&self) -> Option<&Path> {
        self.path.as_deref()
    }
    pub fn encoding(&self) -> Option<Encoding> {
        self.encoding
    }
    pub fn is_modified(&self) -> bool {
        self.modified
    }
    pub fn read(
        &mut self,
        dir: &Path,
        explicit_name: Option<&Path>,
        settings: &DizSettings,
        enabled: bool,
    ) -> io::Result<()> {
        self.reset();
        if !enabled {
            return Ok(());
        }
        let candidates: Vec<PathBuf> = match explicit_name {
            Some(path) => vec![path.to_path_buf()],
            None => list_names(&settings.list_names)
                .into_iter()
                .map(|name| dir.join(name))
                .collect(),
        };
        for candidate in candidates {
            let path = if fs::exists(&candidate) {
                candidate
            } else {
                let parent = candidate.parent().unwrap_or(dir);
                let wanted = candidate.file_name().and_then(|s| s.to_str()).unwrap_or("");
                fs::read_directory(parent)
                    .ok()
                    .and_then(|entries| {
                        entries
                            .into_iter()
                            .find(|entry| entry.name.eq_ignore_ascii_case(wanted))
                            .map(|entry| entry.path)
                    })
                    .unwrap_or(candidate)
            };
            let bytes = match fs::read_description_bytes(&path) {
                Ok(bytes) => bytes,
                Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
                Err(err) => return Err(err),
            };
            let (text, encoding) = decode(&bytes, || self.fallback(settings))?;
            let mut last: Option<usize> = None;
            for raw in text.lines() {
                let line = raw.trim_end_matches(|c: char| c.is_whitespace());
                if line.is_empty() {
                    continue;
                }
                if line.chars().next().is_some_and(char::is_whitespace) {
                    if let Some(i) = last {
                        self.entries[i].1.push(line.to_string());
                    }
                    continue;
                }
                let (name, description) = if let Some(rest) = line.strip_prefix('"') {
                    match rest.find('"') {
                        Some(end) => (&rest[..end], &rest[end + 1..]),
                        None => (rest, ""),
                    }
                } else {
                    let end = line.find(char::is_whitespace).unwrap_or(line.len());
                    (&line[..end], &line[end..])
                };
                self.entries
                    .push((name.to_string(), vec![description.to_string()]));
                last = Some(self.entries.len() - 1);
            }
            self.path = Some(path);
            self.encoding = Some(encoding);
            return Ok(());
        }
        Ok(())
    }
    fn find(&self, name: &str, short_name: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|(key, _)| key.to_lowercase() == name.to_lowercase())
            .or_else(|| {
                (!short_name.is_empty())
                    .then(|| {
                        self.entries
                            .iter()
                            .position(|(key, _)| key.to_lowercase() == short_name.to_lowercase())
                    })
                    .flatten()
            })
    }
    pub fn lines(&self, name: &str, short_name: &str) -> Option<&[String]> {
        self.find(name, short_name)
            .map(|i| self.entries[i].1.as_slice())
    }
    pub fn get(&self, name: &str, short_name: &str, size: i64) -> Option<&str> {
        let first = self.lines(name, short_name)?.first()?.trim_start();
        let mut description = first;
        if first.starts_with(|c: char| c.is_ascii_digit()) {
            let digits = size.to_string();
            let mut chars = first.char_indices();
            let mut skip_size = true;
            for expected in digits.bytes() {
                let Some((_, c)) = chars.next() else {
                    break;
                };
                if c != ',' && c != '.' && c != expected as char {
                    skip_size = false;
                    break;
                }
            }
            if skip_size {
                if let Some((end, c)) = chars.next() {
                    if c.is_whitespace() {
                        description = first[end..].trim_start();
                    }
                }
            }
        }
        (!description.is_empty()).then_some(description)
    }
    pub fn set(&mut self, name: &str, short_name: &str, text: &str, settings: &DizSettings) {
        let i = self.find(name, short_name).unwrap_or_else(|| {
            self.entries.push((name.to_string(), Vec::new()));
            self.entries.len() - 1
        });
        let key_len = self.entries[i].0.encode_utf16().count() as i64;
        let width = (settings.start_pos - 1).max(key_len + 1);
        let spaces = (width - key_len).max(1) as usize;
        self.entries[i].1 = vec![format!("{}{}", " ".repeat(spaces), text)];
        self.modified = true;
    }
    pub fn erase(&mut self, name: &str, short_name: &str) -> bool {
        if let Some(i) = self.find(name, short_name) {
            self.entries.remove(i);
            self.modified = true;
            true
        } else {
            false
        }
    }
    pub fn copy_diz(
        &self,
        name: &str,
        short_name: &str,
        dest_name: &str,
        dest_short_name: &str,
        dest: &mut DizList,
    ) -> bool {
        let Some(lines) = self.lines(name, short_name) else {
            return false;
        };
        let i = dest.find(dest_name, dest_short_name).unwrap_or_else(|| {
            dest.entries.push((dest_name.to_string(), Vec::new()));
            dest.entries.len() - 1
        });
        dest.entries[i].1 = lines.to_vec();
        dest.modified = true;
        true
    }
    pub fn flush(
        &mut self,
        dir: &Path,
        explicit_name: Option<&Path>,
        settings: &DizSettings,
        confirm_read_only: impl FnOnce(&Path) -> bool,
    ) -> io::Result<FlushOutcome> {
        if !self.modified {
            return Ok(FlushOutcome::Unchanged);
        }
        let path = explicit_name
            .map(Path::to_path_buf)
            .or_else(|| self.path.clone())
            .or_else(|| {
                list_names(&settings.list_names)
                    .into_iter()
                    .next()
                    .map(|n| dir.join(n))
            })
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "no description file name configured",
                )
            })?;
        let encoding = if settings.save_in_utf {
            Encoding::Utf8Bom
        } else {
            match self.encoding {
                Some(encoding) => encoding,
                None => self.fallback(settings)?,
            }
        };
        let mut text = String::new();
        for (name, lines) in &self.entries {
            text.push_str(&quote_name(name));
            for line in lines {
                text.push_str(line);
                text.push_str("\r\n");
            }
        }
        let bytes = encode(&text, encoding)?;
        let existing = fs::exists(&path);
        let attrs = if existing {
            Some(fs::get_file_attributes(&path)?)
        } else {
            None
        };
        if attrs.as_ref().is_some_and(|a| a.read_only)
            && !settings.ro_update
            && !confirm_read_only(&path)
        {
            return Ok(FlushOutcome::Declined);
        }
        if self.entries.is_empty() {
            if existing {
                fs::delete_description_file(&path)?;
            }
        } else {
            fs::replace_bytes(&path, &bytes, settings.set_hidden)?;
        }
        self.path = Some(path);
        self.encoding = Some(encoding);
        self.modified = false;
        Ok(FlushOutcome::Saved)
    }
    fn fallback(&self, settings: &DizSettings) -> io::Result<Encoding> {
        let codepage = match self.fallback_codepage {
            Some(codepage) => codepage,
            None => fs::description_default_codepage(settings.ansi_by_default)?,
        };
        encoding_for_codepage(codepage)
    }
}

fn encoding_for_codepage(codepage: u32) -> io::Result<Encoding> {
    match codepage {
        65001 => Ok(Encoding::Utf8),
        1252 => Ok(Encoding::Cp1252),
        437 => Ok(Encoding::Cp437),
        _ => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("description code page {codepage} is unavailable"),
        )),
    }
}
/// Far's `UpdateMode`: 0 never, 1 when a description column is visible, 2 always.
pub fn should_update_descriptions(settings: &DizSettings, displayed: bool) -> bool {
    settings.update_mode == 2 || (settings.update_mode == 1 && displayed)
}
fn quote_name(name: &str) -> String {
    if name.chars().any(char::is_whitespace) {
        format!("\"{name}\"")
    } else {
        name.to_string()
    }
}
fn list_names(list: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in list.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' | ';' if !quoted => {
                let name = current.trim();
                if !name.is_empty() {
                    result.push(name.to_string());
                }
                current.clear();
            }
            _ => current.push(c),
        }
    }
    let name = current.trim();
    if !name.is_empty() {
        result.push(name.to_string());
    }
    result
}

fn decode(
    bytes: &[u8],
    fallback: impl FnOnce() -> io::Result<Encoding>,
) -> io::Result<(String, Encoding)> {
    if let Some(rest) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8(rest.to_vec())
            .map(|s| (s, Encoding::Utf8Bom))
            .map_err(invalid_encoding);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        return decode_utf16(rest, true).map(|s| (s, Encoding::Utf16Le));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
        return decode_utf16(rest, false).map(|s| (s, Encoding::Utf16Be));
    }
    let fallback = fallback()?;
    match fallback {
        Encoding::Cp1252 => bytes
            .iter()
            .map(|b| cp1252_decode(*b))
            .collect::<io::Result<String>>()
            .map(|s| (s, fallback)),
        Encoding::Cp437 => Ok((bytes.iter().map(|b| cp437_decode(*b)).collect(), fallback)),
        Encoding::Utf8 => String::from_utf8(bytes.to_vec())
            .map(|s| (s, fallback))
            .map_err(invalid_encoding),
        _ => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "unsupported unsigned description encoding",
        )),
    }
}

fn decode_utf16(bytes: &[u8], little: bool) -> io::Result<String> {
    if bytes.len() % 2 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "odd UTF-16 byte count",
        ));
    }
    let units = bytes.chunks_exact(2).map(|pair| {
        if little {
            u16::from_le_bytes([pair[0], pair[1]])
        } else {
            u16::from_be_bytes([pair[0], pair[1]])
        }
    });
    char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .map_err(invalid_encoding)
}

fn encode(text: &str, encoding: Encoding) -> io::Result<Vec<u8>> {
    match encoding {
        Encoding::Utf8 => Ok(text.as_bytes().to_vec()),
        Encoding::Utf8Bom => {
            let mut bytes = vec![0xef, 0xbb, 0xbf];
            bytes.extend_from_slice(text.as_bytes());
            Ok(bytes)
        }
        Encoding::Utf16Le | Encoding::Utf16Be => {
            let little = encoding == Encoding::Utf16Le;
            let mut bytes = if little {
                vec![0xff, 0xfe]
            } else {
                vec![0xfe, 0xff]
            };
            for unit in text.encode_utf16() {
                bytes.extend_from_slice(&if little {
                    unit.to_le_bytes()
                } else {
                    unit.to_be_bytes()
                });
            }
            Ok(bytes)
        }
        Encoding::Cp1252 | Encoding::Cp437 => text
            .chars()
            .map(|c| {
                let byte = if encoding == Encoding::Cp1252 {
                    cp1252_encode(c)
                } else {
                    cp437_encode(c)
                };
                byte.ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("character {c:?} is not representable in {encoding:?}"),
                    )
                })
            })
            .collect(),
    }
}

fn invalid_encoding(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

const CP1252_EXTRA: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];
fn cp1252_decode(byte: u8) -> io::Result<char> {
    if matches!(byte, 0x81 | 0x8d | 0x8f | 0x90 | 0x9d) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("undefined CP1252 byte 0x{byte:02x}"),
        ));
    }
    Ok(if (0x80..=0x9f).contains(&byte) {
        CP1252_EXTRA[(byte - 0x80) as usize]
    } else {
        byte as char
    })
}
fn cp1252_encode(c: char) -> Option<u8> {
    let n = c as u32;
    if n < 0x80 || (0xa0..=0xff).contains(&n) {
        Some(n as u8)
    } else {
        CP1252_EXTRA
            .iter()
            .position(|x| {
                *x == c && !matches!(x, '\u{81}' | '\u{8d}' | '\u{8f}' | '\u{90}' | '\u{9d}')
            })
            .map(|i| i as u8 + 0x80)
    }
}
const CP437_EXTRA: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■ ";
fn cp437_decode(byte: u8) -> char {
    if byte < 0x80 {
        byte as char
    } else {
        CP437_EXTRA
            .chars()
            .nth((byte - 0x80) as usize)
            .unwrap_or('\u{fffd}')
    }
}
fn cp437_encode(c: char) -> Option<u8> {
    if c as u32 <= 0x7f {
        Some(c as u8)
    } else {
        CP437_EXTRA
            .chars()
            .position(|x| x == c)
            .map(|i| i as u8 + 0x80)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::fs;
    type Scratch = fs::TestScratchDir;
    fn ansi_settings() -> DizSettings {
        let mut s = DizSettings::default();
        s.ansi_by_default = true;
        s
    }

    #[test]
    fn read_preserves_order_duplicates_and_continuations() {
        let d = Scratch::new();
        fs::write_bytes(&d.file("descript.ion"), b"one.txt first\r\n\"two words.txt\"  second\r\n  long continuation\r\n\r\none.txt duplicate\r\n").unwrap();
        let mut list = DizList::new();
        list.read(&d.0, None, &ansi_settings(), true).unwrap();
        assert_eq!(list.get("ONE.TXT", "", 0), Some("first"));
        assert_eq!(
            list.lines("two words.txt", "").unwrap(),
            &["  second".to_string(), "  long continuation".to_string()]
        );
        list.set("third.txt", "", "added", &DizSettings::default());
        list.flush(&d.0, None, &ansi_settings(), |_| true).unwrap();
        let bytes = fs::read_bytes(&d.file("descript.ion")).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.find("one.txt first").unwrap() < text.find("one.txt duplicate").unwrap());
        assert!(text.find("one.txt duplicate").unwrap() < text.find("third.txt").unwrap());
    }

    #[test]
    fn read_alternative_name_and_short_name_and_size() {
        let d = Scratch::new();
        let mut settings = DizSettings::default();
        settings.ansi_by_default = true;
        settings.list_names = "missing.diz;\"my descriptions.diz\"".into();
        fs::write_bytes(&d.file("my descriptions.diz"), b"SHORT.TXT 1234 hello\n").unwrap();
        let mut list = DizList::new();
        list.read(&d.0, None, &settings, true).unwrap();
        assert_eq!(list.get("long name.txt", "short.txt", 1234), Some("hello"));
        assert_eq!(
            list.get("long name.txt", "short.txt", 123),
            Some("1234 hello")
        );
        list.read(&d.0, None, &settings, false).unwrap();
        assert_eq!(list.get("long name.txt", "short.txt", 1234), None);
    }

    #[test]
    fn unsigned_ansi_uses_system_utf8_without_mojibake() {
        let d = Scratch::new();
        let path = d.file("Descript.ion");
        let original = "café.txt café\n".as_bytes();
        fs::write_bytes(&path, original).unwrap();
        let mut settings = DizSettings::default();
        settings.ansi_by_default = true;
        let mut list = DizList::new();
        list.read(&d.0, None, &settings, true).unwrap();
        assert_eq!(list.get("café.txt", "", 0), Some("café"));
        list.set("café.txt", "", "été", &settings);
        list.flush(&d.0, None, &settings, |_| true).unwrap();
        assert_eq!(
            String::from_utf8(fs::read_bytes(&path).unwrap()).unwrap(),
            "café.txt été\r\n"
        );
    }

    #[test]
    fn unresolved_system_oem_fails_before_decoding_or_writing() {
        let d = Scratch::new();
        let path = d.file("Descript.ion");
        fs::write_bytes(&path, b"caf\x82.txt caf\x82\n").unwrap();
        let original = fs::read_bytes(&path).unwrap();
        let mut list = DizList::new();
        let err = list
            .read(&d.0, None, &DizSettings::default(), true)
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Unsupported);
        assert_eq!(fs::read_bytes(&path).unwrap(), original);
    }

    #[test]
    fn unavailable_and_invalid_codepages_fail_without_mutating_bytes() {
        assert_eq!(
            DizList::with_fallback_codepage(932).err().unwrap().kind(),
            io::ErrorKind::Unsupported
        );
        let d = Scratch::new();
        let path = d.file("Descript.ion");
        fs::write_bytes(&path, b"bad \xe9\n").unwrap();
        let mut list = DizList::new();
        assert_eq!(
            list.read(&d.0, None, &ansi_settings(), true)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(fs::read_bytes(&path).unwrap(), b"bad \xe9\n");
        fs::write_bytes(&path, b"bad \x81\n").unwrap();
        let mut cp1252 = DizList::with_fallback_codepage(1252).unwrap();
        assert_eq!(
            cp1252
                .read(&d.0, None, &ansi_settings(), true)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(fs::read_bytes(&path).unwrap(), b"bad \x81\n");
    }

    #[test]
    fn unresolved_oem_new_file_does_not_create_bytes() {
        let d = Scratch::new();
        let settings = DizSettings::default();
        let mut list = DizList::new();
        list.set("x", "", "description", &settings);
        assert_eq!(
            list.flush(&d.0, None, &settings, |_| true)
                .unwrap_err()
                .kind(),
            io::ErrorKind::Unsupported
        );
        assert!(!fs::exists(&d.file("Descript.ion")));
        assert!(list.is_modified());
    }

    #[test]
    fn get_matches_far_separator_advancement() {
        let d = Scratch::new();
        let path = d.file("Descript.ion");
        fs::write_bytes(&path, b"plain 1234 hello\ngrouped 1,234 hello\n").unwrap();
        let mut settings = DizSettings::default();
        settings.ansi_by_default = true;
        let mut list = DizList::new();
        list.read(&d.0, None, &settings, true).unwrap();
        assert_eq!(list.get("plain", "", 1234), Some("hello"));
        assert_eq!(list.get("grouped", "", 1234), Some("1,234 hello"));
    }

    #[test]
    fn edit_erase_and_reopen() {
        let d = Scratch::new();
        let settings = ansi_settings();
        let mut list = DizList::new();
        list.set("a b.txt", "", "hello", &settings);
        list.set("gone", "", "remove", &settings);
        assert_eq!(
            list.flush(&d.0, None, &settings, |_| true).unwrap(),
            FlushOutcome::Saved
        );
        assert!(list.erase("gone", ""));
        list.flush(&d.0, None, &settings, |_| true).unwrap();
        let mut reopened = DizList::new();
        reopened.read(&d.0, None, &settings, true).unwrap();
        assert_eq!(reopened.get("a b.txt", "", 0), Some("hello"));
        assert_eq!(reopened.get("gone", "", 0), None);
    }

    #[test]
    fn utf8_and_legacy_round_trip_and_conversion_failure() {
        let d = Scratch::new();
        let path = d.file("descript.ion");
        let mut settings = DizSettings::default();
        settings.ansi_by_default = true;
        fs::write_bytes(&path, b"caf\xe9.txt caf\xe9\n").unwrap();
        let mut list = DizList::with_fallback_codepage(1252).unwrap();
        list.read(&d.0, None, &settings, true).unwrap();
        assert_eq!(list.encoding(), Some(Encoding::Cp1252));
        assert_eq!(list.get("café.txt", "", 0), Some("café"));
        list.set("café.txt", "", "été", &settings);
        list.flush(&d.0, None, &settings, |_| true).unwrap();
        assert!(fs::read_bytes(&path).unwrap().contains(&0xe9));
        let before = fs::read_bytes(&path).unwrap();
        list.set("café.txt", "", "漢字", &settings);
        assert!(list.flush(&d.0, None, &settings, |_| true).is_err());
        assert_eq!(fs::read_bytes(&path).unwrap(), before);
        settings.save_in_utf = true;
        list.flush(&d.0, None, &settings, |_| true).unwrap();
        assert!(String::from_utf8(fs::read_bytes(&path).unwrap())
            .unwrap()
            .contains("漢字"));
        let mut reopened = DizList::new();
        reopened.read(&d.0, None, &settings, true).unwrap();
        assert_eq!(reopened.get("café.txt", "", 0), Some("漢字"));
    }

    #[test]
    fn read_only_decline_preserves_file_and_permissions() {
        let d = Scratch::new();
        let path = d.file("descript.ion");
        fs::write_bytes(&path, b"x old\n").unwrap();
        let mut attr = fs::get_file_attributes(&path).unwrap();
        attr.read_only = true;
        fs::set_file_attributes(&path, &attr).unwrap();
        let mut list = DizList::new();
        let settings = ansi_settings();
        list.read(&d.0, None, &settings, true).unwrap();
        list.set("x", "", "new", &settings);
        assert_eq!(
            list.flush(&d.0, None, &settings, |_| false).unwrap(),
            FlushOutcome::Declined
        );
        assert_eq!(fs::read_bytes(&path).unwrap(), b"x old\n");
        assert!(fs::get_file_attributes(&path).unwrap().read_only);
    }

    #[test]
    fn update_mode_follows_visibility() {
        let mut settings = DizSettings::default();
        settings.update_mode = 0;
        assert!(!should_update_descriptions(&settings, true));
        settings.update_mode = 1;
        assert!(!should_update_descriptions(&settings, false));
        assert!(should_update_descriptions(&settings, true));
        settings.update_mode = 2;
        assert!(should_update_descriptions(&settings, false));
    }

    #[test]
    fn new_file_uses_configured_encoding_and_utf8_signature() {
        let d = Scratch::new();
        let mut settings = DizSettings::default();
        settings.ansi_by_default = true;
        let mut list = DizList::with_fallback_codepage(1252).unwrap();
        list.set("café", "", "été", &settings);
        list.flush(&d.0, None, &settings, |_| true).unwrap();
        let bytes = fs::read_bytes(&d.file("Descript.ion")).unwrap();
        assert!(bytes.contains(&0xe9));
        assert!(!bytes.starts_with(&[0xef, 0xbb, 0xbf]));
        let other = Scratch::new();
        settings.save_in_utf = true;
        let mut utf = DizList::new();
        utf.set("café", "", "été", &settings);
        utf.flush(&other.0, None, &settings, |_| true).unwrap();
        assert!(fs::read_bytes(&other.file("Descript.ion"))
            .unwrap()
            .starts_with(&[0xef, 0xbb, 0xbf]));
    }

    #[test]
    fn oem_fallback_and_utf16_signature_reopen() {
        let d = Scratch::new();
        let path = d.file("Descript.ion");
        fs::write_bytes(&path, b"caf\x82.txt caf\x82\n").unwrap();
        let settings = DizSettings::default();
        let mut list = DizList::with_fallback_codepage(437).unwrap();
        list.read(&d.0, None, &settings, true).unwrap();
        assert_eq!(list.encoding(), Some(Encoding::Cp437));
        assert_eq!(list.get("café.txt", "", 0), Some("café"));
        let mut bytes = vec![0xff, 0xfe];
        for unit in "x hello\r\n".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        fs::write_bytes(&path, &bytes).unwrap();
        list.read(&d.0, None, &settings, true).unwrap();
        assert_eq!(list.encoding(), Some(Encoding::Utf16Le));
        list.set("x", "", "world", &settings);
        list.flush(&d.0, None, &settings, |_| true).unwrap();
        assert!(fs::read_bytes(&path).unwrap().starts_with(&[0xff, 0xfe]));
    }

    #[test]
    fn oem_box_drawing_codepage_decodes_without_substitution() {
        let d = Scratch::new();
        fs::write_bytes(&d.file("Descript.ion"), b"x \xb5\n").unwrap();
        let mut list = DizList::with_fallback_codepage(437).unwrap();
        list.read(&d.0, None, &DizSettings::default(), true)
            .unwrap();
        assert_eq!(list.get("x", "", 0), Some("╡"));
    }

    #[test]
    fn readonly_yes_and_ro_update_write_without_losing_mode() {
        let d = Scratch::new();
        let path = d.file("Descript.ion");
        fs::write_bytes(&path, b"x old\n").unwrap();
        let mut attr = fs::get_file_attributes(&path).unwrap();
        attr.read_only = true;
        fs::set_file_attributes(&path, &attr).unwrap();
        let mut list = DizList::new();
        let mut settings = ansi_settings();
        list.read(&d.0, None, &settings, true).unwrap();
        list.set("x", "", "yes", &settings);
        assert_eq!(
            list.flush(&d.0, None, &settings, |_| true).unwrap(),
            FlushOutcome::Saved
        );
        assert!(fs::get_file_attributes(&path).unwrap().read_only);
        list.set("x", "", "automatic", &settings);
        settings.ro_update = true;
        assert_eq!(
            list.flush(&d.0, None, &settings, |_| panic!("unexpected prompt"))
                .unwrap(),
            FlushOutcome::Saved
        );
        assert!(fs::get_file_attributes(&path).unwrap().read_only);
    }

    #[test]
    fn copy_diz_keeps_multiline_content() {
        let d = Scratch::new();
        let path = d.file("Descript.ion");
        fs::write_bytes(&path, b"a first\n  continued\n").unwrap();
        let mut src = DizList::new();
        src.read(&d.0, None, &ansi_settings(), true).unwrap();
        let mut dst = DizList::new();
        assert!(src.copy_diz("a", "", "b", "", &mut dst));
        assert_eq!(
            dst.lines("b", "").unwrap(),
            &[" first".to_string(), "  continued".to_string()]
        );
        assert!(dst.is_modified());
        assert!(!src.copy_diz("absent", "", "c", "", &mut dst));
    }

    #[test]
    fn set_start_position_counts_unicode_name_characters() {
        let mut settings = DizSettings::default();
        settings.start_pos = 6;
        let mut list = DizList::new();
        list.set("é", "", "text", &settings);
        assert_eq!(list.lines("é", "").unwrap(), &["    text".to_string()]);
    }
}
