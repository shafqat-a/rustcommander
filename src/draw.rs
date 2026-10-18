//! Paint the Far screen: panels, command line, key bar, menus, dialogs, viewer, editor.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use unicode_width::UnicodeWidthStr;

use crate::filelist::{view_mode, Col, FileList};
use crate::helptext::Topic;
use crate::interf::{self, pad_fit, truncate};
use crate::keys::{group_labels, KeyArea};
use crate::palette::Palette;
use crate::platform::chrono;
use crate::state::{App, PanelView, Screen, Side, SideId};
use crate::widgets::{field_focusable, Field, Form, HMenu, Message, Modal, VMenu};

pub struct Regions {
    pub left: Option<Rect>,
    pub right: Option<Rect>,
    pub cmd: Rect,
    pub keybar: Option<Rect>,
}

pub fn layout(app: &App, area: Rect) -> Regions {
    let key_h = if app.config.show_keybar && area.height > 3 {
        1
    } else {
        0
    };
    let cmd_y = area.height.saturating_sub(key_h + 1);
    let gap = app.gap.min(cmd_y.saturating_sub(4));
    let panel_bottom = cmd_y.saturating_sub(gap);
    let panel_h = panel_bottom;
    let left_w = if app.left.visible && app.right.visible {
        ((area.width as u32 * app.split as u32) / 100) as u16
    } else if app.left.visible {
        area.width
    } else {
        0
    };
    let left_w = if app.left.visible && app.right.visible {
        left_w.clamp(8, area.width.saturating_sub(8))
    } else {
        left_w
    };
    let left = if app.left.visible && panel_h > 0 && left_w > 0 {
        Some(Rect {
            x: area.x,
            y: area.y,
            width: left_w,
            height: panel_h,
        })
    } else {
        None
    };
    let right = if app.right.visible && panel_h > 0 && left_w < area.width {
        Some(Rect {
            x: area.x + left_w,
            y: area.y,
            width: area.width - left_w,
            height: panel_h,
        })
    } else {
        None
    };
    Regions {
        left,
        right,
        cmd: Rect {
            x: area.x,
            y: area.y + cmd_y,
            width: area.width,
            height: 1,
        },
        keybar: if key_h == 1 {
            Some(Rect {
                x: area.x,
                y: area.y + area.height - 1,
                width: area.width,
                height: 1,
            })
        } else {
            None
        },
    }
}

pub fn render(app: &App, area: Rect, buf: &mut Buffer) {
    let pal = app.config.palette();
    interf::fill(buf, area, pal.panel);
    if area.width < 20 || area.height < 6 {
        interf::put_clip(
            buf,
            area.x,
            area.y,
            area.width,
            "Terminal too small",
            pal.panel,
        );
        return;
    }
    let regions = layout(app, area);
    if let Some(rect) = regions.left {
        draw_side(app, &app.left, SideId::Left, rect, buf, &pal);
    }
    if let Some(rect) = regions.right {
        draw_side(app, &app.right, SideId::Right, rect, buf, &pal);
    }
    if regions.left.is_none() && regions.right.is_none() {
        interf::put_clip(
            buf,
            1,
            1,
            area.width.saturating_sub(2),
            "Panels are hidden. Ctrl+O shows them.",
            pal.panel,
        );
    }
    draw_cmdline(app, regions.cmd, buf, &pal);
    if let Some(bar) = regions.keybar {
        draw_keybar(app, bar, buf, &pal);
    }
    if app.config.show_clock {
        let text = chrono::format_clock(std::time::SystemTime::now());
        let x = area.width.saturating_sub(text.len() as u16 + 1);
        interf::put(buf, x, area.y, &text, pal.clock);
    }
    if !app.fast.is_empty() {
        let text = format!(" Search: {} ", app.fast);
        interf::put(buf, 2, area.y, &text, pal.panel_title_sel);
    }
    let screen_area = Rect {
        x: area.x,
        y: area.y,
        width: area.width,
        height: regions.cmd.y.saturating_sub(area.y),
    };
    match app.screens.last() {
        Some(Screen::Viewer(v)) => draw_viewer(v, screen_area, buf, &pal),
        Some(Screen::Editor(e)) => draw_editor(e, screen_area, buf, &pal),
        Some(Screen::Help(h)) => draw_help(h, screen_area, buf, &pal),
        Some(Screen::Find(f)) => draw_find(f, screen_area, buf, &pal),
        None => {}
    }
    if let Some(job) = &app.job {
        if !job.paused() {
            draw_job(job.title(), &job.line(), area, buf, &pal);
        }
    }
    for modal in &app.modal {
        match modal {
            Modal::Menu(menu) => draw_hmenu(menu, area, buf, &pal),
            Modal::List(menu) => draw_vmenu(menu, area, buf, &pal),
            Modal::Form(form) => draw_form(form, area, buf, &pal),
            Modal::Ask(msg) => draw_message(msg, area, buf, &pal),
        }
    }
}

fn draw_side(app: &App, side: &Side, id: SideId, rect: Rect, buf: &mut Buffer, pal: &Palette) {
    let active = app.active == id;
    let border = if active {
        pal.panel_box_sel
    } else {
        pal.panel_box
    };
    interf::fill(buf, rect, pal.panel);
    interf::box_double(buf, rect, border);
    let title = match side.view {
        PanelView::Files => side.files.place.title(),
        PanelView::Info => "Information".into(),
        PanelView::Tree => "Tree".into(),
        PanelView::Quick => "Quick view".into(),
        PanelView::Procs => "Processes".into(),
    };
    let title_style = if active {
        pal.panel_title_sel
    } else {
        pal.panel_title
    };
    interf::title_on_top(
        buf,
        rect,
        &truncate(&title, rect.width.saturating_sub(4) as usize),
        title_style,
    );
    match side.view {
        PanelView::Files => draw_files(&side.files, rect, active,
            if app.config.panel.highlight { &app.config.highlights } else { &[] }, buf, pal),
        PanelView::Info => draw_info(app, id, rect, buf, pal),
        PanelView::Tree => draw_tree(side, rect, buf, pal),
        PanelView::Quick => draw_quick(app, id, rect, buf, pal),
        PanelView::Procs => draw_procs(side, rect, buf, pal),
    }
}

