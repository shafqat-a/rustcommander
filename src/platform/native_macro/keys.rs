//! Far key numbers in keys.hpp use the Win32 virtual-key number plus 0x10000 for navigation.
use crate::keys::{BaseKey, Key};
const CTRL: u32 = 0x01000000;
const ALT: u32 = 0x02000000;
const SHIFT: u32 = 0x04000000;
const NAMED: &[(BaseKey, &str, u32)] = &[
    (BaseKey::Backspace, "BS", 8),
    (BaseKey::Tab, "Tab", 9),
    (BaseKey::Enter, "Enter", 13),
    (BaseKey::Esc, "Esc", 27),
    (BaseKey::Char(' '), "Space", 32),
    (BaseKey::PageUp, "PgUp", 0x10021),
    (BaseKey::PageDown, "PgDn", 0x10022),
    (BaseKey::End, "End", 0x10023),
    (BaseKey::Home, "Home", 0x10024),
    (BaseKey::Left, "Left", 0x10025),
    (BaseKey::Up, "Up", 0x10026),
    (BaseKey::Right, "Right", 0x10027),
    (BaseKey::Down, "Down", 0x10028),
    (BaseKey::Insert, "Ins", 0x1002d),
    (BaseKey::Delete, "Del", 0x1002e),
    (BaseKey::Numpad0, "Num0", 0x10060),
    (BaseKey::KeypadBegin, "Num5", 0x10065),
];
pub(super) fn encode(key: Key) -> Option<(String, u32)> {
    let base = if key.base == BaseKey::BackTab {
        BaseKey::Tab
    } else {
        key.base
    };
    let (name, code) = if let Some((_, name, n)) = NAMED.iter().find(|e| e.0 == base) {
        (name.to_string(), *n)
    } else {
        match base {
            BaseKey::F(n) if (1..=24).contains(&n) => (format!("F{n}"), 0x1006f + n as u32),
            BaseKey::Char(c) if (c as u32) <= 0xffff => {
                let c = if key.ctrl || key.alt || key.shift {
                    c.to_ascii_uppercase()
                } else {
                    c
                };
                (c.to_string(), c as u32)
            }
            _ => return None,
        }
    };
    let mut full = String::new();
    let mut value = code;
    for (set, part, flag) in [
        (key.ctrl, "Ctrl", CTRL),
        (key.alt, "Alt", ALT),
        (key.shift || key.base == BaseKey::BackTab, "Shift", SHIFT),
    ] {
        if set {
            full.push_str(part);
            value |= flag;
        }
    }
    full.push_str(&name);
    Some((full, value))
}
pub(super) fn decode(value: u32) -> Option<Key> {
    let n = value & 0xffffff;
    let base = if let Some((key, _, _)) = NAMED.iter().find(|e| e.2 == n) {
        *key
    } else if (0x10070..=0x10087).contains(&n) {
        BaseKey::F((n - 0x1006f) as u8)
    } else if n < 0x10000 {
        BaseKey::Char(char::from_u32(n)?)
    } else {
        return None;
    };
    Some(Key {
        base,
        ctrl: value & (CTRL | 0x10000000) != 0,
        alt: value & (ALT | 0x20000000) != 0,
        shift: value & SHIFT != 0,
    })
}
pub(super) fn parse(name: &str) -> Option<u32> {
    let lower = name.to_ascii_lowercase();
    let mut rem = lower.as_str();
    let mut flags = 0;
    loop {
        let Some((prefix, bit)) = [
            ("lctrl", CTRL),
            ("rctrl", 0x10000000),
            ("ctrl", CTRL),
            ("lalt", ALT),
            ("ralt", 0x20000000),
            ("alt", ALT),
            ("shift", SHIFT),
        ]
        .into_iter()
        .find(|(p, _)| rem.starts_with(p) && rem.len() > p.len()) else {
            break;
        };
        flags |= bit;
        rem = &rem[prefix.len()..];
    }
    let value = if let Some(e) = NAMED.iter().find(|e| e.1.eq_ignore_ascii_case(rem)) {
        e.2
    } else if let Some(n) = rem
        .strip_prefix('f')
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|n| (1..=24).contains(n))
    {
        0x1006f + n
    } else {
        let mut chars = name[name.len() - rem.len()..].chars();
        let c = chars.next()?;
        if chars.next().is_some() || c as u32 > 0xffff {
            return None;
        }
        if flags == 0 {
            c as u32
        } else {
            c.to_ascii_uppercase() as u32
        }
    };
    Some(flags | value)
}
