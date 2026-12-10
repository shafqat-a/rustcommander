//! Code pages supported by the native file viewer and editor. Signatures belong
//! to the file format, independently of its character encoding.
mod tables;
use tables::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum Encoding {
    Utf8 = 65001,
    Utf16Le = 1200,
    Utf16Be = 1201,
    Latin1 = 28591,
    Oem437 = 437,
    Oem850 = 850,
    Oem852 = 852,
    Windows1250 = 1250,
    Oem866 = 866,
    Windows1251 = 1251,
    Windows1252 = 1252,
    Koi8R = 20866,
}
impl Encoding {
    pub const ALL: [Self; 12] = [
        Self::Utf8,
        Self::Utf16Le,
        Self::Utf16Be,
        Self::Latin1,
        Self::Oem437,
        Self::Oem850,
        Self::Oem866,
        Self::Windows1251,
        Self::Windows1252,
        Self::Koi8R,
        Self::Oem852,
        Self::Windows1250,
    ];
    pub fn id(self) -> i64 {
        self as i64
    }
    pub fn from_id(id: i64) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.id() == id)
    }
    pub fn choices() -> Vec<(i64, String)> {
        Self::ALL
            .into_iter()
            .map(|e| (e.id(), e.label().into()))
            .collect()
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
            Self::Latin1 => "Latin-1",
            Self::Oem437 => "OEM 437",
            Self::Oem850 => "OEM 850",
            Self::Oem866 => "OEM 866",
            Self::Windows1251 => "Windows-1251",
            Self::Windows1252 => "Windows-1252",
            Self::Koi8R => "KOI8-R",
            Self::Oem852 => "OEM 852",
            Self::Windows1250 => "Windows-1250",
        }
    }
    pub fn is_utf16(self) -> bool {
        matches!(self, Self::Utf16Le | Self::Utf16Be)
    }
    pub fn toggle(self) -> Self {
        if self == Self::Utf8 {
            Self::Latin1
        } else {
            Self::Utf8
        }
    }
    pub fn signature(self) -> &'static [u8] {
        match self {
            Self::Utf8 => &[0xef, 0xbb, 0xbf],
            Self::Utf16Le => &[0xff, 0xfe],
            Self::Utf16Be => &[0xfe, 0xff],
            _ => &[],
        }
    }
    pub fn signed(bytes: &[u8]) -> Option<Self> {
        [Self::Utf8, Self::Utf16Le, Self::Utf16Be]
            .into_iter()
            .find(|e| bytes.starts_with(e.signature()))
    }
    pub fn detect(bytes: &[u8], fallback: Self) -> (Self, usize) {
        if let Some(enc) = Self::signed(bytes) {
            return (enc, enc.signature().len());
        }
        if bytes.len() >= 4 && bytes.len() % 2 == 0 {
            let pairs = &bytes[..bytes.len().min(4096)];
            let (mut even, mut odd) = (0, 0);
            for pair in pairs.chunks_exact(2) {
                even += usize::from(pair[0] == 0);
                odd += usize::from(pair[1] == 0);
            }
            if odd * 4 >= pairs.len() && even == 0 {
                return (Self::Utf16Le, 0);
            }
            if even * 4 >= pairs.len() && odd == 0 {
                return (Self::Utf16Be, 0);
            }
        }
        if !bytes.is_ascii() && std::str::from_utf8(bytes).is_ok() {
            (Self::Utf8, 0)
        } else {
            (fallback, 0)
        }
    }
    fn table(self) -> Option<&'static [char; 128]> {
        match self {
            Self::Oem437 => Some(CP437),
            Self::Oem850 => Some(CP850),
            Self::Oem852 => Some(CP852),
            Self::Windows1250 => Some(CP1250),
            Self::Oem866 => Some(CP866),
            Self::Windows1251 => Some(CP1251),
            Self::Windows1252 => Some(CP1252),
            Self::Koi8R => Some(KOI8R),
            _ => None,
        }
    }
    fn units(self, bytes: &[u8]) -> impl Iterator<Item = u16> + '_ {
        bytes.chunks_exact(2).map(move |p| {
            if self == Self::Utf16Le {
                u16::from_le_bytes([p[0], p[1]])
            } else {
                u16::from_be_bytes([p[0], p[1]])
            }
        })
    }
    pub(crate) fn single_char(self, b: u8) -> Option<char> {
        if b < 128 || self == Self::Latin1 {
            return Some(b as char);
        }
        self.table()
            .map(|table| table[usize::from(b - 128)])
            .filter(|c| *c != '\0')
    }
    pub(crate) fn single_byte(self, c: char) -> Option<u8> {
        if c.is_ascii() || (self == Self::Latin1 && u32::from(c) <= 255) {
            return Some(c as u8);
        }
        self.table()?
            .iter()
            .position(|&v| v == c)
            .map(|i| 128 + i as u8)
    }
    pub fn decode(self, bytes: &[u8]) -> Result<String, String> {
        match self {
            Self::Utf8 => std::str::from_utf8(bytes)
                .map(str::to_owned)
                .map_err(|e| e.to_string()),
            Self::Utf16Le | Self::Utf16Be => {
                if bytes.len() % 2 != 0 {
                    return Err("Incomplete UTF-16 code unit".into());
                }
                char::decode_utf16(self.units(bytes))
                    .collect::<Result<String, _>>()
                    .map_err(|e| e.to_string())
            }
            _ => bytes
                .iter()
                .map(|&b| {
                    self.single_char(b)
                        .ok_or_else(|| format!("Undefined byte {b:#04x} in {}", self.label()))
                })
                .collect(),
        }
    }
    pub fn decode_lossy(self, bytes: &[u8]) -> String {
        match self {
            Self::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
            Self::Utf16Le | Self::Utf16Be => {
                let mut s: String = char::decode_utf16(self.units(bytes))
                    .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                    .collect();
                if bytes.len() % 2 != 0 {
                    s.push(char::REPLACEMENT_CHARACTER);
                }
                s
            }
            _ => bytes
                .iter()
                .map(|&b| self.single_char(b).unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect(),
        }
    }
    pub fn encode(self, text: &str) -> Result<Vec<u8>, String> {
        match self {
            Self::Utf8 => Ok(text.as_bytes().to_vec()),
            Self::Utf16Le | Self::Utf16Be => Ok(text
                .encode_utf16()
                .flat_map(|u| {
                    if self == Self::Utf16Le {
                        u.to_le_bytes()
                    } else {
                        u.to_be_bytes()
                    }
                })
                .collect()),
            _ => text
                .chars()
                .map(|c| {
                    self.single_byte(c)
                        .ok_or_else(|| format!("{c:?} cannot be represented in {}", self.label()))
                })
                .collect(),
        }
    }
}