fn draw_files(
    list: &FileList,
    rect: Rect,
    active: bool,
    rules: &[crate::config::HighlightRule],
    buf: &mut Buffer,
    pal: &Palette,
) {
    if rect.height < 5 || rect.width < 6 {
        return;
    }
    let mode = view_mode(list.mode);
    let highlight_now = chrono::now();
    let inner_w = rect.width.saturating_sub(2) as usize;
    let rows = rect.height.saturating_sub(4) as usize;
    let header_y = rect.y + 1;
    if mode.name_columns <= 1 {
        draw_headers(list, mode.columns, rect.x + 1, header_y, inner_w, buf, pal);
    } else {
        let col_w = inner_w / mode.name_columns as usize;
        for i in 0..mode.name_columns as usize {
            interf::put_clip(
                buf,
                rect.x + 1 + (i * col_w) as u16,
                header_y,
                col_w as u16,
                "Name",
                pal.panel_col,
            );
        }
    }
    let mut list_scroll = list.scroll;
    let _ = &mut list_scroll;
    if mode.name_columns <= 1 {
        for row in 0..rows {
            let idx = list.scroll + row;
            if idx >= list.view.len() {
                break;
            }
            let entry = &list.entries[list.view[idx]];
            let y = rect.y + 2 + row as u16;
            let current = active && idx == list.cursor;
            draw_row_at(
                list,
                entry,
                mode.columns,
                rect.x + 1,
                y,
                inner_w,
                current,
                rules,
                buf,
                pal,
                highlight_now,
            );
        }
    } else {
        let col_w = inner_w / mode.name_columns as usize;
        let cols = mode.name_columns as usize;
        for col in 0..cols {
            for row in 0..rows {
                let idx = list.scroll + col * rows + row;
                if idx >= list.view.len() {
                    break;
                }
                let entry = &list.entries[list.view[idx]];
                let y = rect.y + 2 + row as u16;
                let x = rect.x + 1 + (col * col_w) as u16;
                let current = active && idx == list.cursor;
                let resolved = crate::hilight::resolve_row(entry, current, rules, pal, highlight_now);
                let name = list.cell_text(entry, Col::Name);
                draw_name(buf, x, y, col_w.saturating_sub(1), &name, &resolved);
            }
        }
    }
    let (files, bytes, sel_n, sel_b) = list.counts();
    let y = rect.y + rect.height - 2;
    interf::hline_single(
        buf,
        rect.x + 1,
        y,
        rect.width.saturating_sub(2),
        pal.panel_box,
    );
    let total = format!(" {} bytes  {} files ", interf::thousands(bytes), files);
    interf::put_clip(
        buf,
        rect.x + 1,
        y,
        rect.width.saturating_sub(2),
        &total,
        pal.panel_total,
    );
    if sel_n > 0 {
        let sel = format!(" {}  {} ", sel_n, interf::thousands(sel_b));
        let w = UnicodeWidthStr::width(sel.as_str()) as u16;
        let x = rect.x + rect.width.saturating_sub(w + 2);
        interf::put_clip(buf, x, y, w, &sel, pal.panel_sel_info);
    }
    if let Some(err) = &list.error {
        interf::put_clip(
            buf,
            rect.x + 1,
            rect.y + 2,
            rect.width.saturating_sub(2),
            err,
            pal.panel_sel,
        );
    }
}

fn draw_headers(
    list: &FileList,
    cols: &[Col],
    x: u16,
    y: u16,
    width: usize,
    buf: &mut Buffer,
    pal: &Palette,
) {
    let widths = col_widths(cols, width);
    let mut at = x;
    for (col, w) in cols.iter().zip(widths) {
        let mut title = col.header().to_string();
        if sort_col(list) == Some(*col) {
            title.push(if list.opt.reverse { '↑' } else { '↓' });
        }
        interf::put_clip(
            buf,
            at,
            y,
            w as u16,
            &pad_fit(&title, w, false),
            pal.panel_col,
        );
        at = at.saturating_add(w as u16);
    }
}

#[cfg(test)]
fn draw_row(
    list: &FileList,
    entry: &crate::filelist::Entry,
    cols: &[Col],
    x: u16,
    y: u16,
    width: usize,
    current: bool,
    rules: &[crate::config::HighlightRule],
    buf: &mut Buffer,
    pal: &Palette,
) {
    draw_row_at(list, entry, cols, x, y, width, current, rules, buf, pal, chrono::now());
}

fn draw_row_at(
    list: &FileList,
    entry: &crate::filelist::Entry,
    cols: &[Col],
    x: u16,
    y: u16,
    width: usize,
    current: bool,
    rules: &[crate::config::HighlightRule],
    buf: &mut Buffer,
    pal: &Palette,
    now: std::time::SystemTime,
) {
    let widths = col_widths(cols, width);
    let mut at = x;
    let resolved = crate::hilight::resolve_row(entry, current, rules, pal, now);
    for (col, w) in cols.iter().zip(widths) {
        let text = list.cell_text(entry, *col);
        if *col == Col::Name {
            draw_name(buf, at, y, w, &text, &resolved);
            at = at.saturating_add(w as u16);
            continue;
        }
        let right = !matches!(col, Col::Name | Col::Desc | Col::Owner | Col::Links);
        interf::put_clip(buf, at, y, w as u16, &pad_fit(&text, w, right), resolved.file_style);
        at = at.saturating_add(w as u16);
    }
}

