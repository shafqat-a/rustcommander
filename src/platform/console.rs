//! Terminal session. This is the console redirection Far implements in `console.cpp`.
//! The panels receive [`Input`] values and never see host key codes.

use std::io::{self, stdout, Stdout, Write};
use std::time::Duration;

use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyEvent, KeyEventKind, KeyboardEnhancementFlags, MouseEvent, MouseEventKind,
    PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use crate::keys::{BaseKey, Input, Key, MouseButton, MouseKind};

pub type Ui = Terminal<CrosstermBackend<Stdout>>;

pub fn enter() -> io::Result<Ui> {
    resume()?;
    set_title("rustcommander");
    Terminal::new(CrosstermBackend::new(stdout())).inspect_err(|_| leave())
}

pub fn leave() {
    suspend();
}

/// Return the terminal to its caller before starting a foreground command.
pub fn suspend() {
    let mut out = stdout();
    // Legacy consoles can reject the optional keyboard protocol. The remaining
    // modes still need to be restored on those consoles.
    let _ = execute!(out, PopKeyboardEnhancementFlags);
    let _ = execute!(out, DisableBracketedPaste, DisableMouseCapture, LeaveAlternateScreen);
    let _ = disable_raw_mode();
    let _ = out.flush();
}

pub fn resume() -> io::Result<()> {
    enable_raw_mode()?;
    let mut out = stdout();
    if let Err(err) = execute!(out, EnterAlternateScreen, EnableMouseCapture, EnableBracketedPaste) {
        let _ = execute!(out, DisableBracketedPaste, DisableMouseCapture, LeaveAlternateScreen);
        let _ = disable_raw_mode();
        return Err(err);
    }
    let _ = execute!(
        out,
        PushKeyboardEnhancementFlags(
            KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
                | KeyboardEnhancementFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES
                | KeyboardEnhancementFlags::REPORT_EVENT_TYPES,
        ),
    );
    Ok(())
}

pub fn set_title(title: &str) {
    let mut out = stdout();
    let _ = execute!(out, crossterm::terminal::SetTitle(title));
}

pub fn poll(timeout: Duration) -> io::Result<Option<Input>> {
    if !event::poll(timeout)? {
        return Ok(None);
    }
    Ok(match event::read()? {
        Event::Key(key) => map_key(key).map(Input::Key),
        Event::Mouse(mouse) => map_mouse(mouse).map(Input::Mouse),
        Event::Paste(text) => Some(Input::Paste(text)),
        Event::Resize(w, h) => Some(Input::Resize(w, h)),
        _ => None,
    })
}

fn map_key(key: KeyEvent) -> Option<Key> {
    use crossterm::event::{KeyCode, KeyModifiers, ModifierKeyCode};
    if key.kind == KeyEventKind::Release {
        return Some(Key {
            base: match key.code {
                KeyCode::Modifier(ModifierKeyCode::LeftControl | ModifierKeyCode::RightControl) => {
                    BaseKey::ModifierReleasedCtrl
                }
                KeyCode::Modifier(ModifierKeyCode::LeftAlt | ModifierKeyCode::RightAlt) => {
                    BaseKey::ModifierReleasedAlt
                }
                KeyCode::Modifier(ModifierKeyCode::LeftShift | ModifierKeyCode::RightShift) => {
                    BaseKey::ModifierReleasedShift
                }
                _ => return None,
            },
            ctrl: key.modifiers.contains(KeyModifiers::CONTROL),
            alt: key.modifiers.contains(KeyModifiers::ALT),
            shift: key.modifiers.contains(KeyModifiers::SHIFT),
        });
    }
    if key.kind != KeyEventKind::Press && key.kind != KeyEventKind::Repeat {
        return None;
    }
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let base = match key.code {
        KeyCode::Modifier(ModifierKeyCode::LeftControl | ModifierKeyCode::RightControl) => {
            BaseKey::ModifierCtrl
        }
        KeyCode::Modifier(ModifierKeyCode::LeftAlt | ModifierKeyCode::RightAlt) => {
            BaseKey::ModifierAlt
        }
        KeyCode::Modifier(ModifierKeyCode::LeftShift | ModifierKeyCode::RightShift) => {
            BaseKey::ModifierShift
        }
        KeyCode::Char(c) if ctrl && key.state.contains(crossterm::event::KeyEventState::KEYPAD) => {
            match c {
                '2' if !alt => BaseKey::Down,
                '4' if !alt && !shift => BaseKey::Left,
                '5' if !shift => BaseKey::KeypadBegin,
                '6' if !alt && !shift => BaseKey::Right,
                '8' if !alt => BaseKey::Up,
                _ => BaseKey::Char(c),
            }
        }
        KeyCode::Char(c) => BaseKey::Char(c),
        KeyCode::F(n) => BaseKey::F(n),
        KeyCode::Up => BaseKey::Up,
        KeyCode::Down => BaseKey::Down,
        KeyCode::Left => BaseKey::Left,
        KeyCode::Right => BaseKey::Right,
        KeyCode::Home => BaseKey::Home,
        KeyCode::End => BaseKey::End,
        KeyCode::PageUp => BaseKey::PageUp,
        KeyCode::PageDown => BaseKey::PageDown,
        KeyCode::Enter => BaseKey::Enter,
        KeyCode::Esc => BaseKey::Esc,
        KeyCode::Tab => BaseKey::Tab,
        KeyCode::BackTab => BaseKey::BackTab,
        KeyCode::Backspace => BaseKey::Backspace,
        KeyCode::Delete => BaseKey::Delete,
        KeyCode::KeypadBegin => BaseKey::KeypadBegin,
        KeyCode::Insert => BaseKey::Insert,
        KeyCode::Null => return None,
        _ => return None,
    };
    Some(Key {
        base,
        ctrl,
        alt,
        shift,
    })
}

