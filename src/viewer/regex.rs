//! Match decoded physical lines while retaining byte offsets for viewer navigation.
use super::{encoded_chars, fs, Encoding, Viewer};
use fancy_regex::Regex;
impl Viewer {
    pub(super) fn find_regex(
        &self,
        re: &Regex,
        lo: u64,
        hi: u64,
        reverse: bool,
    ) -> Result<Option<u64>, String> {
        let unit = if self.encoding.is_utf16() { 2 } else { 1 };
        let mut offset = 0;
        let mut start = 0;
        let mut line = Vec::new();
        let mut previous_cr = false;
        let mut result = None;
        while offset < self.size && start < hi {
            let (data, _) =
                fs::read_preview(&self.path, offset, 128 * 1024).map_err(|e| e.to_string())?;
            if data.is_empty() {
                break;
            }
            let mut segment = 0;
            for (index, bytes) in data.chunks(unit).enumerate() {
                let i = index * unit;
                let value = match bytes {
                    [b] => u16::from(*b),
                    [a, b] if self.encoding == Encoding::Utf16Le => u16::from_le_bytes([*a, *b]),
                    [a, b] => u16::from_be_bytes([*a, *b]),
                    _ => unreachable!(),
                };
                if value == 10 || value == 13 {
                    if !(previous_cr && value == 10) && offset + i as u64 >= lo && start < hi {
                        line.extend_from_slice(&data[segment..i]);
                        if let Some(hit) =
                            line_hit(self.encoding, re, &line, start, lo, hi, reverse)?
                        {
                            if !reverse {
                                return Ok(Some(hit));
                            }
                            result = Some(hit);
                        }
                    }
                    line.clear();
                    segment = i + bytes.len();
                    start = offset + segment as u64;
                }
                previous_cr = value == 13;
            }
            line.extend_from_slice(&data[segment..]);
            offset += data.len() as u64;
        }
        if start < hi && offset >= lo {
            if let Some(hit) = line_hit(self.encoding, re, &line, start, lo, hi, reverse)? {
                result = Some(hit);
            }
        }
        Ok(result)
    }
}

fn line_hit(
    encoding: Encoding,
    re: &Regex,
    bytes: &[u8],
    start: u64,
    lo: u64,
    hi: u64,
    reverse: bool,
) -> Result<Option<u64>, String> {
    let skip = if start == 0 && bytes.starts_with(encoding.signature()) {
        encoding.signature().len()
    } else {
        0
    };
    let bytes = &bytes[skip..];
    let utf8 = (encoding == Encoding::Utf8)
        .then(|| std::str::from_utf8(bytes).ok())
        .flatten();
    let decoded: String;
    let text = if let Some(text) = utf8 {
        text
    } else {
        decoded = encoded_chars(encoding, bytes).map(|(_, c)| c).collect();
        &decoded
    };
    let mut positions = encoded_chars(encoding, bytes)
        .map(|(position, _)| position)
        .chain(std::iter::once(bytes.len()));
    let mut indices = text
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(text.len()))
        .zip(&mut positions)
        .peekable();
    let mut result = None;
    for m in re.find_iter(text) {
        let m = m.map_err(|e| e.to_string())?;
        let position = if utf8.is_some() {
            m.start()
        } else {
            while indices.peek().is_some_and(|(i, _)| *i < m.start()) {
                indices.next();
            }
            indices.peek().unwrap().1
        };
        let hit = start + skip as u64 + position as u64;
        if (lo..hi).contains(&hit) {
            result = Some(hit);
            if !reverse {
                break;
            }
        }
    }
    Ok(result)
}