fn draw_name(buf: &mut Buffer, x: u16, y: u16, width: usize, name: &str,
    resolved: &crate::hilight::ResolvedRow) {
    let mark_width = UnicodeWidthStr::width(resolved.mark.as_str());
    if mark_width > 0 {
        let painted = mark_width.min(width);
        interf::put_clip(buf, x, y, painted as u16, &resolved.mark, resolved.mark_style);
        if painted < width {
            interf::put_clip(buf, x + painted as u16, y, (width - painted) as u16,
                &pad_fit(name, width - painted, false), resolved.file_style);
        }
    } else {
        interf::put_clip(buf, x, y, width as u16, &pad_fit(name, width, false), resolved.file_style);
    }
}

fn sort_col(list: &FileList) -> Option<Col> {
    use crate::config::SortBy;
    match list.opt.sort {
        SortBy::Name | SortBy::NameOnly | SortBy::Ext | SortBy::Unsorted | SortBy::Description | SortBy::Links | SortBy::Streams | SortBy::StreamsSize => Some(Col::Name),
        SortBy::Size | SortBy::Allocation => Some(Col::Size),
        SortBy::Write | SortBy::Change => Some(Col::Write),
        SortBy::Create => Some(Col::Create),
        SortBy::Access => Some(Col::Access),
        SortBy::Owner => Some(Col::Owner),
    }
}

fn col_widths(cols: &[Col], width: usize) -> Vec<usize> {
    if cols.is_empty() {
        return Vec::new();
    }
    let mut fixed = 0;
    for col in cols.iter().skip(1) {
        fixed += match col {
            Col::Size | Col::Alloc => 10,
            Col::Write | Col::Create | Col::Access => 15,
            Col::Attr => 12,
            Col::Owner => 12,
            Col::Links => 16,
            Col::Desc => 0,
            Col::Name => 10,
        };
    }
    let name = width.saturating_sub(fixed).max(8);
    let mut out = vec![name];
    let mut used = name;
    for (i, col) in cols.iter().enumerate().skip(1) {
        let w = if i + 1 == cols.len() {
            width.saturating_sub(used)
        } else {
            match col {
                Col::Size | Col::Alloc => 10,
                Col::Write | Col::Create | Col::Access => 15,
                Col::Attr => 12,
                Col::Owner => 12,
                Col::Links => 16,
                _ => 10,
            }
        };
        out.push(w);
        used += w;
    }
    out
}

fn draw_info(app: &App, id: SideId, rect: Rect, buf: &mut Buffer, pal: &Palette) {
    let other = app.side(id.other());
    let entry = other.files.current();
    let mut lines = Vec::new();
    if let Some(e) = entry {
        lines.push(e.info.name.clone());
        lines.push(if e.info.is_dir {
            "Folder".into()
        } else {
            format!("{} bytes", interf::thousands(e.info.size))
        });
        lines.push(crate::platform::security::summary(&e.info.attributes));
        if !e.info.attributes.owner.is_empty() {
            lines.push(format!("Owner {}", e.info.attributes.owner));
        }
        lines.push(chrono::format_stamp(e.info.written));
        if let Some(t) = &e.info.link_target {
            lines.push(format!("-> {t}"));
        }
        if !e.description.is_empty() {
            lines.push(e.description.clone());
        }
    }
    if let Some(dir) = crate::state::fs_dir(&app.side(id).files) {
        if let Some((total, free)) = crate::platform::fs::disk_space(&dir) {
            lines.push(format!(
                "Free {} / {}",
                interf::thousands(free),
                interf::thousands(total)
            ));
        }
    }
    paint_lines(&lines, rect, app.side(id).info_scroll, buf, pal.panel);
}

fn draw_quick(app: &App, id: SideId, rect: Rect, buf: &mut Buffer, pal: &Palette) {
    let Some(entry) = app.side(id.other()).files.current() else {
        return;
    };
    if entry.is_up || entry.info.is_dir || entry.inner.is_some() {
        paint_lines(&["(no preview)".into()], rect, 0, buf, pal.panel);
        return;
    }
    let bytes = crate::platform::fs::read_bytes_at(&entry.info.path, 0, 4096).unwrap_or_default();
    if bytes.iter().take(200).any(|b| *b == 0) {
        paint_lines(
            &["Binary file".into(), format!("{} bytes", entry.info.size)],
            rect,
            0,
            buf,
            pal.panel,
        );
        return;
    }
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    paint_lines(&lines, rect, app.side(id).quick_scroll, buf, pal.panel);
}

fn draw_tree(side: &Side, rect: Rect, buf: &mut Buffer, pal: &Palette) {
    let rows = rect.height.saturating_sub(3) as usize;
    for (i, row) in side
        .tree
        .rows
        .iter()
        .skip(side.tree.scroll)
        .take(rows)
        .enumerate()
    {
        let y = rect.y + 1 + i as u16;
        let current = side.tree.scroll + i == side.tree.cursor;
        let style = if current { pal.panel_cursor } else { pal.dir };
        let mark = if row.expanded { "− " } else { "+ " };
        let indent = " ".repeat(row.depth.min(8));
        let text = format!("{indent}{mark}{}", row.name);
        interf::put_clip(
            buf,
            rect.x + 1,
            y,
            rect.width.saturating_sub(2),
            &text,
            style,
        );
    }
}