fn map_mouse(mouse: MouseEvent) -> Option<crate::keys::Mouse> {
    let kind = match mouse.kind {
        MouseEventKind::Down(btn) => MouseKind::Down(map_button(btn)),
        MouseEventKind::Up(btn) => MouseKind::Up(map_button(btn)),
        MouseEventKind::Drag(btn) => MouseKind::Drag(map_button(btn)),
        MouseEventKind::Moved => MouseKind::Moved,
        MouseEventKind::ScrollDown => MouseKind::ScrollDown,
        MouseEventKind::ScrollUp => MouseKind::ScrollUp,
        MouseEventKind::ScrollLeft | MouseEventKind::ScrollRight => return None,
    };
    Some(crate::keys::Mouse {
        x: mouse.column,
        y: mouse.row,
        ctrl: mouse.modifiers.contains(crossterm::event::KeyModifiers::CONTROL),
        alt: mouse.modifiers.contains(crossterm::event::KeyModifiers::ALT),
        shift: mouse.modifiers.contains(crossterm::event::KeyModifiers::SHIFT),
        kind,
    })
}

fn map_button(btn: crossterm::event::MouseButton) -> MouseButton {
    use crossterm::event::MouseButton as B;
    match btn {
        B::Left => MouseButton::Left,
        B::Right => MouseButton::Right,
        B::Middle => MouseButton::Middle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{far_name, BaseKey};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn modified_keypad_geometry_keys_are_distinct_from_number_row() {
        use crossterm::event::KeyEventState;
        for (digit, expected) in [('2', BaseKey::Down), ('4', BaseKey::Left),
            ('5', BaseKey::KeypadBegin), ('6', BaseKey::Right), ('8', BaseKey::Up)] {
            let mut event = KeyEvent::new(KeyCode::Char(digit), KeyModifiers::CONTROL);
            assert_eq!(map_key(event).unwrap().base, BaseKey::Char(digit));
            event.state = KeyEventState::KEYPAD;
            assert_eq!(map_key(event).unwrap().base, expected);
            event.modifiers = KeyModifiers::empty();
            assert_eq!(map_key(event).unwrap().base, BaseKey::Char(digit));
        }
    }

    #[test]
    fn disambiguated_ctrl_chords_stay_letters() {
        for (ch, name) in [('m', "Ctrl+M"), ('h', "Ctrl+H"), ('i', "Ctrl+I")] {
            let key = map_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::CONTROL)).unwrap();
            assert_eq!(key.base, BaseKey::Char(ch));
            assert!(key.ctrl);
            assert_eq!(far_name(&key), name);
        }
        let enter = map_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty())).unwrap();
        assert_eq!(enter.base, BaseKey::Enter);
        assert!(!enter.ctrl);
        assert_eq!(far_name(&enter), "Enter");
    }
}
