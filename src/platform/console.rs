//! Terminal session. This is the console redirection Far implements in `console.cpp`.
//! The panels receive [`Input`] values and never see host key codes.

use std::io::{self, stdout, Stdout, Write};
use std::time::Duration;

use crossterm::event::{
    self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste, EnableFocusChange, EnableMouseCapture,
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
    let _ = execute!(out, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, LeaveAlternateScreen);
    let _ = disable_raw_mode();
    let _ = out.flush();
}

pub fn resume() -> io::Result<()> {
    enable_raw_mode()?;
    let mut out = stdout();
    if let Err(err) = execute!(out, EnterAlternateScreen, EnableMouseCapture, EnableFocusChange, EnableBracketedPaste) {
        let _ = execute!(out, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, LeaveAlternateScreen);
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
    Ok(map_event(event::read()?))
}

/// xterm window operations. The terminal reports its resulting size through Resize.
pub fn maximize_window(maximize:bool)->io::Result<()> {
    let mut out=stdout().lock();
    out.write_all(if maximize {b"\x1b[9;1t"} else {b"\x1b[9;0t"})?;
    out.flush()
}

fn map_event(event: Event) -> Option<Input> {
    use crossterm::event::{KeyCode,KeyModifiers,ModifierKeyCode};
    thread_local! { static RIGHT_CTRL:std::cell::Cell<bool> = const {std::cell::Cell::new(false)}; }
    if let Event::Key(k)=&event {
        if k.code==KeyCode::Modifier(ModifierKeyCode::RightControl) {
            RIGHT_CTRL.set(k.kind!=KeyEventKind::Release);
        } else if k.kind!=KeyEventKind::Release && k.modifiers==KeyModifiers::CONTROL && RIGHT_CTRL.get() {
            if let KeyCode::Char(c @ '0'..='9')=k.code {return Some(Input::RightCtrlDigit(c as u8-b'0'));}
        }
    } else if matches!(event,Event::FocusLost){RIGHT_CTRL.set(false);}
    match event {
        Event::Key(key) => map_key(key).map(Input::Key),
        Event::Mouse(mouse) => map_mouse(mouse).map(Input::Mouse),
        Event::Paste(text) => Some(Input::Paste(text)),
        Event::Resize(w, h) => Some(Input::Resize(w, h)),
        Event::FocusGained | Event::FocusLost => Some(Input::FocusChanged),
    }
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
                '1' if !alt && !shift => BaseKey::End,
                '2' if !alt => BaseKey::Down,
                '3' if !alt && !shift => BaseKey::PageDown,
                '4' if !alt && !shift => BaseKey::Left,
                '5' if !shift => BaseKey::KeypadBegin,
                '6' if !alt && !shift => BaseKey::Right,
                '7' if !alt && !shift => BaseKey::Home,
                '9' if !alt && !shift => BaseKey::PageUp,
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
        MouseEventKind::ScrollLeft => MouseKind::ScrollLeft,
        MouseEventKind::ScrollRight => MouseKind::ScrollRight,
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
        for (digit, expected) in [('1', BaseKey::End), ('2', BaseKey::Down), ('3', BaseKey::PageDown), ('4', BaseKey::Left),
            ('5', BaseKey::KeypadBegin), ('6', BaseKey::Right), ('7', BaseKey::Home), ('8', BaseKey::Up), ('9', BaseKey::PageUp)] {
            let mut event = KeyEvent::new(KeyCode::Char(digit), KeyModifiers::CONTROL);
            assert_eq!(map_key(event).unwrap().base, BaseKey::Char(digit));
            event.state = KeyEventState::KEYPAD;
            assert_eq!(map_key(event).unwrap().base, expected);
            event.modifiers = KeyModifiers::empty();
            assert_eq!(map_key(event).unwrap().base, BaseKey::Char(digit));
        }
    }

    #[test]
    fn horizontal_wheel_selects_adjacent_shell_menus_through_terminal_input() {
        use crate::{input, widgets::Modal, App};
        let scratch = crate::platform::fs::TestScratchDir::new();
        let mut app = App::fresh(scratch.0.clone(), scratch.0.clone());
        app.config.use_mouse = true;
        input::on_input(&mut app, Input::Key(Key::plain(BaseKey::F(9))));
        for (kind, expected) in [(MouseEventKind::ScrollLeft, 4), (MouseEventKind::ScrollRight, 0)] {
            let event = MouseEvent { kind, column: 4, row: 0, modifiers: KeyModifiers::empty() };
            let mouse = map_mouse(event).expect("terminal horizontal wheel event");
            input::on_input(&mut app, Input::Mouse(mouse));
            assert!(matches!(app.modal.last(), Some(Modal::Menu(menu)) if menu.current == expected));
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

#[cfg(test)]
mod focus_tests {
    use super::*;
    #[test]
    fn terminal_focus_events_clear_stale_keybar_modifiers_without_running_commands() {
        let scratch = crate::platform::fs::TestScratchDir::new();
        let mut app = crate::App::fresh(scratch.0.clone(), scratch.0.clone());
        for event in [Event::FocusLost, Event::FocusGained] {
            crate::input::on_input(&mut app, Input::Key(Key::plain(BaseKey::ModifierAlt)));
            assert_eq!(app.group, crate::keys::KeyGroup::Alt);
            crate::input::on_input(&mut app, map_event(event).unwrap());
            assert_eq!(app.group, crate::keys::KeyGroup::Main);
            assert!(app.modal.is_empty());
        }
    }
}

/// While the child and UI share a foreground process group, Ctrl+C must reach
/// the child and leave the parent available to restore the terminal.
pub struct ShellInterrupt {
    #[cfg(unix)]
    previous: libc::sigaction,
}

impl ShellInterrupt {
    pub fn install() -> std::io::Result<Self> {
        #[cfg(unix)]
        {
            extern "C" fn interrupt(_: libc::c_int) {}
            // A caught signal resets to SIG_DFL at exec. SIG_IGN would also
            // disable Ctrl+C in the program we are about to launch.
            unsafe {
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = interrupt as *const () as usize;
                action.sa_flags = libc::SA_RESTART;
                libc::sigemptyset(&mut action.sa_mask);
                let mut previous = std::mem::MaybeUninit::uninit();
                if libc::sigaction(libc::SIGINT, &action, previous.as_mut_ptr()) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(Self {
                    previous: previous.assume_init(),
                })
            }
        }
        #[cfg(not(unix))]
        {
            Ok(Self {})
        }
    }
}

impl Drop for ShellInterrupt {
    fn drop(&mut self) {
        #[cfg(unix)]
        unsafe {
            libc::sigaction(libc::SIGINT, &self.previous, std::ptr::null_mut());
        }
    }
}