fn draw_procs(side: &Side, rect: Rect, buf: &mut Buffer, pal: &Palette) {
    interf::put_clip(
        buf,
        rect.x + 1,
        rect.y + 1,
        rect.width.saturating_sub(2),
        "PID     Memory      Name",
        pal.panel_col,
    );
    let rows = rect.height.saturating_sub(4) as usize;
    for (i, proc) in side
        .procs
        .rows
        .iter()
        .skip(side.procs.scroll)
        .take(rows)
        .enumerate()
    {
        let y = rect.y + 2 + i as u16;
        let current = side.procs.scroll + i == side.procs.cursor;
        let style = if current { pal.panel_cursor } else { pal.panel };
        let text = format!(
            "{:<7} {:<11} {}",
            proc.pid,
            interf::thousands(proc.memory),
            proc.name
        );
        interf::put_clip(
            buf,
            rect.x + 1,
            y,
            rect.width.saturating_sub(2),
            &text,
            style,
        );
    }
}

fn paint_lines(lines: &[String], rect: Rect, scroll: usize, buf: &mut Buffer, style: Style) {
    let rows = rect.height.saturating_sub(2) as usize;
    for (i, line) in lines.iter().skip(scroll).take(rows).enumerate() {
        interf::put_clip(
            buf,
            rect.x + 1,
            rect.y + 1 + i as u16,
            rect.width.saturating_sub(2),
            line,
            style,
        );
    }
}

fn draw_cmdline(app: &App, rect: Rect, buf: &mut Buffer, pal: &Palette) {
    interf::fill(buf, rect, pal.cmdline);
    let prompt = app.config.cmdline.prompt(&app.work_dir());
    interf::put_clip(buf, rect.x, rect.y, rect.width, &prompt, pal.cmdline);
    let px = UnicodeWidthStr::width(prompt.as_str()) as u16;
    let x = rect.x + px;
    let room = rect.width.saturating_sub(px);
    interf::put_clip(buf, x, rect.y, room, &app.cmdline.text, pal.cmdline);
    let before: String = app.cmdline.text.chars().take(app.cmdline.cursor).collect();
    let cx = x + UnicodeWidthStr::width(before.as_str()) as u16;
    if cx < rect.x + rect.width {
        let ch: String = app
            .cmdline
            .text
            .chars()
            .nth(app.cmdline.cursor)
            .map(|c| c.to_string())
            .unwrap_or_else(|| " ".into());
        interf::put(buf, cx, rect.y, &ch, pal.cmdline_sel);
    }
}

fn draw_keybar(app: &App, rect: Rect, buf: &mut Buffer, pal: &Palette) {
    interf::fill(buf, rect, pal.key_bg);
    let area = match app.screens.last() {
        Some(Screen::Viewer(_)) => KeyArea::Viewer,
        Some(Screen::Editor(_)) => KeyArea::Editor,
        Some(Screen::Help(_)) => KeyArea::Help,
        _ => KeyArea::Shell,
    };
    let labels = group_labels(area, app.group);
    let slot = (rect.width / 12).max(1);
    for i in 0..12 {
        let x = rect.x + i as u16 * slot;
        let num = format!("{}", i + 1);
        interf::put(buf, x, rect.y, &num, pal.key_num);
        let name = labels[i];
        interf::put_clip(
            buf,
            x + num.len() as u16,
            rect.y,
            slot.saturating_sub(num.len() as u16),
            name,
            pal.key_text,
        );
    }
}

fn draw_viewer(v: &crate::viewer::Viewer, area: Rect, buf: &mut Buffer, pal: &Palette) {
    interf::fill(buf, area, pal.viewer);
    interf::box_single(buf, area, pal.viewer_status);
    interf::title_on_top(buf, area, &v.title(), pal.viewer_status);
    let rows = area.height.saturating_sub(3) as usize;
    if v.hex {
        for (i, line) in v.hex_lines(rows).iter().enumerate() {
            interf::put_clip(
                buf,
                area.x + 1,
                area.y + 1 + i as u16,
                area.width.saturating_sub(2),
                line,
                pal.viewer,
            );
        }
    } else {
        let width = area.width.saturating_sub(2) as usize;
        for (i, line) in v.lines.iter().skip(v.top).take(rows).enumerate() {
            let shown: String = line.chars().skip(v.left).collect();
            let shown = if v.wrap {
                truncate(&shown, width)
            } else {
                shown
            };
            interf::put_clip(
                buf,
                area.x + 1,
                area.y + 1 + i as u16,
                area.width.saturating_sub(2),
                &shown,
                pal.viewer,
            );
        }
    }
    let status = format!(
        " {}  {} bytes  {} {} ",
        if v.hex { "Hex" } else { "Text" },
        v.size,
        v.encoding.label(),
        if v.truncated { "truncated" } else { "" }
    );
    interf::put_clip(
        buf,
        area.x + 1,
        area.y + area.height - 1,
        area.width.saturating_sub(2),
        &status,
        pal.viewer_status,
    );
}

fn draw_editor(e: &crate::editor::Editor, area: Rect, buf: &mut Buffer, pal: &Palette) {
    interf::fill(buf, area, pal.editor);
    interf::box_single(buf, area, pal.editor_status);
    interf::title_on_top(buf, area, &e.title(), pal.editor_status);
    let rows = area.height.saturating_sub(3) as usize;
    let gutter = 6u16;
    for (i, line) in e.lines.iter().skip(e.top).take(rows).enumerate() {
        let y = area.y + 1 + i as u16;
        let num = format!("{:>4} ", e.top + i + 1);
        interf::put_clip(buf, area.x + 1, y, gutter, &num, pal.editor_ln);
        interf::put_clip(
            buf,
            area.x + 1 + gutter,
            y,
            area.width.saturating_sub(gutter + 2),
            line,
            pal.editor,
        );
    }
    let status = format!(
        " Line {}  Col {}  {}",
        e.row + 1,
        e.col + 1,
        if e.dirty { "Modified" } else { " " }
    );
    interf::put_clip(
        buf,
        area.x + 1,
        area.y + area.height - 1,
        area.width.saturating_sub(2),
        &status,
        pal.editor_status,
    );
}

