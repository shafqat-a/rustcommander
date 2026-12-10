//! Paint the Far screen: panels, command line, key bar, menus, dialogs, viewer, editor.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::filelist::{Col, FileList};
use crate::interf::{self, pad_fit, truncate};
use crate::keys::{KeyArea, group_labels};
use crate::palette::Palette;
use crate::platform::chrono;
use crate::state::{App, PanelView, Screen, Side, SideId};
use crate::widgets::{Field, Form, HMenu, Message, Modal, VMenu, field_focusable};

pub struct Regions {
    pub left: Option<Rect>,
    pub right: Option<Rect>,
    pub cmd: Rect,
    pub keybar: Option<Rect>,
}

impl Regions {
    pub(crate) fn panel(&self, side: SideId) -> Option<Rect> {
        match side { SideId::Left => self.left, SideId::Right => self.right }
    }
}

pub fn layout(app: &App, area: Rect) -> Regions {
    let show_keybar = match app.modal.last() {
        Some(Modal::Folder(picker)) => !picker.fullscreen,
        _ => app.config.show_keybar,
    };
    let key_h = u16::from(show_keybar && area.height > 3);
    let cmd_y = area.height.saturating_sub(key_h + 1);
    let menu_h = u16::from(app.config.interface.show_menu_bar);
    let max_gap = area.height.saturating_sub(8);
    let [left_h, right_h] = app.config.height_decrements.map(|gap| cmd_y.saturating_sub(gap.min(max_gap) + menu_h));
    let left_w = (i32::from(area.width.div_ceil(2)) - app.width_decrement(area.width)) as u16;
    let left_full = app.left.visible
        && app.left.view == PanelView::Files
        && app.left.files.panel_mode().full_screen;
    let right_full = app.right.visible
        && app.right.view == PanelView::Files
        && app.right.files.panel_mode().full_screen;
    let left = if app.left.visible && !(right_full && app.active == SideId::Right) && left_h > 0 && left_w > 0 {
        Some(Rect {
            x: area.x,
            y: area.y + menu_h,
            width: if left_full { area.width } else { left_w },
            height: left_h,
        })
    } else {
        None
    };
    let right =
        if app.right.visible && !(left_full && app.active == SideId::Left) && right_h > 0 && (right_full || left_w < area.width) {
            Some(Rect {
                x: if right_full { area.x } else { area.x + left_w },
                y: area.y + menu_h,
                width: if right_full {
                    area.width
                } else {
                    area.width - left_w
                },
                height: right_h,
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
    if let Some(g)=&app.grabber {g.paint(buf); return;}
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
    if app.config.interface.show_menu_bar {
        let titles = crate::menus::bar_titles().map(|title| interf::strip_hotkey(&title));
        let text = format!("    {}", titles.join("    "));
        let row = pad_fit(&text, area.width as usize, false);
        interf::put_clip(buf, area.x, area.y, area.width, &row, pal.hmenu);
    }
    for side in [app.active.other(), app.active] {
        if let Some(rect) = regions.panel(side) {
            draw_side(app, app.side(side), side, rect, buf, &pal);
        }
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
        Some(Screen::Help(h)) => draw_help(h, help_rect(app,area), buf, &pal),
        Some(Screen::Find(f)) => draw_find(f, screen_area, buf, &pal),
        None => {}
    }
    if let Some(job) = &app.job {
        if !job.paused() && !matches!(job, crate::jobs::Job::Find(_)) {
            let width = area.width.min(66);
            let inner = usize::from(width.saturating_sub(4));
            let lines = match job {
                crate::jobs::Job::Transfer(t) => Some(t.progress_rows(inner)),
                crate::jobs::Job::Delete(d) => Some(d.progress_rows(inner)),
                _ => None,
            };
            if let Some(lines) = lines {
                let rect = interf::center(area, width, ((lines.len() + 2) as u16).min(area.height));
                interf::fill(buf, rect, pal.dialog);
                interf::box_single(buf, rect, pal.dialog_box);
                interf::title_on_top(buf, rect, job.title(), pal.dialog);
                for (i, line) in lines.iter().take(usize::from(rect.height.saturating_sub(2))).enumerate() {
                    interf::put_clip(buf, rect.x + 2, rect.y + i as u16 + 1, width.saturating_sub(4), line, pal.dialog);
                }
            } else { draw_job(job.title(), &job.line(), area, buf, &pal); }
        }
    }
    for modal in &app.modal {
        match modal {
            Modal::Help(help) => {
                draw_help(help, help_rect(app,area), buf, &pal);
                if let Some(bar) = regions.keybar {
                    draw_keybar(app, bar, buf, &pal);
                }
            }
            Modal::Folder(picker) => {
                let rect = picker.rect(area);
                interf::fill(buf, rect, pal.dialog);
                interf::box_single(buf, rect, pal.menu_box);
                interf::title_on_top(buf, rect, "Find folder", pal.menu_title);
                draw_tree_rows(&picker.tree, rect, buf, &pal, app.config.panel.scrollbar);
                if rect.height >= 3 && picker.tree.status().is_none() {
                    interf::put_clip(buf, rect.x+1, rect.bottom()-2, rect.width.saturating_sub(2), &picker.search, pal.dialog);
                }
            }
            Modal::Menu(menu) => draw_hmenu(menu, area, buf, &pal),
            Modal::List(menu) => draw_vmenu(menu, area, buf, &pal),
            Modal::Dialog(dialog) => crate::dialog::render(dialog, area, buf, &pal),
            Modal::Form(form) => draw_form(form, area, buf, &pal),
            Modal::Ask(msg) => draw_message(msg, area, buf, &pal),
        }
    }
    #[cfg(target_os="linux")]
    if crate::platform::native_macro::recording::active(app) {
        interf::put(buf, area.x, area.y, "R", pal.warn);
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
        PanelView::Info => crate::lang::msg("MInfoTitle"),
        PanelView::Tree => "Tree".into(),
        PanelView::Quick => crate::lang::msg("MQuickViewTitle"),
        PanelView::Procs => "Processes".into(),
    };
    let title_style = if active {
        pal.panel_title_sel
    } else {
        pal.panel_title
    };
    if matches!(side.view, PanelView::Info | PanelView::Quick) && rect.width >= 4 {
        let caption = format!(" {title} ");
        let width = UnicodeWidthStr::width(caption.as_str()).min(usize::from(rect.width - 2));
        let shown = fit_name_cell(&caption, width, true);
        interf::put_clip(buf, rect.x + (rect.width - width as u16) / 2, rect.y, width as u16, &shown, title_style);
    } else {
        interf::title_on_top(buf, rect, &truncate(&title, rect.width.saturating_sub(4) as usize), title_style);
    }
    match side.view {
        PanelView::Files => draw_files(
            &side.files,
            rect,
            active,
            &app.config,
            buf,
            pal,
        ),
        PanelView::Info | PanelView::Quick => draw_auxiliary(side, rect, buf, pal, app.config.panel.show_bytes),
        PanelView::Tree => draw_tree_rows(&side.tree, rect, buf, pal, app.config.panel.scrollbar),
        PanelView::Procs => draw_procs(side, rect, buf, pal),
    }
}

fn draw_files(
    list: &FileList,
    rect: Rect,
    active: bool,
    config: &crate::config::Config,
    buf: &mut Buffer,
    pal: &Palette,
) {
    if rect.height < 5 || rect.width < 6 {
        return;
    }
    let panel = &config.panel;
    let mode = list.panel_mode();
    let inner_w = rect.width.saturating_sub(2) as usize;
    let rows = file_rows(rect, panel);
    let header_y = rect.y + 1;
    let layout = mode.layout(inner_w);
    if panel.column_titles {
        for (kind, offset, width) in &layout.columns {
            let mut title = kind.header().to_string();
            if sort_col(list) == Some(*kind) {
                title.push(if list.opt.reverse { '↑' } else { '↓' });
            }
            interf::put_clip(
                buf,
                rect.x + 1 + *offset as u16,
                header_y,
                *width as u16,
                &pad_fit(&title, *width, false),
                pal.panel_col,
            );
        }
    }
    let now = chrono::now();
    let rules = crate::hilight::HighlightRules::with_groups(config.highlights.iter()
        .chain(&config.trailing_highlights).take_while(|_| panel.highlight), &config.mask_groups);
    for (stripe, columns) in layout.columns.chunks(layout.columns_per_stripe).enumerate() {
        for row in 0..rows {
            let idx = list.scroll + stripe * rows + row;
            let Some(&entry_index) = list.view.get(idx) else { break };
            let entry = &list.entries[entry_index];
            let resolved = crate::hilight::resolve_row(entry, active && idx == list.cursor, &rules, pal, now);
            let y = file_first_row(rect, panel) + row as u16;
            for (col, &(kind, offset, width)) in columns.iter().enumerate() {
                let mut spec = crate::filelist::PanelColumn {
                    kind,
                    width: crate::filelist::ColumnWidth::Fixed(width),
                    flags: layout.flags[stripe * layout.columns_per_stripe + col],
                };
                let mut x = rect.x + 1 + offset as u16;
                let mut available = width;
                if kind == Col::Name {
                    if spec.flags.mark && available > 2 {
                        let check = if entry.selected { "√ " } else { "  " };
                        interf::put_clip(buf, x, y, 2, check, resolved.file_style);
                        x += 2;
                        available -= 2;
                    }
                    spec.flags.mark = false;
                    let mark_width = UnicodeWidthStr::width(resolved.mark.as_str());
                    if available > 1 && mark_width != 0 && mark_width <= available {
                        interf::put_clip(buf, x, y, mark_width as u16, &resolved.mark, resolved.mark_style);
                        x += mark_width as u16;
                        available -= mark_width;
                    }
                }
                let text = list.formatted_column_text(entry, &spec, available, false, &mode);
                let right = spec.flags.right_align
                    || !matches!(kind, Col::Name | Col::Desc | Col::Owner | Col::Extension);
                let text = if kind == Col::Name {
                    fit_name_cell(&text, available, right)
                } else {
                    pad_fit(&text, available, right)
                };
                interf::put_clip(buf, x, y, available as u16, &text, resolved.file_style);
            }
        }
    }
    if panel.status_line {
        if let Some(entry) = list.current() {
            let status_y = rect.y + rect.height - 3;
            let mut status_x = rect.x + 1;
            let status_width = inner_w;
            let mut status_cols = mode.status.clone();
            if status_cols.is_empty() {
                status_cols.push(crate::filelist::PanelColumn {
                    kind: Col::Name,
                    width: crate::filelist::ColumnWidth::Auto,
                    flags: crate::filelist::ColumnFlags::default(),
                });
            }
            let status_layout = crate::filelist::PanelModeSettings {
                columns: status_cols,
                status: Vec::new(),
                full_screen: false,
                align_extensions: false,
                align_folder_extensions: false,
                folders_upper_case: false,
                files_lower_case: false,
                upper_to_lower_case: false,
            }
            .layout(status_width);
            for (index, (kind, _, width)) in status_layout.columns.into_iter().enumerate() {
                let spec = crate::filelist::PanelColumn {
                    kind,
                    width: crate::filelist::ColumnWidth::Fixed(width),
                    flags: status_layout.flags[index],
                };
                let text = list.formatted_column_text(entry, &spec, width, true, &mode);
                interf::put_clip(
                    buf,
                    status_x,
                    status_y,
                    width as u16,
                    &if kind == Col::Name {
                        fit_name_cell(&text, width, spec.flags.right_align)
                    } else {
                        pad_fit(&text, width, spec.flags.right_align || kind != Col::Name)
                    },
                    pal.panel_total,
                );
                status_x = status_x.saturating_add(width as u16 + 1);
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
    let format_total = |show_bytes| format!(" {}  {} files ", interf::panel_size(bytes, show_bytes), files);
    let mut total = format_total(panel.show_bytes);
    if panel.show_bytes && total.len() > inner_w {
        total = format_total(false);
    }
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
    if panel.scrollbar {
        let stripes = list.columns_count(inner_w).max(1);
        draw_scrollbar(buf, rect.right()-1, file_first_row(rect, panel), rows,
            list.scroll.div_ceil(stripes), list.len_view().div_ceil(stripes), pal.panel_box);
    }
    if let Some(err) = list.error.as_ref().or(list.description_error.as_ref()) {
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

pub(crate) fn file_first_row(rect: Rect, panel: &crate::config::PanelSettings) -> u16 {
    rect.y + 1 + u16::from(panel.column_titles)
}

pub(crate) fn file_rows(rect: Rect, panel: &crate::config::PanelSettings) -> usize {
    rect.height
        .saturating_sub(3 + u16::from(panel.column_titles) + u16::from(panel.status_line))
        as usize
}

fn sort_col(list: &FileList) -> Option<Col> {
    use crate::config::SortBy;
    match list.opt.sort {
        SortBy::Name
        | SortBy::NameOnly
        | SortBy::Ext
        | SortBy::Unsorted
        | SortBy::Streams
        | SortBy::StreamsSize => Some(Col::Name),
        SortBy::Description => Some(Col::Desc),
        SortBy::Links => Some(Col::Links),
        SortBy::Size => Some(Col::Size),
        SortBy::Allocation => Some(Col::Alloc),
        SortBy::Write | SortBy::Change => {
            let mode = list.panel_mode();
            if mode.columns.iter().any(|c| c.kind == Col::Write) {
                Some(Col::Write)
            } else {
                Some(Col::Date)
            }
        }
        SortBy::Create => Some(Col::Create),
        SortBy::Access => Some(Col::Access),
        SortBy::Owner => Some(Col::Owner),
    }
}

fn draw_auxiliary(side: &Side, rect: Rect, buf: &mut Buffer, pal: &Palette, show_bytes: bool) {
    let lines = side.auxiliary.visible_lines(
        show_bytes,
        usize::from(rect.height.saturating_sub(2)),
        usize::from(rect.width.saturating_sub(2)),
    );
    if rect.width < 4 {
        return;
    }
    let visible = usize::from(rect.height.saturating_sub(2));
    let room = rect.width - 2;
    for (i, line) in lines.iter().take(visible).enumerate() {
        let y = rect.y + i as u16 + 1;
        let inside = rect.x + 1;
        if side.view == PanelView::Quick && i + 2 == visible {
            interf::hline_single(buf, inside, y, room, pal.panel_box);
            interf::put(buf, rect.x, y, "╟", pal.panel_box);
            interf::put(buf, rect.right() - 1, y, "╢", pal.panel_box);
            if let Some(kind) = side.auxiliary.quick_type() {
                let caption = format!(" {kind} ");
                let size = UnicodeWidthStr::width(caption.as_str()).min(usize::from(room)) as u16;
                let shown = fit_name_cell(&caption, usize::from(size), true);
                interf::put_clip(
                    buf,
                    rect.x + (rect.width - size) / 2,
                    y,
                    size,
                    &shown,
                    pal.panel_sel_info,
                );
            }
        } else if i < side.auxiliary.system_row_count() {
            if let Some((label, value)) = line.split_once(": ") {
                let label = format!("{label}:");
                interf::put_clip(buf, inside + 1, y, room - 1, &label, pal.panel);
                let limit =
                    usize::from(room).saturating_sub(UnicodeWidthStr::width(label.as_str()) + 3);
                let width = UnicodeWidthStr::width(value).min(limit);
                if width > 0 {
                    let shown = if UnicodeWidthStr::width(value) > width {
                        format!("…{}", fit_name_cell(value, width - 1, true))
                    } else {
                        value.to_owned()
                    };
                    interf::put_clip(
                        buf,
                        rect.right() - 2 - width as u16,
                        y,
                        width as u16,
                        &shown,
                        pal.panel_info,
                    );
                }
            }
        } else if side.auxiliary.quick_directory() && i + 2 < visible {
            let x = inside + 1;
            interf::put_clip(buf, x, y, room.saturating_sub(2), line, pal.panel);
            if matches!(i, 3..=6 | 8..=9) {
                if let Some((label, rest)) = line.split_once(':') {
                    let value = rest.trim_start();
                    let offset = UnicodeWidthStr::width(label) + 1 + rest.len() - value.len();
                    if offset < usize::from(room.saturating_sub(2)) {
                        interf::put_clip(
                            buf,
                            x + offset as u16,
                            y,
                            room - 2 - offset as u16,
                            value,
                            pal.panel_info,
                        );
                    }
                }
            }
        } else {
            interf::put_clip(buf, inside, y, room, line, pal.panel);
        }
    }
    for (row, label, expanded) in side
        .auxiliary
        .headings()
        .take_while(|(row, _, _)| *row < usize::from(rect.height.saturating_sub(2)))
    {
        let y = rect.y + row as u16 + 1;
        interf::hline_single(buf, rect.x + 1, y, rect.width - 2, pal.panel_box);
        interf::put(buf, rect.x, y, "╟", pal.panel_box);
        interf::put(buf, rect.right() - 1, y, "╢", pal.panel_box);
        let room = usize::from(rect.width - 4);
        let title = format!(" {label} ");
        let caption = if UnicodeWidthStr::width(title.as_str()) > room && room > 0 {
            format!("…{}", fit_name_cell(&title, room - 1, true))
        } else {
            title
        };
        let size = UnicodeWidthStr::width(caption.as_str()).min(room) as u16;
        interf::put_clip(
            buf,
            rect.x + (rect.width - size) / 2,
            y,
            size,
            &caption,
            pal.panel,
        );
        interf::put_clip(
            buf,
            rect.x + 1,
            y,
            rect.width - 2,
            if expanded { "[-]" } else { "[+]" },
            pal.panel,
        );
    }
}

fn draw_scrollbar(buf: &mut Buffer, x: u16, y: u16, height: usize, scroll: usize, count: usize, style: Style) {
    if height >= 2 && count > height {
        let track = height - 2;
        let thumb = (height * track).div_ceil(count).clamp(1, track.max(1));
        let limit = count - height;
        let start = scroll.min(limit) * track.saturating_sub(thumb) / limit;
        for row in 0..height {
            let glyph = if row == 0 {
                "▲"
            } else if row + 1 == height {
                "▼"
            } else if (start..start + thumb).contains(&(row - 1)) {
                "█"
            } else {
                "░"
            };
            interf::put_clip(buf, x, y + row as u16, 1, glyph, style);
        }
    }
}

fn draw_tree_rows(tree: &crate::tree::TreePanel, rect: Rect, buf: &mut Buffer, pal: &Palette, scrollbar: bool) {
    let height = rect.height.saturating_sub(3) as usize;
    let count = tree.rows.len();
    if scrollbar && rect.width > 1 {
        draw_scrollbar(buf, rect.right()-1, rect.y+1, height, tree.scroll, count, pal.panel_box);
    }
    if rect.height >= 3 {
        if let Some(status) = tree.status() {
            interf::put_clip(buf, rect.x + 1, rect.bottom() - 2, rect.width.saturating_sub(2), &status, pal.panel);
        }
    }
    let rows = rect.height.saturating_sub(3) as usize;
    for (i, row) in tree
        .rows
        .iter()
        .skip(tree.scroll)
        .take(rows)
        .enumerate()
    {
        let y = rect.y + 1 + i as u16;
        let current = tree.scroll + i == tree.cursor;
        let style = match (current, row.path == tree.work_dir) {
            (true, true) => pal.panel_cursor_sel,
            (true, false) => pal.panel_cursor,
            (false, true) => pal.panel_sel,
            (false, false) => pal.dir,
        };
        let mark = if row.depth == 0 { "" } else { "└─" };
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

pub(crate) fn command_field(app: &App, rect: Rect) -> (Vec<ratatui::text::Span<'static>>, Rect) {
    let width = rect.width.saturating_sub(1);
    let dir = app.command_directory();
    let (mut spans, percent) = if app.config.cmdline.use_prompt_format {
        crate::cmdline::prompt::segments(&dir, &app.config.cmdline.prompt_format, app.directory_stack.len())
    } else { (vec![ratatui::text::Span::raw(crate::platform::path::prompt(&dir))], 50) };
    let prompt_width = crate::cmdline::prompt::clip(&mut spans, usize::from(width) * percent / 100) as u16;
    (spans, Rect::new(rect.x + prompt_width, rect.y, width - prompt_width, 1))
}

fn draw_cmdline(app: &App, rect: Rect, buf: &mut Buffer, pal: &Palette) {
    use unicode_segmentation::UnicodeSegmentation;
    interf::fill(buf, rect, pal.cmdline);
    if rect.width == 0 { return; }
    let (prompt, field) = command_field(app, rect);
    let mut x = rect.x;
    for span in prompt {
        let cells = span.width() as u16;
        interf::put_clip(buf, x, rect.y, cells, &span.content, pal.cmdline.patch(span.style));
        x += cells;
    }
    interf::put(buf, rect.right() - 1, rect.y, "↑", pal.cmdline);
    let x = field.x;
    let room = usize::from(field.width);
    if room == 0 { return; }
    let edit = &app.cmdline;
    let (first_byte, first_char) = edit.visible_start(room);
    let selected = edit.selection();
    let mut column = 0;
    let mut index = first_char;
    for glyph in edit.text[first_byte..].graphemes(true) {
        let cells = UnicodeWidthStr::width(glyph);
        if column + cells > room {
            break;
        }
        let next = index + glyph.chars().count();
        let highlighted = (index..next).contains(&edit.cursor)
            || selected.as_ref().is_some_and(|r| r.start < next && index < r.end);
        let style = if highlighted { pal.cmdline_sel } else { pal.cmdline };
        interf::put_clip(buf, x + column as u16, rect.y, (room - column) as u16, glyph, style);
        index = next;
        column += cells;
    }
    if edit.cursor == index && column < room {
        interf::put(buf, x + column as u16, rect.y, " ", pal.cmdline_sel);
    }
}

fn draw_keybar(app: &App, rect: Rect, buf: &mut Buffer, pal: &Palette) {
    interf::fill(buf, rect, pal.key_bg);
    let area = match (app.modal.last(), app.screens.last()) {
        (Some(Modal::Help(_)), _) => KeyArea::Help,
        (Some(Modal::Folder(_)), _) => KeyArea::FolderTree,
        (_, Some(Screen::Viewer(_))) => KeyArea::Viewer,
        (_, Some(Screen::Editor(_))) => KeyArea::Editor,
        (_, Some(Screen::Help(_))) => KeyArea::Help,
        _ => match app.active_side().view {
            PanelView::Info => KeyArea::Info,
            PanelView::Tree => KeyArea::Tree,
            PanelView::Quick => KeyArea::Quick,
            _ => KeyArea::Shell,
        },
    };
    let mut labels = group_labels(area, app.group);
    use crate::keys::KeyGroup;
    let auxiliary = &app.active_side().auxiliary;
    let auxiliary_viewer = auxiliary.viewer().filter(|_| {
        let height = layout(app, buf.area).panel(app.active).map_or(0, |r| r.height);
        auxiliary.viewer_rows(height) > 0
    });
    let no_preview = matches!(area, KeyArea::Info | KeyArea::Quick) && auxiliary_viewer.is_none();
    if no_preview {
        match app.group {
            KeyGroup::Main => {
                labels[1] = crate::lang::msg("MF2");
                labels[if area == KeyArea::Info { 2 } else { 3 }].clear();
                labels[7].clear();
            }
            KeyGroup::Shift => { labels[1].clear(); labels[7].clear(); }
            KeyGroup::Alt => labels[7] = crate::lang::msg("MAltF8"),
            _ => {}
        }
    }
    let viewer = match area {
        KeyArea::Info | KeyArea::Quick => auxiliary_viewer,
        KeyArea::Viewer => match app.screens.last() {
            Some(Screen::Viewer(v)) => Some(v),
            _ => None,
        },
        _ => None,
    };
    if let Some(v) = viewer {
        if app.group == KeyGroup::Main {
            labels[1]=crate::lang::msg(if v.display_mode()==0 {if v.wrap {"MViewF2Unwrap"} else if v.word_wrap {"MViewShiftF2"} else {"MViewF2"}}
                else if v.prefers_dump() {"MViewF4Text"} else {"MViewF4Dump"});
            labels[3]=crate::lang::msg(if !v.hex {"MViewF4"} else if v.prefers_dump() {"MViewF4Dump"} else {"MViewF4Text"});
            labels[7] = v.encoding.toggle().label().to_string();
        } else if app.group == KeyGroup::Shift {
            labels[1] = if v.display_mode()!=0 { String::new() } else { crate::lang::msg(if v.word_wrap {"MViewF2"} else {"MViewShiftF2"}) };
        }
    }
    app.config.keybar_labels.apply(area, app.group, &mut labels);
    for cell in crate::keys::keybar::cells(rect.width) {
        let x = rect.x + cell.start;
        let number = cell.number.to_string();
        interf::put_clip(buf, x, rect.y, cell.end - cell.start, &number, pal.key_num);
        if cell.label_width > 0 {
            let label = crate::keys::keybar::fit_label(&labels[usize::from(cell.number - 1)], cell.label_width);
            interf::put_clip(buf, x + number.len() as u16, rect.y, cell.label_width,
                &pad_fit(&label, cell.label_width as usize, false), pal.key_text);
        }
    }
}

fn draw_viewer(v: &crate::viewer::Viewer, area: Rect, buf: &mut Buffer, pal: &Palette) {
    interf::fill(buf, area, pal.viewer);
    interf::box_single(buf, area, pal.viewer_status);
    interf::title_on_top(buf, area, &v.title(), pal.viewer_status);
    let rows = area.height.saturating_sub(3) as usize;
    let width=area.width.saturating_sub(2);
    for (i,line) in v.visible_lines(width as usize,rows).iter().enumerate() {
        interf::put_clip(buf,area.x+1,area.y+1+i as u16,width,line,pal.viewer);
    }
    let status = format!(
        " {}  {} bytes  {} {} ",
        match v.display_mode() {1=>"Hex",2=>"Dump",_=>"Text"},
        v.size,
        v.encoding.label(),
        v.status.as_str()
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
        let width=usize::from(area.width.saturating_sub(gutter+2));
        let mut x=0usize;
        let mut chars=line.chars().peekable();
        let mut index=0;
        while x<e.left+width {
            let c=chars.next();
            let n=match c {Some('\t')=> e.tab.max(1) - x%e.tab.max(1), Some(c)=>unicode_width::UnicodeWidthChar::width(c).unwrap_or(1), None=>1};
            let last=x+n;
            if last>e.left {
                let cursor=e.row==e.top+i && e.col==index;
                let selected=e.selected_at(e.top+i,index,x);
                if c.is_none() && !selected && !cursor {break;}
                let left=x.max(e.left);
                let visible=last.min(e.left+width)-left;
                let style=if cursor {pal.editor.add_modifier(ratatui::style::Modifier::REVERSED)}else if selected{pal.dialog_edit_sel}else{pal.editor};
                let text=match c {Some(c) if c!='\t' && left==x && visible==n => c.to_string(), _=>" ".repeat(visible)};
                interf::put_clip(buf, area.x+1+gutter+(left-e.left) as u16,y,visible as u16,&text,style);
            }
            x=last;
            index+=1;
            if c.is_none() && x<e.left {break;}
        }
    }
    let status = format!(
        " Line {}  Col {}  {}  {}",
        e.row + 1,
        e.col + 1,
        e.encoding.label(),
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

pub(crate) fn help_rect(app: &App, area: Rect) -> Rect {
    let height = layout(app, area)
        .keybar
        .map_or(area.height, |bar| bar.y.saturating_sub(area.y));
    let area = Rect { height, ..area };
    if app.config.fullscreen_help || area.width < 28 || area.height < 12 {
        area
    } else {
        area.inner(ratatui::layout::Margin {
            horizontal: 4,
            vertical: 2,
        })
    }
}

fn draw_help(h: &crate::helptext::Help, area: Rect, buf: &mut Buffer, pal: &Palette) {
    interf::fill(buf, area, pal.help);
    interf::box_single(buf, area, pal.help_topic);
    interf::title_on_top(buf, area, h.title(), pal.help_topic);
    let width = area.width.saturating_sub(4) as usize;
    for (i, row) in h
        .rows(width)
        .iter()
        .skip(h.scroll)
        .take(area.height.saturating_sub(4) as usize)
        .enumerate()
    {
        let mut x = area.x.saturating_add(2);
        for part in row {
            let style = match part.link {
                Some(index) if index == h.selected() => pal.help_topic_sel,
                Some(_) => pal.help_topic,
                None if part.highlight => pal.help_hot,
                None => pal.help,
            };
            interf::put_clip(
                buf,
                x,
                area.y + 2 + i as u16,
                area.right().saturating_sub(x + 1),
                &part.text,
                style,
            );
            x = x.saturating_add(unicode_width::UnicodeWidthStr::width(part.text.as_str()) as u16);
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
    for (i, tab) in menu.tabs.iter().enumerate() {
        let x = area.x + menu.tab_start(i);
        if x >= area.right() {
            break;
        }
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
        let label = format!("  {}  ", tab.title);
        interf::put_hotkey(buf, x, area.y, area.right() - x, &label, style, hot);
    }
    let Some(rect) = menu.submenu_rect(area) else {
        return;
    };
    let tab = &menu.tabs[menu.current];
    let height = rect.height;
    let first = menu.first_row(height);
    interf::fill(buf, rect, pal.hmenu);
    interf::box_single(buf, rect, pal.menu_box);
    for (i, item) in tab
        .items
        .iter()
        .skip(first)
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
        let selected = first + i == tab.cursor;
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

pub(crate) fn draw_vmenu(menu: &VMenu, area: Rect, buf: &mut Buffer, pal: &Palette) {
    let Some(rect) = menu.rect(area) else { return };
    let rows = menu.viewport_rows(area.height);
    let shown = menu.items.iter().enumerate().filter(|(_, item)| !item.hidden);
    interf::fill(buf, rect, pal.hmenu);
    interf::box_single(buf, rect, pal.menu_box);
    interf::title_on_top(buf, rect, &menu.title, pal.menu_title);
    if let Some(help) = menu.filter_help() {
        interf::put_clip(buf, rect.x + 1, rect.y + rect.height - 2, rect.width - 2, help, pal.menu_title);
    }
    for (i, (index, item)) in shown.skip(menu.first_visible(rows)).take(rows).enumerate() {
        let y = rect.y + 1 + i as u16;
        if item.separator {
            interf::hline_single(
                buf,
                rect.x + 1,
                y,
                rect.width.saturating_sub(2),
                pal.menu_box,
            );
            if !item.label.is_empty() {
                interf::put_clip(buf, rect.x + 3, y, rect.width.saturating_sub(5), &item.label, pal.menu_box);
            }
            continue;
        }
        let selected = index == menu.cursor;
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
    if form.buttons.is_empty() { n } else { n + 1 }
}

pub(crate) fn draw_message(msg: &Message, area: Rect, buf: &mut Buffer, pal: &Palette) {
    let (rect, buttons) = msg.layout(area);
    if rect.width < 4 || rect.height < 3 { return; }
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
    for (i, bounds) in buttons {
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
        let label = format!("[ {} ]", msg.buttons[i]);
        interf::put_hotkey(buf, bounds.x, bounds.y, bounds.width, &label, style, hstyle);
    }
}

pub fn side_of(id: SideId) -> &'static str {
    match id {
        SideId::Left => "left",
        SideId::Right => "right",
    }
}

fn fit_name_cell(text: &str, width: usize, align_right: bool) -> String {
    if !align_right || UnicodeWidthStr::width(text) <= width {
        return pad_fit(text, width, align_right);
    }
    let mut suffix = Vec::new();
    let mut used = 0;
    for ch in text.chars().rev() {
        let char_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + char_width > width {
            break;
        }
        used += char_width;
        suffix.push(ch);
    }
    suffix.reverse();
    format!(
        "{}{}",
        " ".repeat(width - used),
        suffix.into_iter().collect::<String>()
    )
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

    /// Render the default name/size/date layout through the normal two-panel entry point.
    fn highlight_frame(rules: Vec<crate::config::HighlightRule>, enabled: bool) -> (Buffer, u16, u16) {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = env::temp_dir().join(format!("rc-c7-frame-{stamp}"));
        fs::create_dir(&dir).unwrap();
        fs::write_bytes(&dir.join("hello.log"), b"hi").unwrap();
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.right.visible = false;
        app.left.files.mode = 3;
        app.config.highlights = rules;
        app.config.panel.highlight = enabled;
        let area = Rect::new(0, 0, 80, 18);
        let mut buf = Buffer::empty(area);
        render(&app, area, &mut buf);
        let rect = layout(&app, area).left.unwrap();
        let columns = app.left.files.panel_mode().layout(rect.width as usize - 2);
        let size_x = columns.columns.iter().find(|col| col.0 == Col::Size).unwrap().1 as u16 + 1;
        let y = file_first_row(rect, &app.config.panel) + 1;
        fs::remove_tree(&dir).unwrap();
        (buf, size_x, y)
    }

    #[test]
    fn highlight_composed_mark_and_style_reach_name_and_size_columns() {
        use ratatui::style::{Color, Modifier};
        use crate::config::HighlightRule;
        let mut base = HighlightRule { mask: "*.log".into(), continue_processing: true,
            ..HighlightRule::default() };
        base.colors.mark = "A".into();
        base.colors.inherit_mark = false;
        base.colors.states[0].file.foreground = Some(2);
        let mut overlay = HighlightRule { mask: "*.log".into(), ..HighlightRule::default() };
        overlay.colors.states[0].file.foreground = Some(0x8000_00ff);
        overlay.colors.states[0].file.underline = Some(0xff00_000e);
        overlay.colors.states[0].file.flags = 0x1000_0000_0000_0000 | 0x0040_0000_0000_0000 | 8;
        overlay.colors.states[0].mark.foreground = Some(14);
        overlay.colors.mark = "B".into();
        overlay.colors.inherit_mark = false;
        let (buf, size_x, y) = highlight_frame(vec![base.clone(), overlay.clone()], true);
        assert_eq!(buf.cell((1, y)).unwrap().symbol(), "B");
        assert_eq!(buf.cell((1, y)).unwrap().fg, crate::palette::ansi(14));
        assert_eq!(buf.cell((2, y)).unwrap().symbol(), "h");
        for x in [2, size_x] {
            let cell = buf.cell((x, y)).unwrap();
            assert_eq!(cell.fg, Color::Rgb(128, 63, 0));
            assert!(cell.modifier.contains(Modifier::BOLD | Modifier::UNDERLINED));
            assert_eq!(cell.underline_color, crate::palette::ansi(14));
        }
        overlay.colors.inherit_mark = true;
        let (inherited, _, y) = highlight_frame(vec![base.clone(), overlay.clone()], true);
        assert_eq!(inherited.cell((1, y)).unwrap().symbol(), "A");
        let (disabled, _, y) = highlight_frame(vec![base, overlay], false);
        assert_eq!(disabled.cell((1, y)).unwrap().symbol(), "h");
        assert_eq!(disabled.cell((1, y)).unwrap().fg, crate::palette::scheme("default").panel.fg.unwrap());
    }

    #[test]
    fn right_aligned_name_clipping_keeps_unicode_suffix() {
        assert_eq!(fit_name_cell("prefix-界尾.txt", 8, true), "界尾.txt");
        assert_eq!(fit_name_cell("abcdef", 4, true), "cdef");
    }

    #[test]
    fn status_and_saved_right_name_cells_render_filename_tail() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-name-tail-{n}"));
        fs::create_dir(&dir).unwrap();
        let filename = "very-long-prefix-界尾.txt";
        fs::write_bytes(&dir.join(filename), b"x").unwrap();
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.right.visible = false;
        app.left.files.mode = 3;
        app.left.files.position_on(filename);
        let area = Rect::new(0, 0, 22, 15);
        let mut buf = Buffer::empty(area);
        render(&app, area, &mut buf);
        let rect = layout(&app, area).left.unwrap();
        let status = (1..rect.width - 1)
            .map(|x| buf.cell((x, rect.y + rect.height - 3)).unwrap().symbol())
            .collect::<String>();
        assert!(status.contains("界 尾 .txt"), "{status:?}");
        assert!(!status.contains("very-long"), "{status:?}");

        let mode = crate::config::PanelMode::from_form(
            &[
                String::new(),
                "NR".into(),
                "8".into(),
                "NR".into(),
                "8".into(),
            ],
            &[],
        );
        app.left.files.opt.panel_modes = vec![crate::config::PanelMode::default(); 10];
        app.left.files.opt.panel_modes[3] = mode;
        let mut buf = Buffer::empty(area);
        render(&app, area, &mut buf);
        let row = (1..rect.width - 1)
            .map(|x| buf.cell((x, rect.y + 3)).unwrap().symbol())
            .collect::<String>();
        assert!(row.contains("界 尾 .txt"), "{row:?}");
        fs::remove_tree(&dir).unwrap();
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
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.left.files.mode = 4;
        app.right.files.mode = 4;
        let area = Rect::new(0, 0, 100, 30);
        let mut buf = Buffer::empty(area);
        render(&app, area, &mut buf);
        let text = buffer_text(&buf);
        assert!(text.contains("hello.txt"), "{text}");
        assert!(text.contains("Help"), "{text}");
        let _ = fs::remove_tree(&dir);
    }

    #[test]
    fn brief_and_medium_address_entries_by_stripe_height() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-mode-stripes-{n}"));
        fs::create_dir(&dir).unwrap();
        for i in 0..40 {
            fs::write_bytes(&dir.join(format!("item{i:02}")), b"x").unwrap();
        }
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.right.visible = false;
        for (mode, stripes) in [(1, 3usize), (2, 2)] {
            app.left.files.mode = mode;
            let area = Rect::new(0, 0, 90, 15);
            let panel = layout(&app, area).left.unwrap();
            let mut buf = Buffer::empty(area);
            render(&app, area, &mut buf);
            let rows = panel.height as usize - 5;
            let at =
                |x: usize, y: usize| buf.cell((x as u16, y as u16)).unwrap().symbol().to_string();
            assert_eq!(at(1, 2), ".", "parent at item zero");
            let columns = app
                .left
                .files
                .panel_mode()
                .layout(panel.width as usize - 2)
                .columns;
            assert_eq!(at(1 + columns[1].1, 2), "i", "item rows at next stripe");
            assert_eq!(
                at(1 + columns[stripes - 1].1, 2 + rows - 1),
                "i",
                "last visible item"
            );
        }
        fs::remove_tree(&dir).unwrap();
    }

    #[test]
    fn owners_mode_shows_size_and_owner_in_far_order() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-mode-head-{n}"));
        fs::create_dir(&dir).unwrap();
        fs::write_bytes(&dir.join("item"), b"x").unwrap();
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.right.visible = false;
        app.left.files.mode = 8;
        let area = Rect::new(0, 0, 120, 15);
        let mut buf = Buffer::empty(area);
        render(&app, area, &mut buf);
        let text = buffer_text(&buf);
        let header = text.lines().nth(1).unwrap();
        assert!(header.find("Name").unwrap() < header.find("Size").unwrap());
        assert!(
            header.find("Size").unwrap() < header.find("Owner").unwrap(),
            "{header}"
        );
        fs::remove_tree(&dir).unwrap();
    }

    #[test]
    fn hiding_titles_and_status_expands_the_visible_rows() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-mode-visibility-{n}"));
        fs::create_dir(&dir).unwrap();
        for i in 0..20 {
            fs::write_bytes(&dir.join(format!("item{i:02}")), b"x").unwrap();
        }
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.right.visible = false;
        app.config.panel.column_titles = false;
        app.config.panel.status_line = false;
        app.left.files.mode = 1;
        let area = Rect::new(0, 0, 90, 15);
        let mut buf = Buffer::empty(area);
        render(&app, area, &mut buf);
        let panel = layout(&app, area).left.unwrap();
        let text = buffer_text(&buf);
        assert!(
            text.lines()
                .nth((panel.y + 1) as usize)
                .unwrap()
                .contains("..")
        );
        assert!(
            !text
                .lines()
                .nth((panel.y + 1) as usize)
                .unwrap()
                .contains("Name")
        );
        assert!(
            text.lines()
                .nth((panel.y + panel.height - 3) as usize)
                .unwrap()
                .contains("item")
        );
        fs::remove_tree(&dir).unwrap();
    }

    #[test]
    fn all_ten_modes_render_far_default_headers() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-mode-all-{n}"));
        fs::create_dir(&dir).unwrap();
        fs::write_bytes(&dir.join("item"), b"x").unwrap();
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.right.visible = false;
        let expected: [&[&str]; 10] = [
            &["Name", "Size", "Date"],
            &["Name"],
            &["Name"],
            &["Name", "Size", "Date", "Time"],
            &["Name", "Size"],
            &[
                "Name", "Size", "Alloc", "Write", "Created", "Accessed", "Attr",
            ],
            &["Name", "Description"],
            &["Name", "Size", "Description"],
            &["Name", "Size", "Owner"],
            &["Name", "Size", "Lin"],
        ];
        for (mode, labels) in expected.into_iter().enumerate() {
            app.left.files.set_view_mode(mode as u8);
            let area = Rect::new(0, 0, 140, 20);
            let mut buf = Buffer::empty(area);
            render(&app, area, &mut buf);
            let row = buffer_text(&buf).lines().nth(1).unwrap().to_string();
            for label in labels {
                assert!(row.contains(label), "mode {mode} missing {label}: {row}");
            }
        }
        fs::remove_tree(&dir).unwrap();
    }

    #[test]
    fn narrow_panel_clips_every_mode_inside_its_border() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-mode-narrow-{n}"));
        fs::create_dir(&dir).unwrap();
        fs::write_bytes(&dir.join("very-long-file-name.txt"), b"x").unwrap();
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.config.split = 25;
        let area = Rect::new(0, 0, 40, 14);
        for mode in 0..10 {
            app.left.files.set_view_mode(mode);
            let panel = layout(&app, area).left.unwrap();
            let mut buf = Buffer::empty(area);
            render(&app, area, &mut buf);
            for y in 1..panel.height - 1 {
                assert_eq!(
                    buf.cell((panel.x + panel.width - 1, y)).unwrap().symbol(),
                    "║",
                    "mode {mode}, y {y}"
                );
            }
        }
        fs::remove_tree(&dir).unwrap();
    }

    #[test]
    fn active_fullscreen_panel_owns_the_screen() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-mode-full-{n}"));
        fs::create_dir(&dir).unwrap();
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.left.files.set_view_mode(5);
        app.right.files.set_view_mode(7);
        let area = Rect::new(0, 0, 90, 20);
        app.active = SideId::Left;
        assert_eq!(layout(&app, area).left.unwrap().width, 90);
        assert!(layout(&app, area).right.is_none());
        app.active = SideId::Right;
        assert_eq!(layout(&app, area).right.unwrap().width, 90);
        assert!(layout(&app, area).left.is_none());
        fs::remove_tree(&dir).unwrap();
    }

    #[test]
    fn alternative_full_marks_selected_name_and_right_aligns_status_name() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-mode-flags-{n}"));
        fs::create_dir(&dir).unwrap();
        fs::write_bytes(&dir.join("item"), b"x").unwrap();
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.right.visible = false;
        app.left.files.set_view_mode(0);
        app.left.files.position_on("item");
        app.left.files.current_mut().unwrap().selected = true;
        let area = Rect::new(0, 0, 80, 15);
        let mut buf = Buffer::empty(area);
        render(&app, area, &mut buf);
        let panel = layout(&app, area).left.unwrap();
        let text = buffer_text(&buf);
        assert!(text.lines().nth(3).unwrap().contains("√ item"), "{text}");
        let status = (panel.x..panel.right())
            .map(|x| buf.cell((x, panel.bottom() - 3)).unwrap().symbol())
            .collect::<String>();
        assert!(status.ends_with("item║"), "{status}");
        fs::remove_tree(&dir).unwrap();
    }

    #[test]
    fn file_description_modes_render_decoded_records_in_description_sort_order() {
        let dir = fs::TestScratchDir::new();
        for name in ["a", "z"] {
            fs::write_bytes(&dir.file(name), b"x").unwrap();
        }
        fs::write_bytes(&dir.file("Descript.ion"), b"\xef\xbb\xbfa Last record\nz First record\n continuation\n").unwrap();
        let mut app = App::fresh(dir.0.clone(), dir.0.clone());
        app.right.visible = false;
        app.set_sort(crate::config::SortBy::Description);
        let area = Rect::new(0, 0, 100, 16);
        for mode in [6, 7] {
            app.left.files.set_view_mode(mode);
            let mut buf = Buffer::empty(area);
            render(&app, area, &mut buf);
            let screen = buffer_text(&buf);
            let first = screen.find("First record").unwrap();
            let last = screen.find("Last record").unwrap();
            assert!(first < last, "{screen}");
            assert!(!screen.contains("continuation"));
        }
    }

    #[test]
    fn sorted_date_and_description_headers_follow_visible_columns() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rc-mode-sort-title-{n}"));
        fs::create_dir(&dir).unwrap();
        let mut app = App::fresh(dir.clone(), dir.clone());
        app.right.visible = false;
        let area = Rect::new(0, 0, 100, 15);
        app.left.files.set_view_mode(3);
        app.left.files.opt.sort = crate::config::SortBy::Write;
        let mut buf = Buffer::empty(area);
        render(&app, area, &mut buf);
        assert!(buffer_text(&buf).lines().nth(1).unwrap().contains("Date↓"));
        app.left.files.set_view_mode(7);
        app.left.files.opt.sort = crate::config::SortBy::Description;
        let mut buf = Buffer::empty(area);
        render(&app, area, &mut buf);
        assert!(
            buffer_text(&buf)
                .lines()
                .nth(1)
                .unwrap()
                .contains("Description↓")
        );
        fs::remove_tree(&dir).unwrap();
    }
}
