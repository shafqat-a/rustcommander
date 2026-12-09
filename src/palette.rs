//! Far Manager palette. Index values match `palette.cpp` (0 black … 15 white).

use ratatui::style::{Color, Modifier, Style};

#[derive(Clone, Debug)]
pub struct Palette {
    pub menu_box: Style,
    pub menu_title: Style,
    pub hmenu: Style,
    pub hmenu_sel: Style,
    pub hmenu_hot: Style,
    pub hmenu_hot_sel: Style,
    pub panel: Style,
    pub panel_sel: Style,
    pub panel_cursor: Style,
    pub panel_cursor_sel: Style,
    pub panel_title: Style,
    pub panel_title_sel: Style,
    pub panel_col: Style,
    pub panel_total: Style,
    pub panel_info: Style,
    pub panel_sel_info: Style,
    pub panel_box: Style,
    pub panel_box_sel: Style,
    pub dialog: Style,
    pub dialog_hot: Style,
    pub dialog_box: Style,
    pub dialog_edit: Style,
    pub dialog_edit_sel: Style,
    pub dialog_btn: Style,
    pub dialog_btn_sel: Style,
    pub dialog_btn_hot: Style,
    pub dialog_btn_hot_sel: Style,
    pub dialog_disabled: Style,
    pub warn: Style,
    pub warn_hot: Style,
    pub warn_btn: Style,
    pub warn_btn_sel: Style,
    pub warn_btn_hot: Style,
    pub warn_btn_hot_sel: Style,
    pub key_num: Style,
    pub key_text: Style,
    pub key_bg: Style,
    pub cmdline: Style,
    pub cmdline_sel: Style,
    pub clock: Style,
    pub viewer: Style,
    pub viewer_status: Style,
    pub editor: Style,
    pub editor_status: Style,
    pub editor_ln: Style,
    pub help: Style,
    pub help_hot: Style,
    pub help_topic: Style,
    pub help_topic_sel: Style,
    pub dir: Style,
    pub exec: Style,
    pub archive: Style,
    pub hidden: Style,
    pub link: Style,
    pub marked: Style,
}

pub fn scheme(name: &str) -> Palette {
    match name {
        "black" => black(),
        "midnight" => midnight(),
        "white" => white(),
        _ => far_default(),
    }
}

fn far_default() -> Palette {
    Palette {
        menu_box: s(15, 3),
        menu_title: s(15, 3),
        hmenu: s(0, 3),
        hmenu_sel: s(15, 0),
        hmenu_hot: s(14, 3),
        hmenu_hot_sel: s(14, 0),
        panel: s(11, 1),
        panel_sel: s(14, 1),
        panel_cursor: s(0, 3),
        panel_cursor_sel: s(14, 3),
        panel_title: s(11, 1),
        panel_title_sel: s(0, 3),
        panel_col: s(14, 1),
        panel_total: s(11, 1),
        panel_info: s(14, 1),
        panel_sel_info: s(14, 3),
        panel_box: s(11, 1),
        panel_box_sel: s(15, 1),
        dialog: s(0, 7),
        dialog_hot: s(14, 7),
        dialog_box: s(0, 7),
        dialog_edit: s(0, 3),
        dialog_edit_sel: s(15, 0),
        dialog_btn: s(0, 7),
        dialog_btn_sel: s(0, 3),
        dialog_btn_hot: s(14, 7),
        dialog_btn_hot_sel: s(14, 3),
        dialog_disabled: s(8, 7),
        warn: s(15, 4),
        warn_hot: s(14, 4),
        warn_btn: s(15, 4),
        warn_btn_sel: s(0, 7),
        warn_btn_hot: s(14, 4),
        warn_btn_hot_sel: s(14, 7),
        key_num: s(7, 0),
        key_text: s(0, 3),
        key_bg: s(7, 0),
        cmdline: s(7, 0),
        cmdline_sel: s(0, 3),
        clock: s(0, 3),
        viewer: s(11, 1),
        viewer_status: s(0, 3),
        editor: s(11, 1),
        editor_status: s(0, 3),
        editor_ln: s(7, 1),
        help: s(0, 3),
        help_hot: s(15, 3),
        help_topic: s(14, 3),
        help_topic_sel: s(15, 0),
        dir: s(15, 1),
        exec: s(10, 1),
        archive: s(13, 1),
        hidden: s(8, 1),
        link: s(11, 1),
        marked: s(14, 1),
    }
}