fn draw_help(h: &crate::helptext::Help, area: Rect, buf: &mut Buffer, pal: &Palette) {
    interf::fill(buf, area, pal.help);
    interf::box_single(buf, area, pal.help_topic);
    let topic = h.current();
    interf::title_on_top(buf, area, topic.title(), pal.help_topic);
    let body: Vec<String> = topic.body().lines().map(|s| s.to_string()).collect();
    let rows = area.height.saturating_sub(4) as usize;
    for (i, line) in body.iter().skip(h.scroll).take(rows).enumerate() {
        interf::put_clip(
            buf,
            area.x + 2,
            area.y + 2 + i as u16,
            area.width.saturating_sub(4),
            line,
            pal.help,
        );
    }
    let mut x = area.x + 2;
    for (i, t) in Topic::all().iter().enumerate() {
        let style = if i == h.topic {
            pal.help_topic_sel
        } else {
            pal.help_topic
        };
        let label = format!(" {} ", t.title());
        interf::put(buf, x, area.y + area.height - 2, &label, style);
        x += label.len() as u16 + 1;
        if x + 8 > area.x + area.width {
            break;
        }
    }
}

fn draw_find(f: &crate::findfile::FindSession, area: Rect, buf: &mut Buffer, pal: &Palette) {
    interf::fill(buf, area, pal.panel);
    interf::box_double(buf, area, pal.panel_box_sel);
    let title = if f.scanning {
        format!("Find  {} hits  {}", f.hits.len(), f.current)
    } else {
        format!("Find  {} hits", f.hits.len())
    };
    interf::title_on_top(
        buf,
        area,
        &truncate(&title, area.width.saturating_sub(4) as usize),
        pal.panel_title_sel,
    );
    let rows = area.height.saturating_sub(3) as usize;
    for (i, hit) in f.hits.iter().skip(f.scroll).take(rows).enumerate() {
        let y = area.y + 1 + i as u16;
        let current = f.scroll + i == f.cursor;
        let style = if current { pal.panel_cursor } else { pal.panel };
        let text = format!("{}  {}", hit.name, crate::platform::path::display(&hit.dir));
        interf::put_clip(
            buf,
            area.x + 1,
            y,
            area.width.saturating_sub(2),
            &text,
            style,
        );
    }
}

fn draw_job(title: &str, line: &str, area: Rect, buf: &mut Buffer, pal: &Palette) {
    let rect = interf::center(area, 56.min(area.width), 5.min(area.height));
    interf::fill(buf, rect, pal.dialog);
    interf::box_single(buf, rect, pal.dialog_box);
    interf::title_on_top(buf, rect, title, pal.dialog);
    interf::put_clip(
        buf,
        rect.x + 2,
        rect.y + 2,
        rect.width.saturating_sub(4),
        line,
        pal.dialog,
    );
}

fn draw_hmenu(menu: &HMenu, area: Rect, buf: &mut Buffer, pal: &Palette) {
    interf::fill(
        buf,
        Rect {
            x: area.x,
            y: area.y,
            width: area.width,
            height: 1,
        },
        pal.hmenu,
    );
    let mut x = area.x + 1;
    for (i, tab) in menu.tabs.iter().enumerate() {
        let style = if i == menu.current {
            pal.hmenu_sel
        } else {
            pal.hmenu
        };
        let hot = if i == menu.current {
            pal.hmenu_hot_sel
        } else {
            pal.hmenu_hot
        };
        let label = format!(" {} ", tab.title);
        let drawn = interf::put_hotkey(buf, x, area.y, 40, &label, style, hot);
        x = drawn + 1;
    }
    let Some(tab) = menu.tabs.get(menu.current) else {
        return;
    };
    let mut width = 24u16;
    for item in &tab.items {
        let w = UnicodeWidthStr::width(item.label.as_str())
            + UnicodeWidthStr::width(item.accel.as_str())
            + 6;
        width = width.max(w as u16);
    }
    width = width.min(area.width.saturating_sub(2));
    let height = (tab.items.len() as u16 + 2).min(area.height.saturating_sub(2));
    let dx = (menu.current as u16 * 12).min(area.width.saturating_sub(width));
    let rect = Rect {
        x: area.x + dx,
        y: area.y + 1,
        width,
        height,
    };
    interf::fill(buf, rect, pal.hmenu);
    interf::box_single(buf, rect, pal.menu_box);
    for (i, item) in tab
        .items
        .iter()
        .take(height.saturating_sub(2) as usize)
        .enumerate()
    {
        let y = rect.y + 1 + i as u16;
        if item.separator {
            interf::hline_single(
                buf,
                rect.x + 1,
                y,
                rect.width.saturating_sub(2),
                pal.menu_box,
            );
            continue;
        }
        let selected = i == tab.cursor;
        let style = if selected { pal.hmenu_sel } else { pal.hmenu };
        let hot = if selected {
            pal.hmenu_hot_sel
        } else {
            pal.hmenu_hot
        };
        let mark = if item.checked { "√ " } else { "  " };
        interf::put(buf, rect.x + 1, y, mark, style);
        interf::put_hotkey(
            buf,
            rect.x + 3,
            y,
            rect.width.saturating_sub(6),
            &item.label,
            style,
            hot,
        );
        if !item.accel.is_empty() {
            let aw = UnicodeWidthStr::width(item.accel.as_str()) as u16;
            interf::put(buf, rect.x + rect.width - aw - 1, y, &item.accel, style);
        }
    }
}

