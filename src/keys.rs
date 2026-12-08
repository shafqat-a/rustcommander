//! Key and mouse values after the console layer has translated host events.
//! Names follow Far Manager: F-keys, Alt/Ctrl/Shift chords, gray +, -, *.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Key(Key),
    Mouse(Mouse),
    Paste(String),
    Resize(u16, u16),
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseKind {
    Down(MouseButton),
    Up(MouseButton),
    Drag(MouseButton),
    ScrollUp,
    ScrollDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// Which function-key group the key bar is showing. Same groups as Far's `keybar.cpp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyGroup {
    Main,
    Shift,
    Alt,
    Ctrl,
    AltShift,
    CtrlShift,
    CtrlAlt,
}

impl KeyGroup {
    pub fn from_mods(ctrl: bool, alt: bool, shift: bool) -> Self {
        match (ctrl, alt, shift) {
            (true, true, _) => Self::CtrlAlt,
            (true, false, true) => Self::CtrlShift,
            (false, true, true) => Self::AltShift,
            (true, false, false) => Self::Ctrl,
            (false, true, false) => Self::Alt,
            (false, false, true) => Self::Shift,
            _ => Self::Main,
        }
    }
}

pub fn group_labels(area: KeyArea, group: KeyGroup) -> [&'static str; 12] {
    match area {
        KeyArea::Shell => shell_labels(group),
        KeyArea::Viewer => viewer_labels(group),
        KeyArea::Editor => editor_labels(group),
        KeyArea::Help => help_labels(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyArea {
    Shell,
    Viewer,
    Editor,
    Help,
}

fn shell_labels(group: KeyGroup) -> [&'static str; 12] {
    match group {
        KeyGroup::Main => [
            "Help", "UserMn", "View", "Edit", "Copy", "RenMov", "MkFold", "Delete", "ConfMn",
            "Quit", "Plugin", "Screen",
        ],
        KeyGroup::Shift => [
            "Add", "Extrct", "ArcCmd", "Edit…", "Copy", "Rename", "", "Delete", "Save", "Last",
            "Group", "SelUp",
        ],
        KeyGroup::Alt => [
            "Left", "Right", "View…", "Edit…", "Print", "MkLink", "Find", "Histry", "Video",
            "Tree", "ViewHs", "FoldHs",
        ],
        KeyGroup::Ctrl => [
            "Left", "Right", "Name", "Extens", "Write", "Size", "Unsort", "Creatn", "Access",
            "Descr", "Owner", "Sort",
        ],
        KeyGroup::AltShift => ["", "", "", "", "", "", "", "", "ConfPl", "", "", ""],
        KeyGroup::CtrlShift => ["", "", "View", "Edit", "", "", "", "", "", "", "", ""],
        KeyGroup::CtrlAlt => ["", "", "", "", "", "", "", "", "", "", "", ""],
    }
}

fn viewer_labels(group: KeyGroup) -> [&'static str; 12] {
    match group {
        KeyGroup::Main => [
            "Help", "Wrap", "Quit", "Hex", "", "Edit", "Search", "CodePg", "", "Quit", "", "Screen",
        ],
        KeyGroup::Shift => ["", "WrapW", "", "", "", "", "Next", "", "", "", "", ""],
        KeyGroup::Alt => ["", "", "", "", "", "", "", "Goto", "", "", "", ""],
        _ => ["", "", "", "", "", "", "", "", "", "", "", ""],
    }
}

fn editor_labels(group: KeyGroup) -> [&'static str; 12] {
    match group {
        KeyGroup::Main => [
            "Help", "Save", "Quit", "", "", "View", "Search", "Replac", "", "Quit", "", "Screen",
        ],
        KeyGroup::Shift => ["", "SaveAs", "", "", "", "", "Next", "", "", "", "", ""],
        _ => ["", "", "", "", "", "", "", "", "", "", "", ""],
    }
}

fn help_labels() -> [&'static str; 12] {
    [
        "Help", "", "Quit", "", "", "", "Search", "", "", "Quit", "", "Screen",
    ]
}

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
