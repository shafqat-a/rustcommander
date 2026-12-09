//! The Far highlighting dialog uses one non-focusable user control with four sample rows.
use super::{
    Control, Dialog, DialogBuilder, DialogCommand, DialogResult, ItemId, UserControl, UserItem,
};
use crate::{
    config::HighlightRule,
    filefilterparams::{HighlightColors, RuleColor},
    interf,
    palette::Palette,
    state::App,
    widgets::{Modal, VItem, VMenu, WidgetOut},
};
use ratatui::{buffer::Buffer, layout::Rect};
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Debug, PartialEq, Eq)]
struct HighlightPreview {
    colors: HighlightColors,
    mark: ItemId,
    foreground: ItemId,
    original_mark: String,
    original_fg: u8,
}

impl DialogBuilder {
    pub(crate) fn highlight_preview(
        &mut self,
        rule: &HighlightRule,
        mark: ItemId,
        foreground: ItemId,
    ) {
        let mut colors = rule.colors.clone();
        if rule.legacy_fg && colors.states[0].file == RuleColor::default() {
            colors.states[0].file.foreground = Some(u32::from(rule.fg));
            colors.states[0].file.flags |= 1;
        }
        self.user_control(HighlightPreview {
            colors,
            mark,
            foreground,
            original_fg: rule.fg,
            original_mark: rule.mark.clone(),
        });
    }
}

impl Dialog {
    fn edit_text(&self, id: ItemId) -> &str {
        match &self.items[id.0].control {
            Control::Edit(edit) => &edit.text,
            _ => unreachable!(),
        }
    }
    pub(super) fn highlight_colors(&self) -> Option<HighlightColors> {
        self.items.iter().find_map(|item| match &item.control {
            Control::User(user) => user
                .downcast_ref::<HighlightPreview>()
                .map(|preview| preview.draft(self)),
            _ => None,
        })
    }
}

impl HighlightPreview {
    fn draft(&self, dialog: &Dialog) -> HighlightColors {
        let mut colors = self.colors.clone();
        let mark = dialog.edit_text(self.mark);
        if mark != self.original_mark {
            colors.mark = mark.into();
            colors.inherit_mark = mark.is_empty();
        }
        let fg = dialog
            .edit_text(self.foreground)
            .trim()
            .parse::<i64>()
            .unwrap_or(0)
            .clamp(0, 15) as u8;
        if fg != self.original_fg {
            colors.states[0].file.foreground = Some(u32::from(fg));
            colors.states[0].file.flags |= 1;
        }
        colors
    }
}

impl UserControl for HighlightPreview {
    fn size(&self) -> (u16, u16) {
        (15, 4)
    }
    fn render(&self, dialog: &Dialog, bounds: Rect, first: usize, buf: &mut Buffer, pal: &Palette) {
        let colors = self.draft(dialog);
        let sample = crate::lang::msg("MHighlightExample");
        for row in 0..bounds.height {
            let y = bounds.y + row;
            let resolved = crate::hilight::resolve_colors(&colors, first + usize::from(row), pal);
            interf::put_clip(buf, bounds.x, y, bounds.width, "║", pal.panel);
            if bounds.width < 2 {
                continue;
            }
            let inner = bounds.width - 2;
            let mark = interf::truncate(&resolved.mark, usize::from(inner));
            let mark_width = mark.width() as u16;
            interf::put_clip(buf, bounds.x + 1, y, inner, &mark, resolved.mark_style);
            let remaining = inner - mark_width;
            let text = interf::pad_fit(&sample, usize::from(remaining), false);
            interf::put_clip(
                buf,
                bounds.x + 1 + mark_width,
                y,
                remaining,
                &text,
                resolved.file_style,
            );
            interf::put(buf, bounds.right() - 1, y, "│", pal.panel);
        }
    }

    fn click(&self, dialog: &Dialog, column: usize, row: usize) -> WidgetOut {
        let mark = column == 1 && !dialog.edit_text(self.mark).is_empty();
        WidgetOut::Command(DialogCommand::HighlightColor(row * 2 + usize::from(mark)))
    }
}

const COMPONENTS: [&str; 8] = [
    "Normal file",
    "Normal mark",
    "Selected file",
    "Selected mark",
    "Cursor file",
    "Cursor mark",
    "Selected cursor file",
    "Selected cursor mark",
];
const STYLES: [(&str, u64); 9] = [
    ("Inherit style", 4),
    ("Bold", 1 << 60),
    ("Overline", 1 << 56),
    ("Italic", 1 << 61),
    ("Strikeout", 1 << 57),
    ("Dim", 1 << 58),
    ("Blink", 1 << 59),
    ("Reverse", 1 << 52),
    ("Hidden", 1 << 53),
];
const UNDERLINES: [(&str, u64); 6] = [
    ("None", 0),
    ("Single", 1 << 62),
    ("Double", 1 << 63),
    ("Curly", 3 << 62),
    ("Dotted", 1 << 54),
    ("Dashed", (1 << 54) | (1 << 62)),
];
const UNDERLINE: u64 = 0xc040_0000_0000_0000;
fn component(colors: &mut HighlightColors, i: usize) -> &mut RuleColor {
    if i % 2 == 0 {
        &mut colors.states[i / 2].file
    } else {
        &mut colors.states[i / 2].mark
    }
}
pub(crate) fn components(app: &mut App) {
    let items = COMPONENTS
        .iter()
        .enumerate()
        .map(|(i, s)| VItem::item(&i.to_string(), s, ""))
        .collect();
    app.modal.push(Modal::List(VMenu::new(
        "highlight.components",
        "Colors",
        items,
    )));
}

