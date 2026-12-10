//! F6 transfers the top line as a byte position in the source file.
use super::Editor;
use crate::encoding::Encoding;

impl Editor {
    fn line_byte_count(&self, row: usize) -> u64 {
        let bytes = |s: &str| match self.encoding {
            Encoding::Utf8 => s.len(),
            Encoding::Utf16Le | Encoding::Utf16Be => s.encode_utf16().count() * 2,
            _ => s.chars().count(),
        };
        (bytes(&self.lines[row]) + bytes(&self.eols[row])) as u64
    }

    pub(crate) fn view_position(&self) -> u64 {
        let signature = if self.signature {
            self.encoding.signature().len() as u64
        } else {
            0
        };
        (0..self.top.min(self.lines.len()))
            .fold(signature, |pos, row| pos + self.line_byte_count(row))
    }

    pub(crate) fn seek_view_position(&mut self, pos: u64) {
        let mut start = if self.signature {
            self.encoding.signature().len() as u64
        } else {
            0
        };
        let mut row = 0;
        while row + 1 < self.lines.len() {
            let end = start + self.line_byte_count(row);
            if pos < end {
                break;
            }
            start = end;
            row += 1;
        }
        if self.top != row {
            self.top = row;
            self.row = row;
            self.col = 0;
        }
    }
}
