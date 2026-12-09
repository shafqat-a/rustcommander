use super::*;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Capture {
    Arrow {
        side: SideId,
        step: isize,
        next: Instant,
    },
    Thumb(SideId),
}

pub fn poll(app: &mut App, now: Instant) -> bool {
    let Some(Capture::Arrow { side, step, next }) = app.file_scroll else {
        return false;
    };
    if !app.modal.is_empty()
        || app.active != side
        || app.side(side).view != PanelView::Files
        || !app.side(side).visible
        || !app.config.panel.scrollbar
    {
        app.file_scroll = None;
        return false;
    }
    if now >= next {
        app.side_mut(side).files.move_by(step);
        ensure_file_visible(app, side);
        app.file_scroll = Some(Capture::Arrow {
            side,
            step,
            next: now + Duration::from_millis(80),
        });
    }
    true
}

pub(super) fn input(
    app: &mut App,
    mouse: Mouse,
    regions: &draw::Regions,
    hit: Option<(SideId, Rect)>,
) -> bool {
    let (side, rect) = match (mouse.kind, app.file_scroll) {
        (MouseKind::Drag(MouseButton::Left), Some(Capture::Thumb(side))) => {
            let Some(rect) = regions.panel(side) else {
                return false;
            };
            (side, rect)
        }
        (MouseKind::Drag(MouseButton::Left), Some(Capture::Arrow { .. })) => return true,
        (MouseKind::Down(MouseButton::Left), _) => {
            let Some((side, rect)) = hit else {
                return false;
            };
            if app.side(side).view != PanelView::Files
                || !app.config.panel.scrollbar
                || mouse.x + 1 != rect.right()
            {
                return false;
            }
            (side, rect)
        }
        _ => return false,
    };
    let top = draw::file_first_row(rect, &app.config.panel);
    let rows = draw::file_rows(rect, &app.config.panel);
    let count = app.side(side).files.len_view();
    if rows < 2 || count == 0 {
        return false;
    }
    let row = usize::from(mouse.y.saturating_sub(top));
    if mouse.kind == MouseKind::Down(MouseButton::Left) {
        if mouse.y < top || row >= rows {
            return false;
        }
        app.active = side;
        if row == 0 || row + 1 == rows {
            let step = if row == 0 { -1 } else { 1 };
            app.side_mut(side).files.move_by(step);
            app.file_scroll = Some(Capture::Arrow {
                side,
                step,
                next: Instant::now() + Duration::from_millis(350),
            });
            ensure_file_visible(app, side);
            return true;
        }
        app.file_scroll = Some(Capture::Thumb(side));
    }
    if rows > 2 {
        app.side_mut(side).files.cursor = (count - 1) * row.min(rows - 2) / (rows - 2);
        ensure_file_visible(app, side);
    }
    true
}