fn draw_vmenu(menu: &VMenu, area: Rect, buf: &mut Buffer, pal: &Palette) {
    let shown: Vec<_> = menu.items.iter().filter(|item| !item.hidden).collect();
    let mut width = UnicodeWidthStr::width(menu.title.as_str()) as u16 + 4;
    for item in &shown {
        let w = UnicodeWidthStr::width(item.label.as_str())
            + UnicodeWidthStr::width(item.accel.as_str())
            + 6;
        width = width.max(w as u16);
    }
    width = width.clamp(20, area.width.saturating_sub(2));
    let height = (shown.len() as u16 + 2).clamp(3, area.height.saturating_sub(2));
    let rect = interf::center(area, width, height);
    interf::fill(buf, rect, pal.hmenu);
    interf::box_single(buf, rect, pal.menu_box);
    interf::title_on_top(buf, rect, &menu.title, pal.menu_title);
    let rows = rect.height.saturating_sub(2) as usize;
    let visible_cursor = menu
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| !item.hidden)
        .position(|(index, _)| index == menu.cursor);
    for (i, item) in shown.iter().skip(menu.scroll).take(rows).enumerate() {
        let y = rect.y + 1 + i as u16;
        if item.separator {
            interf::hline_single(
                buf,
                rect.x + 1,
                y,
                rect.width.saturating_sub(2),
                pal.menu_box,
            );
            continue;
        }
        let selected = visible_cursor == Some(menu.scroll + i);
        let style = if item.disabled {
            pal.dialog_disabled
        } else if selected {
            pal.hmenu_sel
        } else {
            pal.hmenu
        };
        let hot = if selected {
            pal.hmenu_hot_sel
        } else {
            pal.hmenu_hot
        };
        let mark = if item.checked { "√" } else { " " };
        interf::put(buf, rect.x + 1, y, mark, style);
        interf::put_hotkey(
            buf,
            rect.x + 3,
            y,
            rect.width.saturating_sub(4),
            &item.label,
            style,
            hot,
        );
    }
}

fn draw_form(form: &Form, area: Rect, buf: &mut Buffer, pal: &Palette) {
    let height = (form.fields.len() as u16 + 4).min(area.height.saturating_sub(1));
    let width = form.width.min(area.width.saturating_sub(2)).max(20);
    let rect = interf::center(area, width, height);
    let (bg, hot, edit, edit_sel, btn, btn_sel, btn_hot, btn_hot_sel) = if form.warn {
        (
            pal.warn,
            pal.warn_hot,
            pal.dialog_edit,
            pal.dialog_edit_sel,
            pal.warn_btn,
            pal.warn_btn_sel,
            pal.warn_btn_hot,
            pal.warn_btn_hot_sel,
        )
    } else {
        (
            pal.dialog,
            pal.dialog_hot,
            pal.dialog_edit,
            pal.dialog_edit_sel,
            pal.dialog_btn,
            pal.dialog_btn_sel,
            pal.dialog_btn_hot,
            pal.dialog_btn_hot_sel,
        )
    };
    interf::fill(buf, rect, bg);
    interf::box_single(buf, rect, bg);
    interf::title_on_top(buf, rect, &form.title, bg);
    let mut focus_i = 0usize;
    let on_buttons = !form.buttons.is_empty() && form.focus + 1 == focus_len(form);
    for (n, field) in form.fields.iter().enumerate() {
        let y = rect.y + 1 + n as u16;
        if y + 2 >= rect.y + rect.height {
            break;
        }
        match field {
            Field::Label(text) => {
                interf::put_clip(buf, rect.x + 2, y, rect.width.saturating_sub(4), text, bg)
            }
            Field::Edit { value, cursor } => {
                let focused = !on_buttons && focus_i == form.focus;
                let style = if focused { edit_sel } else { edit };
                interf::put_clip(
                    buf,
                    rect.x + 2,
                    y,
                    rect.width.saturating_sub(4),
                    value,
                    style,
                );
                if focused {
                    let before: String = value.chars().take(*cursor).collect();
                    let cx = rect.x + 2 + UnicodeWidthStr::width(before.as_str()) as u16;
                    let ch: String = value
                        .chars()
                        .nth(*cursor)
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| " ".into());
                    if cx < rect.x + rect.width - 1 {
                        interf::put(buf, cx, y, &ch, pal.cmdline_sel);
                    }
                }
                focus_i += 1;
            }
            Field::Check {
                label,
                value,
                disabled,
            } => {
                let focused = !*disabled && !on_buttons && focus_i == form.focus;
                let mark = if *value { "[x] " } else { "[ ] " };
                let style = if *disabled {
                    pal.dialog_disabled
                } else if focused {
                    edit_sel
                } else {
                    bg
                };
                let hot_style = if *disabled { pal.dialog_disabled } else { hot };
                interf::put(buf, rect.x + 2, y, mark, style);
                interf::put_hotkey(
                    buf,
                    rect.x + 6,
                    y,
                    rect.width.saturating_sub(8),
                    label,
                    style,
                    hot_style,
                );
                if !*disabled {
                    focus_i += 1;
                }
            }
            Field::Combo {
                label,
                value,
                items,
            } => {
                let focused = !on_buttons && focus_i == form.focus;
                let style = if focused { edit_sel } else { bg };
                let value_style = if focused { edit_sel } else { edit };
                let current = items
                    .iter()
                    .find(|(item, _)| item == value)
                    .map(|(_, text)| text.as_str())
                    .unwrap_or("");
                let label_end = interf::put_hotkey(
                    buf,
                    rect.x + 2,
                    y,
                    rect.width.saturating_sub(4),
                    label,
                    style,
                    hot,
                );
                let value_x = label_end.saturating_add(2);
                let right = rect.x + rect.width - 2;
                if value_x < right {
                    interf::put_clip(buf, value_x, y, right - value_x, current, value_style);
                }
                focus_i += 1;
            }
        }
    }
    let y = rect.y + rect.height - 2;
    let labels: Vec<String> = form
        .buttons
        .iter()
        .map(|b| format!(" {} ", b.label))
        .collect();
    let total: u16 = labels
        .iter()
        .map(|s| UnicodeWidthStr::width(s.as_str()) as u16 + 2)
        .sum();
    let mut x = rect.x + rect.width.saturating_sub(total) / 2;
    for (i, label) in labels.iter().enumerate() {
        let selected = on_buttons && i == form.button;
        let style = if selected { btn_sel } else { btn };
        let hstyle = if selected { btn_hot_sel } else { btn_hot };
        interf::put(buf, x, y, "[", style);
        x += 1;
        x = interf::put_hotkey(buf, x, y, 40, label, style, hstyle);
        interf::put(buf, x, y, "]", style);
        x += 2;
    }
}

