//! Dialogs can be moved until just one row or column remains on screen.
use super::{BaseKey, Key, Rect};
use crate::keys::{Mouse, MouseButton, MouseKind};
use ratatui::buffer::Buffer;

type Point = (i32, i32);

#[derive(Debug, Clone, Default)]
pub(super) struct Placement {
    position: Option<Point>,
    drag: Option<Drag>,
}

#[derive(Debug, Clone, Copy)]
enum Drag {
    Keyboard {
        previous: Option<Point>,
    },
    Mouse {
        previous: Option<Point>,
        grip: Point,
    },
}

impl Placement {
    fn clamp((x, y): Point, area: Rect, frame: Rect) -> Point {
        let clamp = |value: i32, start: u16, end: u16, size: u16| {
            value.clamp(
                i32::from(start) + 1 - i32::from(size.max(1)),
                i32::from(end.saturating_sub(1)).max(i32::from(start)),
            )
        };
        (
            clamp(x, area.x, area.right(), frame.width),
            clamp(y, area.y, area.bottom(), frame.height),
        )
    }

    pub(super) fn layout(&self, area: Rect, centered: Rect) -> (Rect, Point) {
        let (x, y) = Self::clamp(
            self.position
                .unwrap_or((centered.x.into(), centered.y.into())),
            area,
            centered,
        );
        // Draw in unsigned coordinates. Only the portion extending past the screen
        // needs translation and clipping when copying to the terminal.
        let mut frame = centered;
        frame.x = x.clamp(
            area.x.into(),
            area.right().saturating_sub(frame.width).into(),
        ) as u16;
        frame.y = y.clamp(
            area.y.into(),
            area.bottom().saturating_sub(frame.height).into(),
        ) as u16;
        (frame, (x - i32::from(frame.x), y - i32::from(frame.y)))
    }

    pub(super) fn keyboard(&self) -> bool {
        matches!(self.drag, Some(Drag::Keyboard { .. }))
    }

    pub(super) fn key(&mut self, key: Key, area: Rect, frame: Rect, offset: Point) -> bool {
        let toggle = key.ctrl && !key.alt && !key.shift && key.base == BaseKey::F(5);
        let origin = (i32::from(frame.x) + offset.0, i32::from(frame.y) + offset.1);
        if self.drag.is_none() && toggle {
            self.drag = Some(Drag::Keyboard {
                previous: self.position,
            });
            self.position = Some(origin);
            return true;
        }
        let Some(Drag::Keyboard { previous }) = self.drag else {
            return false;
        };
        if key.alt || key.shift {
            return true;
        }
        let (mut x, mut y) = origin;
        match key.base {
            BaseKey::Left => x -= if key.ctrl { 10 } else { 1 },
            BaseKey::Right => x += if key.ctrl { 10 } else { 1 },
            BaseKey::Up => y -= if key.ctrl { 5 } else { 1 },
            BaseKey::Down => y += if key.ctrl { 5 } else { 1 },
            BaseKey::Home => x = x.min(area.x.into()),
            BaseKey::End => x = x.max(area.right().saturating_sub(frame.width).into()),
            BaseKey::PageUp => y = y.min(area.y.into()),
            BaseKey::PageDown => y = y.max(area.bottom().saturating_sub(frame.height).into()),
            BaseKey::Esc if !key.ctrl => {
                self.position = previous;
                self.drag = None;
                return true;
            }
            BaseKey::Enter if !key.ctrl => self.drag = None,
            BaseKey::F(5) if toggle => self.drag = None,
            _ => return true,
        }
        self.position = Some(Self::clamp((x, y), area, frame));
        true
    }

    pub(super) fn start_mouse(&mut self, mouse: Mouse, frame: Rect, offset: Point) {
        if self.drag.is_some() {
            return;
        }
        let x = i32::from(frame.x) + offset.0;
        let y = i32::from(frame.y) + offset.1;
        self.drag = Some(Drag::Mouse {
            previous: self.position,
            grip: (i32::from(mouse.x) - x, i32::from(mouse.y) - y),
        });
        self.position = Some((x, y));
    }

    pub(super) fn mouse(&mut self, mouse: Mouse, area: Rect, frame: Rect) -> bool {
        let Some(Drag::Mouse { previous, grip }) = self.drag else {
            return false;
        };
        match mouse.kind {
            MouseKind::Down(MouseButton::Left) => {
                self.drag = None;
                return false;
            }
            MouseKind::Down(MouseButton::Right) | MouseKind::Drag(MouseButton::Right) => {
                self.position = previous;
                self.drag = None;
            }
            MouseKind::Drag(MouseButton::Left) => {
                self.position = Some(Self::clamp(
                    (i32::from(mouse.x) - grip.0, i32::from(mouse.y) - grip.1),
                    area,
                    frame,
                ));
            }
            MouseKind::Up(MouseButton::Left) => self.drag = None,
            _ => {}
        }
        true
    }

    pub(super) fn resize(&mut self, area: Rect, frame: Rect) {
        self.position = self.position.map(|point| Self::clamp(point, area, frame));
    }
}

pub(super) fn local_mouse(mut mouse: Mouse, offset: Point) -> Mouse {
    mouse.x = (i32::from(mouse.x) - offset.0)
        .try_into()
        .unwrap_or(u16::MAX);
    mouse.y = (i32::from(mouse.y) - offset.1)
        .try_into()
        .unwrap_or(u16::MAX);
    mouse
}

pub(super) fn copy_visible(source: &Buffer, rect: Rect, target: &mut Buffer, offset: Point) {
    for y in rect.top()..rect.bottom() {
        for x in rect.left()..rect.right() {
            let (Ok(dest_x), Ok(dest_y)) = (
                u16::try_from(i32::from(x) + offset.0),
                u16::try_from(i32::from(y) + offset.1),
            ) else {
                continue;
            };
            if let Some(cell) = target.cell_mut((dest_x, dest_y)) {
                *cell = source[(x, y)].clone();
            }
        }
    }
}
