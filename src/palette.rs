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