fn focus_len(form: &Form) -> usize {
    let n = form.fields.iter().filter(|f| field_focusable(f)).count();
    if form.buttons.is_empty() {
        n
    } else {
        n + 1
    }
}

fn draw_message(msg: &Message, area: Rect, buf: &mut Buffer, pal: &Palette) {
    let width = msg
        .lines
        .iter()
        .map(|l| UnicodeWidthStr::width(l.as_str()))
        .max()
        .unwrap_or(20)
        .max(msg.title.len()) as u16
        + 4;
    let width = width.clamp(24, area.width.saturating_sub(2));
    let height = (msg.lines.len() as u16 + 4).min(area.height.saturating_sub(1));
    let rect = interf::center(area, width, height);
    let bg = if msg.warn { pal.warn } else { pal.dialog };
    let hot = if msg.warn {
        pal.warn_hot
    } else {
        pal.dialog_hot
    };
    interf::fill(buf, rect, bg);
    interf::box_single(buf, rect, bg);
    interf::title_on_top(buf, rect, &msg.title, bg);
    for (i, line) in msg.lines.iter().enumerate() {
        let y = rect.y + 1 + i as u16;
        if y + 2 >= rect.y + rect.height {
            break;
        }
        interf::put_hotkey(
            buf,
            rect.x + 2,
            y,
            rect.width.saturating_sub(4),
            line,
            bg,
            hot,
        );
    }
    let y = rect.y + rect.height - 2;
    let labels: Vec<String> = msg.buttons.iter().map(|b| format!(" {b} ")).collect();
    let total: u16 = labels.iter().map(|s| s.len() as u16 + 2).sum();
    let mut x = rect.x + rect.width.saturating_sub(total) / 2;
    for (i, label) in labels.iter().enumerate() {
        let selected = i == msg.button;
        let style = if msg.warn {
            if selected {
                pal.warn_btn_sel
            } else {
                pal.warn_btn
            }
        } else if selected {
            pal.dialog_btn_sel
        } else {
            pal.dialog_btn
        };
        let hstyle = if msg.warn {
            if selected {
                pal.warn_btn_hot_sel
            } else {
                pal.warn_btn_hot
            }
        } else if selected {
            pal.dialog_btn_hot_sel
        } else {
            pal.dialog_btn_hot
        };
        interf::put(buf, x, y, "[", style);
        x += 1;
        x = interf::put_hotkey(buf, x, y, 30, label, style, hstyle);
        interf::put(buf, x, y, "]", style);
        x += 2;
    }
}

