//! Key and mouse values after the console layer has translated host events.
//! Names follow Far Manager: F-keys, Alt/Ctrl/Shift chords, gray +, -, *.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Key(Key),
    Mouse(Mouse),
    Paste(String),
    Resize(u16, u16),
    FocusChanged,
    RightCtrlDigit(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub base: BaseKey,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Key {
    pub fn plain(base: BaseKey) -> Self {
        Self {
            base,
            ctrl: false,
            alt: false,
            shift: false,
        }
    }

    pub fn char(c: char) -> Self {
        Self::plain(BaseKey::Char(c))
    }

    pub fn is_modifier_only(self) -> bool {
        matches!(
            self.base,
            BaseKey::ModifierCtrl
                | BaseKey::ModifierAlt
                | BaseKey::ModifierShift
                | BaseKey::ModifierReleasedCtrl
                | BaseKey::ModifierReleasedAlt
                | BaseKey::ModifierReleasedShift
        )
    }

    pub fn f(self) -> Option<u8> {
        match self.base {
            BaseKey::F(n) => Some(n),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaseKey {
    Char(char),
    F(u8),
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Enter,
    Esc,
    Tab,
    BackTab,
    Backspace,
    Delete,
    Insert,
    Numpad0,
    KeypadBegin,
    ModifierCtrl,
    ModifierAlt,
    ModifierShift,
    ModifierReleasedCtrl,
    ModifierReleasedAlt,
    ModifierReleasedShift,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mouse {
    pub x: u16,
    pub y: u16,
    pub kind: MouseKind,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseKind {
    Moved,
    Down(MouseButton),
    Up(MouseButton),
    Drag(MouseButton),
    ScrollUp,
    ScrollDown,
    ScrollLeft,
    ScrollRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// Which function-key group the key bar is showing. Same groups as Far's `keybar.cpp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyGroup {
    Main,
    Shift,
    Alt,
    Ctrl,
    AltShift,
    CtrlShift,
    CtrlAlt,
    CtrlAltShift,
}

impl KeyGroup {
    pub fn from_mods(ctrl: bool, alt: bool, shift: bool) -> Self {
        match (ctrl, alt, shift) {
            (true, true, false) => Self::CtrlAlt,
            (true, true, true) => Self::CtrlAltShift,
            (true, false, true) => Self::CtrlShift,
            (false, true, true) => Self::AltShift,
            (true, false, false) => Self::Ctrl,
            (false, true, false) => Self::Alt,
            (false, false, true) => Self::Shift,
            _ => Self::Main,
        }
    }
}

pub mod keybar;
pub use keybar::{KeyArea, group_labels};

/// English key name in Far's order: Ctrl, Alt, Shift, then the key. `Ctrl+M` stays a chord.
pub fn far_name(key: &Key) -> String {
    let mut name = String::new();
    if key.ctrl {
        push_part(&mut name, "Ctrl");
    }
    if key.alt {
        push_part(&mut name, "Alt");
    }
    if key.shift {
        push_part(&mut name, "Shift");
    }
    let base = base_name(key);
    if !base.is_empty() {
        push_part(&mut name, &base);
    }
    name
}

fn push_part(name: &mut String, part: &str) {
    if !name.is_empty() {
        name.push('+');
    }
    name.push_str(part);
}

fn base_name(key: &Key) -> String {
    match key.base {
        BaseKey::Char(' ') => "Space".to_string(),
        BaseKey::Char(c) => {
            if (key.ctrl || key.alt) && c.is_ascii_alphabetic() {
                c.to_ascii_uppercase().to_string()
            } else {
                c.to_string()
            }
        }
        BaseKey::F(n) => format!("F{n}"),
        BaseKey::Up => "Up".to_string(),
        BaseKey::Down => "Down".to_string(),
        BaseKey::Left => "Left".to_string(),
        BaseKey::Right => "Right".to_string(),
        BaseKey::Home => "Home".to_string(),
        BaseKey::End => "End".to_string(),
        BaseKey::PageUp => "PgUp".to_string(),
        BaseKey::PageDown => "PgDn".to_string(),
        BaseKey::Enter => "Enter".to_string(),
        BaseKey::Esc => "Esc".to_string(),
        BaseKey::Tab | BaseKey::BackTab => "Tab".to_string(),
        BaseKey::Backspace => "BS".to_string(),
        BaseKey::Delete => "Del".to_string(),
        BaseKey::KeypadBegin => "Num5".to_string(),
        BaseKey::Insert | BaseKey::Numpad0 => "Ins".to_string(),
        BaseKey::ModifierCtrl | BaseKey::ModifierReleasedCtrl => String::new(),
        BaseKey::ModifierAlt | BaseKey::ModifierReleasedAlt => String::new(),
        BaseKey::ModifierShift | BaseKey::ModifierReleasedShift => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn far_names_keep_ctrl_letters_and_plain_enter() {
        let chord = |c| Key {
            base: BaseKey::Char(c),
            ctrl: true,
            alt: false,
            shift: false,
        };
        assert_eq!(far_name(&chord('m')), "Ctrl+M");
        assert_eq!(far_name(&chord('h')), "Ctrl+H");
        assert_eq!(far_name(&chord('i')), "Ctrl+I");
        assert_eq!(far_name(&Key::plain(BaseKey::Enter)), "Enter");
        assert_eq!(
            far_name(&Key {
                base: BaseKey::F(12),
                ctrl: false,
                alt: true,
                shift: false,
            }),
            "Alt+F12"
        );
        assert_eq!(
            far_name(&Key {
                base: BaseKey::F(1),
                ctrl: false,
                alt: false,
                shift: true,
            }),
            "Shift+F1"
        );
    }
}