fn black() -> Palette {
    let mut p = far_default();
    let panel = s(7, 0);
    p.panel = panel;
    p.panel_box = s(8, 0);
    p.panel_box_sel = s(15, 0);
    p.panel_title = s(8, 0);
    p.panel_title_sel = s(0, 7);
    p.panel_col = s(14, 0);
    p.panel_total = panel;
    p.panel_cursor = s(0, 7);
    p.panel_cursor_sel = s(14, 7);
    p.panel_info = s(14, 0);
    p.panel_sel = s(14, 0);
    p.dir = s(15, 0);
    p.exec = s(10, 0);
    p.archive = s(13, 0);
    p.hidden = s(8, 0);
    p.link = s(11, 0);
    p.marked = s(14, 0);
    p.viewer = panel;
    p.editor = panel;
    p.editor_ln = s(8, 0);
    p
}

fn midnight() -> Palette {
    let mut p = far_default();
    p.panel = s(15, 1);
    p.panel_box = s(3, 1);
    p.panel_box_sel = s(11, 1);
    p.dir = s(14, 1);
    p
}

fn white() -> Palette {
    let mut p = far_default();
    p.panel = s(0, 15);
    p.panel_box = s(8, 15);
    p.panel_box_sel = s(0, 15);
    p.panel_title = s(8, 15);
    p.panel_title_sel = s(15, 0);
    p.panel_col = s(4, 15);
    p.panel_total = s(0, 15);
    p.panel_cursor = s(15, 1);
    p.panel_cursor_sel = s(14, 1);
    p.panel_info = s(4, 15);
    p.panel_sel = s(4, 15);
    p.dir = s(1, 15);
    p.exec = s(2, 15);
    p.archive = s(5, 15);
    p.hidden = s(8, 15);
    p.link = s(3, 15);
    p.marked = s(4, 15);
    p.viewer = s(0, 15);
    p.editor = s(0, 15);
    p.editor_ln = s(8, 15);
    p
}

pub fn s(fg: u8, bg: u8) -> Style {
    Style::default().fg(ansi(fg)).bg(ansi(bg))
}

/// 24-byte little-endian FarColor. Flags are `0x0F`. Indexes sit at bytes 8 and 12.
pub fn index_color(fg: u8, bg: u8) -> [u8; 24] {
    let mut blob = [0u8; 24];
    blob[0] = 0x0F;
    blob[8] = fg & 15;
    blob[11] = 0xFF;
    blob[12] = bg & 15;
    blob[15] = 0xFF;
    blob
}

pub fn color_indexes(blob: &[u8]) -> Option<(u8, u8)> {
    if blob.len() < 24 {
        return None;
    }
    Some((blob[8] & 15, blob[12] & 15))
}

pub fn color_index(color: Option<Color>) -> u8 {
    match color {
        Some(Color::Black) => 0,
        Some(Color::Blue) => 1,
        Some(Color::Green) => 2,
        Some(Color::Cyan) => 3,
        Some(Color::Red) => 4,
        Some(Color::Magenta) => 5,
        Some(Color::Rgb(170, 85, 0)) => 6,
        Some(Color::Gray) => 7,
        Some(Color::DarkGray) => 8,
        Some(Color::LightBlue) => 9,
        Some(Color::LightGreen) => 10,
        Some(Color::LightCyan) => 11,
        Some(Color::LightRed) => 12,
        Some(Color::LightMagenta) => 13,
        Some(Color::LightYellow) => 14,
        Some(Color::White) => 15,
        Some(Color::Indexed(index)) => index & 15,
        _ => 7,
    }
}