pub fn side_of(id: SideId) -> &'static str {
    match id {
        SideId::Left => "left",
        SideId::Right => "right",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{env, fs};
    use crate::state::App;

    fn buffer_text(buf: &Buffer) -> String {
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                if let Some(cell) = buf.cell((x, y)) {
                    out.push_str(cell.symbol());
                }
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn highlight_colors_all_file_columns() {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default().as_nanos();
        let dir = env::temp_dir().join(format!("rc-draw-highlight-{n}"));
        fs::create_dir(&dir).unwrap();
        fs::write_bytes(&dir.join("hello.log"), b"hi").unwrap();
        let app = App::fresh(dir.clone(), dir.clone());
        let list = &app.left.files;
        let entry = list.entries.iter().find(|entry| entry.info.name == "hello.log").unwrap();
        let rule = crate::config::HighlightRule { mask: "*.log".into(), fg: 10,
            ..crate::config::HighlightRule::default() };
        let palette = crate::palette::scheme("default");
        let mut buf = Buffer::empty(Rect::new(0, 0, 30, 1));
        draw_row(list, entry, &[Col::Name, Col::Size], 0, 0, 30, false,
            &[rule], &mut buf, &palette);
        assert_eq!(buf.cell((0, 0)).unwrap().fg, crate::palette::ansi(10));
        assert_eq!(buf.cell((20, 0)).unwrap().fg, crate::palette::ansi(10));
        let _ = fs::remove_tree(&dir);
    }

    #[test]
    fn highlight_mark_is_painted_with_its_own_color_and_replacement_rule() {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default().as_nanos();
        let dir = env::temp_dir().join(format!("rc-draw-mark-{n}"));
        fs::create_dir(&dir).unwrap();
        fs::write_bytes(&dir.join("hello.log"), b"hi").unwrap();
        let app = App::fresh(dir.clone(), dir.clone());
        let list = &app.left.files;
        let entry = list.entries.iter().find(|entry| entry.info.name == "hello.log").unwrap();
        let mut first = crate::config::HighlightRule { mask: "*.log".into(),
            mark: "A".into(), continue_processing: true,
            ..crate::config::HighlightRule::default() };
        first.colors.inherit_mark = false;
        first.colors.mark = "A".into();
        let mut second = crate::config::HighlightRule { mask: "*.log".into(),
            mark: "B".into(), ..crate::config::HighlightRule::default() };
        second.colors.inherit_mark = false;
        second.colors.mark = "B".into();
        second.colors.states[0].mark.foreground = Some(14);
        let pal = crate::palette::scheme("default");
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 1));
        draw_row(list, entry, &[Col::Name], 0, 0, 20, false, &[first.clone(), second.clone()], &mut buf, &pal);
        assert_eq!(buf.cell((0, 0)).unwrap().symbol(), "B");
        assert_eq!(buf.cell((0, 0)).unwrap().fg, crate::palette::ansi(14));
        assert_eq!(buf.cell((1, 0)).unwrap().symbol(), "h");
        second.colors.inherit_mark = true;
        let mut inherited = Buffer::empty(Rect::new(0, 0, 20, 1));
        draw_row(list, entry, &[Col::Name], 0, 0, 20, false, &[first, second], &mut inherited, &pal);
        assert_eq!(inherited.cell((0, 0)).unwrap().symbol(), "A");
        let _ = fs::remove_tree(&dir);
    }

    #[test]
    fn highlight_blend_style_and_underline_reach_panel_buffer() {
        use ratatui::style::{Color, Modifier};
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default().as_nanos();
        let dir = env::temp_dir().join(format!("rc-draw-style-{n}"));
        fs::create_dir(&dir).unwrap();
        fs::write_bytes(&dir.join("hello.log"), b"hi").unwrap();
        let app = App::fresh(dir.clone(), dir.clone());
        let list = &app.left.files;
        let entry = list.entries.iter().find(|entry| entry.info.name == "hello.log").unwrap();
        let mut base = crate::config::HighlightRule { mask: "*.log".into(),
            continue_processing: true, ..crate::config::HighlightRule::default() };
        base.colors.states[0].file.foreground = Some(2);
        let mut overlay = crate::config::HighlightRule { mask: "*.log".into(),
            ..crate::config::HighlightRule::default() };
        overlay.colors.states[0].file.foreground = Some(0x8000_00ff);
        overlay.colors.states[0].file.underline = Some(0xff00_000e);
        overlay.colors.states[0].file.flags = 0x1000_0000_0000_0000 | 0x0040_0000_0000_0000 | 8;
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 1));
        draw_row(list, entry, &[Col::Name], 0, 0, 20, false, &[base, overlay], &mut buf,
            &crate::palette::scheme("default"));
        let cell = buf.cell((0, 0)).unwrap();
        assert_eq!(cell.fg, Color::Rgb(128, 63, 0));
        assert!(cell.modifier.contains(Modifier::BOLD | Modifier::UNDERLINED));
        assert_eq!(cell.underline_color, crate::palette::ansi(14));
        let mut bold = crate::config::HighlightRule { mask: "*.log".into(),
            continue_processing: true, ..crate::config::HighlightRule::default() };
        bold.colors.states[0].file.flags = 0x1000_0000_0000_0000;
        let mut plain = crate::config::HighlightRule { mask: "*.log".into(),
            ..crate::config::HighlightRule::default() };
        plain.colors.states[0].file.defined = true;
        let mut replaced = Buffer::empty(Rect::new(0, 0, 20, 1));
        draw_row(list, entry, &[Col::Name], 0, 0, 20, false, &[bold, plain], &mut replaced,
            &crate::palette::scheme("default"));
        assert!(!replaced.cell((0, 0)).unwrap().modifier.contains(Modifier::BOLD));
        let _ = fs::remove_tree(&dir);
    }

    #[test]
    fn disabled_panel_highlighting_keeps_the_row_palette() {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default().as_nanos();
        let dir = env::temp_dir().join(format!("rc-draw-highlight-off-{n}"));
        fs::create_dir(&dir).unwrap();
        fs::write_bytes(&dir.join("hello.log"), b"hi").unwrap();
        let mut app = App::fresh(dir.clone(), dir.clone());
        let mut rule = crate::config::HighlightRule { mask: "*.log".into(), fg: 12,
            ..crate::config::HighlightRule::default() };
        for state in &mut rule.colors.states { state.file.foreground = Some(12); }
        app.config.highlights = vec![rule];
        app.config.panel.highlight = false;
        let area = Rect::new(0, 0, 100, 20);
        let mut buf = Buffer::empty(area);
        render(&app, area, &mut buf);
        let (x, y) = (0..area.height).find_map(|y| {
            let row = (0..area.width).map(|x| buf.cell((x, y)).unwrap().symbol()).collect::<Vec<_>>().concat();
            row.find("hello.log").map(|x| (x as u16, y))
        }).unwrap_or_else(|| panic!("file row missing:\n{}", buffer_text(&buf)));
        assert_ne!(buf.cell((x, y)).unwrap().fg, crate::palette::ansi(12));
        let _ = fs::remove_tree(&dir);
    }

    #[test]
    fn fresh_panel_shows_file_and_help() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-draw-{n}"));
        let _ = fs::remove_tree(&dir);
        fs::create_dir(&dir).unwrap();
        fs::write_bytes(&dir.join("hello.txt"), b"hi").unwrap();
        let app = App::fresh(dir.clone(), dir.clone());
        let area = Rect::new(0, 0, 100, 30);
        let mut buf = Buffer::empty(area);
        render(&app, area, &mut buf);
        let text = buffer_text(&buf);
        assert!(text.contains("hello.txt"), "{text}");
        assert!(text.contains("Help"), "{text}");
        let _ = fs::remove_tree(&dir);
    }
}
