//! Copy a rectangular or stream selection from a frozen terminal frame.
use crate::{
    keys::{BaseKey, Input, MouseButton, MouseKind},
    App,
};
use ratatui::{buffer::Buffer, layout::Rect, style::Modifier};
use unicode_width::UnicodeWidthStr;

type Point = (u16, u16);
#[derive(Clone, Debug)]
pub(crate) struct Grabber {
    frame: Buffer,
    cursor: Point,
    anchor: Option<Point>,
    stream: bool,
}
impl Grabber {
    fn open(app: &App) -> Self {
        let area = Rect::new(0, 0, app.cols.max(1), app.rows.max(1));
        let mut frame = Buffer::empty(area);
        crate::draw::render(app, area, &mut frame);
        Self {
            frame,
            cursor: (0, 0),
            anchor: None,
            stream: false,
        }
    }
    fn selected(&self, x: u16, y: u16) -> bool {
        let Some((a, b)) = self.anchor else {
            return false;
        };
        let (c, d) = self.cursor;
        if self.stream {
            ((b, a).min((d, c))..=(b, a).max((d, c))).contains(&(y, x))
        } else {
            (a.min(c)..=a.max(c)).contains(&x) && (b.min(d)..=b.max(d)).contains(&y)
        }
    }
    pub(crate) fn paint(&self, buf: &mut Buffer) {
        let area = buf.area.intersection(self.frame.area);
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                let cell = &mut buf[(x, y)];
                cell.clone_from(&self.frame[(x, y)]);
                if self.selected(x, y) || (x, y) == self.cursor {
                    cell.modifier.insert(Modifier::REVERSED);
                }
            }
        }
    }
    fn text(&self) -> String {
        let mut lines = Vec::new();
        for y in 0..self.frame.area.height {
            let mut line = String::new();
            let mut any = false;
            let mut x = 0;
            while x < self.frame.area.width {
                let sym = self.frame[(x, y)].symbol();
                if self.selected(x, y) {
                    any = true;
                    line.push_str(sym);
                }
                x += sym.width().max(1) as u16;
            }
            if any {
                lines.push(line.trim_end().to_owned());
            }
        }
        lines.join("\n")
    }
    fn copy(&self, append: bool) -> std::io::Result<()> {
        if self.anchor.is_none() {
            return Ok(());
        }
        let mut text = if append {
            crate::platform::clipboard::get_text().unwrap_or_default()
        } else {
            String::new()
        };
        text.push_str(&self.text());
        crate::platform::clipboard::set_text(&text)
    }
}
pub(crate) fn handle(app: &mut App, input: &Input) -> bool {
    if app.grabber.is_none() {
        if matches!(input,Input::Key(k) if k.base==BaseKey::Insert && k.alt && !k.ctrl && !k.shift)
        {
            app.grabber = Some(Grabber::open(app));
            return true;
        }
        return false;
    }
    let grab = app.grabber.as_mut().unwrap();
    let last = (grab.frame.area.width - 1, grab.frame.area.height - 1);
    let mut copy = None;
    match input {
        Input::Key(k) => match k.base {
            BaseKey::Esc | BaseKey::F(10) => app.grabber = None,
            BaseKey::Enter => copy = Some(false),
            BaseKey::Insert if k.ctrl => copy = Some(false),
            BaseKey::Char('+') if k.ctrl => copy = Some(true),
            BaseKey::Char('u' | 'U') if k.ctrl => grab.anchor = None,
            BaseKey::Char('a' | 'A') if k.ctrl => {
                grab.anchor = Some((0, 0));
                grab.cursor = last;
            }
            BaseKey::Char(' ') => grab.stream = !grab.stream,
            base @ (BaseKey::Left
            | BaseKey::Right
            | BaseKey::Up
            | BaseKey::Down
            | BaseKey::Home
            | BaseKey::End
            | BaseKey::PageUp
            | BaseKey::PageDown) => {
                let shift = |p: Point| {
                    let (x, y) = p;
                    let dx = if k.ctrl { 10 } else { 1 };
                    let dy = if k.ctrl { 5 } else { 1 };
                    match base {
                        BaseKey::Left => (x.saturating_sub(dx), y),
                        BaseKey::Right => (x.saturating_add(dx).min(last.0), y),
                        BaseKey::Up => (x, y.saturating_sub(dy)),
                        BaseKey::Down => (x, y.saturating_add(dy).min(last.1)),
                        BaseKey::Home => (0, if k.ctrl { 0 } else { y }),
                        BaseKey::End => (last.0, if k.ctrl { last.1 } else { y }),
                        BaseKey::PageUp => (x, 0),
                        _ => (x, last.1),
                    }
                };
                if k.shift {
                    grab.anchor.get_or_insert(grab.cursor);
                }
                if k.alt && !k.shift {
                    grab.anchor = grab.anchor.map(shift);
                }
                grab.cursor = shift(grab.cursor);
            }
            _ => {}
        },
        Input::Mouse(m) => {
            let pos = (m.x.min(last.0), m.y.min(last.1));
            match m.kind {
                MouseKind::Down(MouseButton::Left) => {
                    grab.anchor = Some(pos);
                    grab.cursor = pos;
                }
                MouseKind::Drag(MouseButton::Left) => grab.cursor = pos,
                MouseKind::Down(MouseButton::Right) => copy = Some(false),
                _ => {}
            }
        }
        Input::Resize(..) => {
            app.grabber = None;
            return false;
        }
        _ => {}
    }
    if let Some(append) = copy {
        let grab = app.grabber.take().unwrap();
        if let Err(e) = grab.copy(append) {
            crate::actions::warn(app, "Clipboard", &e.to_string());
        }
    }
    true
}