/// Palette fields the scheme paints that have a `palette.cpp` name.
/// `panel` is `Panel.Text`. File colors and the selected panel box have none.
pub fn drawn_rows(pal: &Palette) -> Vec<(&'static str, u8, u8)> {
    let mut rows = Vec::with_capacity(45);
    let mut push = |name: &'static str, style: Style| {
        rows.push((name, color_index(style.fg), color_index(style.bg)));
    };
    push("Menu.Box", pal.menu_box);
    push("Menu.Title", pal.menu_title);
    push("HMenu.Text", pal.hmenu);
    push("HMenu.Text.Selected", pal.hmenu_sel);
    push("HMenu.Highlight", pal.hmenu_hot);
    push("HMenu.Highlight.Selected", pal.hmenu_hot_sel);
    push("Panel.Text", pal.panel);
    push("Panel.Text.Selected", pal.panel_sel);
    push("Panel.Text.Info", pal.panel_info);
    push("Panel.Cursor", pal.panel_cursor);
    push("Panel.Cursor.Selected", pal.panel_cursor_sel);
    push("Panel.Title", pal.panel_title);
    push("Panel.Title.Selected", pal.panel_title_sel);
    push("Panel.Title.Column", pal.panel_col);
    push("Panel.Info.Total", pal.panel_total);
    push("Panel.Info.Selected", pal.panel_sel_info);
    push("Panel.Box", pal.panel_box);
    push("Dialog.Text", pal.dialog);
    push("Dialog.Text.Highlight", pal.dialog_hot);
    push("Dialog.Box", pal.dialog_box);
    push("Dialog.Edit", pal.dialog_edit);
    push("Dialog.Edit.Selected", pal.dialog_edit_sel);
    push("Dialog.Button", pal.dialog_btn);
    push("Dialog.Button.Selected", pal.dialog_btn_sel);
    push("Dialog.Button.Highlight", pal.dialog_btn_hot);
    push("Dialog.Button.Highlight.Selected", pal.dialog_btn_hot_sel);
    push("Dialog.Disabled", pal.dialog_disabled);
    push("WarnDialog.Text", pal.warn);
    push("WarnDialog.Text.Highlight", pal.warn_hot);
    push("WarnDialog.Button", pal.warn_btn);
    push("WarnDialog.Button.Selected", pal.warn_btn_sel);
    push("WarnDialog.Button.Highlight", pal.warn_btn_hot);
    push("WarnDialog.Button.Highlight.Selected", pal.warn_btn_hot_sel);
    push("Keybar.Num", pal.key_num);
    push("Keybar.Text", pal.key_text);
    push("Keybar.Background", pal.key_bg);
    push("CommandLine", pal.cmdline);
    push("CommandLine.Selected", pal.cmdline_sel);
    push("Clock", pal.clock);
    push("Viewer.Text", pal.viewer);
    push("Viewer.Status", pal.viewer_status);
    push("Editor.Text", pal.editor);
    push("Editor.Status", pal.editor_status);
    push("Editor.LineNumbers", pal.editor_ln);
    push("Help.Text", pal.help);
    push("Help.Text.Highlight", pal.help_hot);
    push("Help.Topic", pal.help_topic);
    push("Help.Topic.Selected", pal.help_topic_sel);
    rows
}

pub fn drawn_index(pal: &Palette, name: &str) -> Option<(u8, u8)> {
    drawn_rows(pal)
        .into_iter()
        .find(|(row, _, _)| *row == name)
        .map(|(_, fg, bg)| (fg, bg))
}

pub fn ansi(i: u8) -> Color {
    match i & 15 {
        0 => Color::Black,
        1 => Color::Blue,
        2 => Color::Green,
        3 => Color::Cyan,
        4 => Color::Red,
        5 => Color::Magenta,
        6 => Color::Rgb(170, 85, 0),
        7 => Color::Gray,
        8 => Color::DarkGray,
        9 => Color::LightBlue,
        10 => Color::LightGreen,
        11 => Color::LightCyan,
        12 => Color::LightRed,
        13 => Color::LightMagenta,
        14 => Color::LightYellow,
        _ => Color::White,
    }
}

pub fn with_bold(style: Style) -> Style {
    style.add_modifier(Modifier::BOLD)
}
