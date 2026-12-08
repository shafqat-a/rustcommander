//! Key cells and their English titles from Far's key bar.
use super::KeyGroup;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyArea {
    Shell,
    Info,
    Quick,
    Tree,
    Viewer,
    Editor,
    Help,
    FolderTree,
}

pub fn group_labels(area: KeyArea, group: KeyGroup) -> [String; 12] {
    let prefix = match area {
        KeyArea::Shell => "M",
        KeyArea::Info => "MInfo",
        KeyArea::Quick => "MQView",
        KeyArea::Tree => "MKBTree",
        KeyArea::Viewer => "MView",
        KeyArea::Editor => "MEdit",
        KeyArea::Help => "MHelp",
        KeyArea::FolderTree => "MFolderTree",
    };
    let modifier = match group {
        KeyGroup::Main => "",
        KeyGroup::Shift => "Shift",
        KeyGroup::Ctrl => "Ctrl",
        KeyGroup::Alt => "Alt",
        KeyGroup::CtrlAlt => "CtrlAlt",
        KeyGroup::CtrlShift => "CtrlShift",
        KeyGroup::AltShift => "AltShift",
        KeyGroup::CtrlAltShift => "CtrlAltShift",
    };
    std::array::from_fn(|i| crate::lang::msg(&format!("{prefix}{modifier}F{}", i + 1)))
}

pub struct KeyCell {
    pub number: u8,
    pub start: u16,
    pub end: u16,
    pub label_width: u16,
}

/// Far reserves six cells per label and one separator. Extra cells are distributed
/// against twelfths of the whole row, even when a two-digit button begins later.
pub fn cells(width: u16) -> Vec<KeyCell> {
    let mut cells = Vec::with_capacity(12);
    let mut start = 0u32;
    let width = u32::from(width);
    let mut extra = width.saturating_sub(98);
    for number in 1..=12u8 {
        let digits = if number < 10 { 1 } else { 2 };
        if start >= width {
            break;
        }
        let min_end = start + digits + 7;
        let expand = (u32::from(number) * width / 12)
            .saturating_sub(min_end)
            .min(extra);
        extra -= expand;
        let end = min_end + expand;
        cells.push(KeyCell {
            number,
            start: start as u16,
            end: end.min(width) as u16,
            label_width: (end - start - digits - 1).min(width.saturating_sub(start + digits))
                as u16,
        });
        start = end;
    }
    cells
}

pub fn fit_label(label: &str, width: u16) -> String {
    use unicode_width::UnicodeWidthStr;
    let mut parts = label.split('|');
    let base = parts.next().unwrap_or_default();
    if base.is_empty() {
        return label.to_owned();
    }
    let room = usize::from(width).saturating_sub(base.width());
    let suffix = parts
        .take_while(|part| part.width() <= room)
        .max_by_key(|part| part.width())
        .unwrap_or("");
    format!("{base}{suffix}")
}

#[derive(Clone, Debug, Default)]
pub struct CustomLabels(std::collections::HashMap<(KeyArea, KeyGroup, u8), String>);

impl CustomLabels {
    pub fn load(db: &crate::configdb::ConfigDb, language: &str) -> Self {
        let mut labels = Self::default();
        for (area, name) in [
            (KeyArea::Shell, "Shell"),
            (KeyArea::Info, "Info"),
            (KeyArea::Quick, "QView"),
            (KeyArea::Tree, "Tree"),
            (KeyArea::FolderTree, "FindFolder"),
            (KeyArea::Viewer, "Viewer"),
            (KeyArea::Editor, "Editor"),
            (KeyArea::Help, "Help"),
        ] {
            let section = format!("KeyBarLabels.{language}.{name}");
            for (chord, title) in db.list_strings(&section).unwrap_or_default() {
                if !title.is_empty() {
                    if let Some((group, number)) = parse_chord(&chord) {
                        labels.0.insert((area, group, number), title);
                    }
                }
            }
        }
        labels
    }

    pub fn apply(&self, area: KeyArea, group: KeyGroup, labels: &mut [String; 12]) {
        for (i, label) in labels.iter_mut().enumerate() {
            if let Some(custom) = self.0.get(&(area, group, i as u8 + 1)) {
                label.clone_from(custom);
            }
        }
    }
}

fn parse_chord(name: &str) -> Option<(KeyGroup, u8)> {
    let name = name.to_ascii_lowercase();
    let (mut mods, suffix) = name.rsplit_once('f')?;
    let number = suffix.parse().ok().filter(|n| (1..=12).contains(n))?;
    let (mut ctrl, mut alt, mut shift) = (false, false, false);
    while !mods.is_empty() {
        if let Some(rest) = mods.strip_prefix("ctrl") {
            ctrl = true;
            mods = rest;
        } else if let Some(rest) = mods.strip_prefix("alt") {
            alt = true;
            mods = rest;
        } else if let Some(rest) = mods.strip_prefix("shift") {
            shift = true;
            mods = rest;
        } else {
            return None;
        }
    }
    Some((KeyGroup::from_mods(ctrl, alt, shift), number))
}