fn format_channel(value: Option<u32>, indexed: bool) -> String {
    match value {
        None => String::new(),
        Some(v) if indexed || v <= 255 => (v as u8).to_string(),
        Some(v) => format!(
            "#{:02X}{:02X}{:02X}",
            v as u8,
            (v >> 8) as u8,
            (v >> 16) as u8
        ),
    }
}
fn parse_channel(text: &str) -> Result<(Option<u32>, bool), String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok((None, false));
    }
    if let Some(hex) = text
        .strip_prefix('#')
        .filter(|s| s.len() == 6 && s.is_ascii())
    {
        if let Ok(rgb) = u32::from_str_radix(hex, 16) {
            return Ok((
                Some(0xff00_0000 | ((rgb & 255) << 16) | (rgb & 0xff00) | (rgb >> 16)),
                false,
            ));
        }
    } else if let Ok(index) = text.parse::<u8>() {
        return Ok((Some(0xff00_0000 | u32::from(index)), true));
    }
    Err("Enter a palette index from 0 to 255, #RRGGBB, or leave the color empty to inherit.".into())
}

pub(crate) fn open(app: &mut App, i: usize) {
    let Some(title) = COMPONENTS.get(i) else {
        return;
    };
    let Some(Modal::Dialog(parent)) = app.modal.last() else {
        return;
    };
    let Some(mut colors) = parent.highlight_colors() else {
        return;
    };
    let color = *component(&mut colors, i);
    let mut dialog = DialogBuilder::new(&format!("highlight.color.{i}"), title, 56);
    dialog.label("Palette index, #RRGGBB, or empty to inherit");
    let fields = [
        ("&Foreground", color.foreground, 1),
        ("&Background", color.background, 2),
        ("&Underline color", color.underline, 8),
    ]
    .map(|(title, value, flag)| {
        dialog.edit(title, &format_channel(value, color.flags & flag != 0))
    });
    for (label, flag) in STYLES {
        dialog.checkbox(label, color.flags & flag != 0);
    }
    dialog.value_combo(
        "Underline",
        UNDERLINES
            .iter()
            .map(|(label, bits)| (*bits as i64, (*label).into()))
            .collect(),
        (color.flags & UNDERLINE) as i64,
    );
    dialog.ok_cancel();
    dialog.on_close(move |d, button| {
        if button.is_some() {
            for field in fields {
                parse_channel(d.edit_text(field))?;
            }
        }
        Ok(())
    });
    app.modal.push(Modal::Dialog(dialog.build()));
}

pub(crate) fn accept(app: &mut App, result: DialogResult) {
    let Some(i) = result
        .id
        .strip_prefix("highlight.color.")
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|&i| i < 8)
    else {
        return;
    };
    let Some(Modal::Dialog(parent)) = app.modal.last_mut() else {
        return;
    };
    let Some(mut colors) = parent.highlight_colors() else {
        return;
    };
    let color = component(&mut colors, i);
    let original = *color;
    for ((flag, channel), text) in [
        (1, &mut color.foreground),
        (2, &mut color.background),
        (8, &mut color.underline),
    ]
    .into_iter()
    .zip(&result.texts)
    {
        if format_channel(*channel, color.flags & flag != 0) == *text {
            continue;
        }
        let Ok((value, indexed)) = parse_channel(text) else {
            return;
        };
        *channel = value;
        if indexed {
            color.flags |= flag;
        } else {
            color.flags &= !flag;
        }
    }
    for ((_, flag), checked) in STYLES.into_iter().zip(&result.checks) {
        if *checked {
            color.flags |= flag;
        } else {
            color.flags &= !flag;
        }
    }
    if let Some(value) = result.combo_values.first() {
        color.flags = (color.flags & !UNDERLINE) | (*value as u64 & UNDERLINE);
    }
    if *color == original {
        return;
    }
    color.defined = true;
    let mut fg = None;
    if i == 0 && color.flags & 1 != 0 {
        fg = color.foreground.map(|v| v as u8).filter(|v| *v < 16);
    }
    let Some((index, mut preview)) =
        parent
            .items
            .iter()
            .enumerate()
            .find_map(|(i, item)| match &item.control {
                Control::User(user) => user
                    .downcast_ref::<HighlightPreview>()
                    .cloned()
                    .map(|preview| (i, preview)),
                _ => None,
            })
    else {
        return;
    };
    if let (Some(value), Control::Edit(edit)) =
        (fg, &mut parent.items[preview.foreground.0].control)
    {
        edit.clear();
        edit.insert(&value.to_string());
    }
    let original_fg = parent
        .edit_text(preview.foreground)
        .trim()
        .parse::<i64>()
        .unwrap_or(0)
        .clamp(0, 15) as u8;
    preview.original_mark = parent.edit_text(preview.mark).to_owned();
    preview.colors = colors;
    preview.original_fg = original_fg;
    parent.items[index].control = Control::User(UserItem::new(preview));
}
