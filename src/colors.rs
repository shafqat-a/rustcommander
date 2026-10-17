//! Rows `SetColors` shows, named the way `palette.cpp` stores them.

struct Leaf {
    msg: &'static str,
    name: &'static str,
    fg: u8,
    bg: u8,
}

enum Node {
    Leaf(Leaf),
    Group {
        msg: &'static str,
        id: &'static str,
        items: &'static [Node],
    },
}

const fn leaf(msg: &'static str, name: &'static str, fg: u8, bg: u8) -> Node {
    Node::Leaf(Leaf { msg, name, fg, bg })
}

const fn group_node(msg: &'static str, id: &'static str, items: &'static [Node]) -> Node {
    Node::Group { msg, id, items }
}

pub enum Row {
    Leaf {
        msg: &'static str,
        name: &'static str,
    },
    Group {
        msg: &'static str,
        id: &'static str,
    },
}

static PANEL: &[Node] = &[
    leaf("MSetColorPanelNormal", "Panel.Text", 11, 1),
    leaf("MSetColorPanelSelected", "Panel.Text.Selected", 14, 1),
    leaf("MSetColorPanelHighlightedText", "Panel.Text.Highlight", 7, 1),
    leaf("MSetColorPanelHighlightedInfo", "Panel.Text.Info", 14, 1),
    leaf("MSetColorPanelDragging", "Panel.DragText", 14, 3),
    leaf("MSetColorPanelBox", "Panel.Box", 11, 1),
    leaf("MSetColorPanelNormalCursor", "Panel.Cursor", 0, 3),
    leaf("MSetColorPanelSelectedCursor", "Panel.Cursor.Selected", 14, 3),
    leaf("MSetColorPanelNormalTitle", "Panel.Title", 11, 1),
    leaf("MSetColorPanelSelectedTitle", "Panel.Title.Selected", 0, 3),
    leaf("MSetColorPanelColumnTitle", "Panel.Title.Column", 14, 1),
    leaf("MSetColorPanelTotalInfo", "Panel.Info.Total", 11, 1),
    leaf("MSetColorPanelSelectedInfo", "Panel.Info.Selected", 14, 3),
    leaf("MSetColorPanelScrollbar", "Panel.Scrollbar", 11, 1),
    leaf("MSetColorPanelScreensNumber", "Panel.ScreensNumber", 11, 0),
];

static LIST_NORMAL: &[Node] = &[
    leaf("MSetColorDialogListText", "Dialog.List.Text", 0, 7),
    leaf("MSetColorDialogListHighLight", "Dialog.List.Highlight", 14, 7),
    leaf("MSetColorDialogListSelectedText", "Dialog.List.Text.Selected", 15, 0),
    leaf(
        "MSetColorDialogListSelectedHighLight",
        "Dialog.List.Highlight.Selected",
        14,
        0,
    ),
    leaf("MSetColorDialogListDisabled", "Dialog.List.Disabled", 8, 7),
    leaf("MSetColorDialogListBox", "Dialog.List.Box", 0, 7),
    leaf("MSetColorDialogListTitle", "Dialog.List.Title", 0, 7),
    leaf("MSetColorDialogListScrollBar", "Dialog.List.Scrollbar", 0, 7),
    leaf("MSetColorDialogListArrows", "Dialog.List.Arrows", 14, 7),
    leaf(
        "MSetColorDialogListArrowsSelected",
        "Dialog.List.Arrows.Selected",
        14,
        0,
    ),
    leaf(
        "MSetColorDialogListArrowsDisabled",
        "Dialog.List.Arrows.Disabled",
        8,
        7,
    ),
    leaf("MSetColorDialogListGrayed", "Dialog.List.GrayText", 8, 7),
    leaf(
        "MSetColorDialogSelectedListGrayed",
        "Dialog.List.GrayText.Selected",
        7,
        0,
    ),
];

static LIST_WARN: &[Node] = &[
    leaf("MSetColorDialogListText", "WarnDialog.List.Text", 15, 4),
    leaf("MSetColorDialogListHighLight", "WarnDialog.List.Highlight", 14, 4),
    leaf(
        "MSetColorDialogListSelectedText",
        "WarnDialog.List.Text.Selected",
        0,
        7,
    ),
    leaf(
        "MSetColorDialogListSelectedHighLight",
        "WarnDialog.List.Highlight.Selected",
        14,
        7,
    ),
    leaf("MSetColorDialogListDisabled", "WarnDialog.List.Disabled", 8, 4),
    leaf("MSetColorDialogListBox", "WarnDialog.List.Box", 15, 4),
    leaf("MSetColorDialogListTitle", "WarnDialog.List.Title", 15, 4),
    leaf("MSetColorDialogListScrollBar", "WarnDialog.List.Scrollbar", 15, 4),
    leaf("MSetColorDialogListArrows", "WarnDialog.List.Arrows", 14, 4),
    leaf(
        "MSetColorDialogListArrowsSelected",
        "WarnDialog.List.Arrows.Selected",
        14,
        7,
    ),
    leaf(
        "MSetColorDialogListArrowsDisabled",
        "WarnDialog.List.Arrows.Disabled",
        8,
        4,
    ),
    leaf("MSetColorDialogListGrayed", "WarnDialog.List.GrayText", 8, 4),
    leaf(
        "MSetColorDialogSelectedListGrayed",
        "WarnDialog.List.GrayText.Selected",
        0,
        7,
    ),
];

static COMBO_NORMAL: &[Node] = &[
    leaf("MSetColorDialogListText", "Dialog.Combo.Text", 15, 3),
    leaf("MSetColorDialogListHighLight", "Dialog.Combo.Highlight", 14, 3),
    leaf(
        "MSetColorDialogListSelectedText",
        "Dialog.Combo.Text.Selected",
        15,
        0,
    ),
    leaf(
        "MSetColorDialogListSelectedHighLight",
        "Dialog.Combo.Highlight.Selected",
        14,
        0,
    ),
    leaf("MSetColorDialogListDisabled", "Dialog.Combo.Disabled", 8, 3),
    leaf("MSetColorDialogListBox", "Dialog.Combo.Box", 15, 3),
    leaf("MSetColorDialogListTitle", "Dialog.Combo.Title", 15, 3),
    leaf("MSetColorDialogListScrollBar", "Dialog.Combo.Scrollbar", 15, 3),
    leaf("MSetColorDialogListArrows", "Dialog.Combo.Arrows", 14, 3),
    leaf(
        "MSetColorDialogListArrowsSelected",
        "Dialog.Combo.Arrows.Selected",
        14,
        0,
    ),
    leaf(
        "MSetColorDialogListArrowsDisabled",
        "Dialog.Combo.Arrows.Disabled",
        8,
        3,
    ),
    leaf("MSetColorDialogListGrayed", "Dialog.Combo.GrayText", 8, 3),
    leaf(
        "MSetColorDialogSelectedListGrayed",
        "Dialog.Combo.GrayText.Selected",
        7,
        0,
    ),
];

static COMBO_WARN: &[Node] = &[
    leaf("MSetColorDialogListText", "WarnDialog.Combo.Text", 15, 3),
    leaf("MSetColorDialogListHighLight", "WarnDialog.Combo.Highlight", 14, 3),
    leaf(
        "MSetColorDialogListSelectedText",
        "WarnDialog.Combo.Text.Selected",
        15,
        0,
    ),
    leaf(
        "MSetColorDialogListSelectedHighLight",
        "WarnDialog.Combo.Highlight.Selected",
        14,
        0,
    ),
    leaf("MSetColorDialogListDisabled", "WarnDialog.Combo.Disabled", 8, 3),
    leaf("MSetColorDialogListBox", "WarnDialog.Combo.Box", 15, 3),
    leaf("MSetColorDialogListTitle", "WarnDialog.Combo.Title", 15, 3),
    leaf("MSetColorDialogListScrollBar", "WarnDialog.Combo.Scrollbar", 15, 3),
    leaf("MSetColorDialogListArrows", "WarnDialog.Combo.Arrows", 14, 3),
    leaf(
        "MSetColorDialogListArrowsSelected",
        "WarnDialog.Combo.Arrows.Selected",
        14,
        0,
    ),
    leaf(
        "MSetColorDialogListArrowsDisabled",
        "WarnDialog.Combo.Arrows.Disabled",
        8,
        3,
    ),
    leaf("MSetColorDialogListGrayed", "WarnDialog.Combo.GrayText", 8, 3),
    leaf(
        "MSetColorDialogSelectedListGrayed",
        "WarnDialog.Combo.GrayText.Selected",
        7,
        0,
    ),
];

static DIALOG: &[Node] = &[
    leaf("MSetColorDialogNormal", "Dialog.Text", 0, 7),
    leaf("MSetColorDialogHighlighted", "Dialog.Text.Highlight", 14, 7),
    leaf("MSetColorDialogDisabled", "Dialog.Disabled", 8, 7),
    leaf("MSetColorDialogBox", "Dialog.Box", 0, 7),
    leaf("MSetColorDialogBoxTitle", "Dialog.Box.Title", 0, 7),
    leaf(
        "MSetColorDialogHighlightedBoxTitle",
        "Dialog.Box.Title.Highlight",
        14,
        7,
    ),
    leaf("MSetColorDialogTextInput", "Dialog.Edit", 0, 3),
    leaf("MSetColorDialogUnchangedTextInput", "Dialog.Edit.Unchanged", 7, 3),
    leaf("MSetColorDialogSelectedTextInput", "Dialog.Edit.Selected", 15, 0),
    leaf("MSetColorDialogEditDisabled", "Dialog.Edit.Disabled", 8, 3),
    leaf("MSetColorDialogButtons", "Dialog.Button", 0, 7),
    leaf("MSetColorDialogSelectedButtons", "Dialog.Button.Selected", 0, 3),
    leaf("MSetColorDialogHighlightedButtons", "Dialog.Button.Highlight", 14, 7),
    leaf(
        "MSetColorDialogSelectedHighlightedButtons",
        "Dialog.Button.Highlight.Selected",
        14,
        3,
    ),
    leaf("MSetColorDialogDefaultButton", "Dialog.DefaultButton", 0, 7),
    leaf(
        "MSetColorDialogSelectedDefaultButton",
        "Dialog.DefaultButton.Selected",
        0,
        3,
    ),
    leaf(
        "MSetColorDialogHighlightedDefaultButton",
        "Dialog.DefaultButton.Highlight",
        14,
        7,
    ),
    leaf(
        "MSetColorDialogSelectedHighlightedDefaultButton",
        "Dialog.DefaultButton.Highlight.Selected",
        14,
        3,
    ),
    group_node("MSetColorDialogListBoxControl", "group.dialog.list", LIST_NORMAL),
    group_node("MSetColorDialogComboBoxControl", "group.dialog.combo", COMBO_NORMAL),
];

static WARN: &[Node] = &[
    leaf("MSetColorDialogNormal", "WarnDialog.Text", 15, 4),
    leaf("MSetColorDialogHighlighted", "WarnDialog.Text.Highlight", 14, 4),
    leaf("MSetColorDialogDisabled", "WarnDialog.Disabled", 8, 4),
    leaf("MSetColorDialogBox", "WarnDialog.Box", 15, 4),
    leaf("MSetColorDialogBoxTitle", "WarnDialog.Box.Title", 15, 4),
    leaf(
        "MSetColorDialogHighlightedBoxTitle",
        "WarnDialog.Box.Title.Highlight",
        14,
        4,
    ),
    leaf("MSetColorDialogTextInput", "WarnDialog.Edit", 0, 3),
    leaf(
        "MSetColorDialogUnchangedTextInput",
        "WarnDialog.Edit.Unchanged",
        7,
        3,
    ),
    leaf("MSetColorDialogSelectedTextInput", "WarnDialog.Edit.Selected", 15, 0),
    leaf("MSetColorDialogEditDisabled", "WarnDialog.Edit.Disabled", 8, 3),
    leaf("MSetColorDialogButtons", "WarnDialog.Button", 15, 4),
    leaf("MSetColorDialogSelectedButtons", "WarnDialog.Button.Selected", 0, 7),
    leaf("MSetColorDialogHighlightedButtons", "WarnDialog.Button.Highlight", 14, 4),
    leaf(
        "MSetColorDialogSelectedHighlightedButtons",
        "WarnDialog.Button.Highlight.Selected",
        14,
        7,
    ),
    leaf("MSetColorDialogDefaultButton", "WarnDialog.DefaultButton", 15, 4),
    leaf(
        "MSetColorDialogSelectedDefaultButton",
        "WarnDialog.DefaultButton.Selected",
        0,
        7,
    ),
    leaf(
        "MSetColorDialogHighlightedDefaultButton",
        "WarnDialog.DefaultButton.Highlight",
        14,
        4,
    ),
    leaf(
        "MSetColorDialogSelectedHighlightedDefaultButton",
        "WarnDialog.DefaultButton.Highlight.Selected",
        14,
        7,
    ),
    group_node("MSetColorDialogListBoxControl", "group.warn.list", LIST_WARN),
    group_node("MSetColorDialogComboBoxControl", "group.warn.combo", COMBO_WARN),
];

static MENU: &[Node] = &[
    leaf("MSetColorMenuNormal", "Menu.Text", 15, 3),
    leaf("MSetColorMenuSelected", "Menu.Text.Selected", 15, 0),
    leaf("MSetColorMenuHighlighted", "Menu.Highlight", 14, 3),
    leaf("MSetColorMenuSelectedHighlighted", "Menu.Highlight.Selected", 14, 0),
    leaf("MSetColorMenuDisabled", "Menu.Text.Disabled", 8, 3),
    leaf("MSetColorMenuBox", "Menu.Box", 15, 3),
    leaf("MSetColorMenuTitle", "Menu.Title", 15, 3),
    leaf("MSetColorMenuScrollBar", "Menu.Scrollbar", 15, 3),
    leaf("MSetColorMenuArrows", "Menu.Arrows", 14, 3),
    leaf("MSetColorMenuArrowsSelected", "Menu.Arrows.Selected", 14, 0),
    leaf("MSetColorMenuArrowsDisabled", "Menu.Arrows.Disabled", 8, 3),
    leaf("MSetColorMenuGrayed", "Menu.GrayText", 8, 3),
    leaf("MSetColorMenuSelectedGrayed", "Menu.GrayText.Selected", 7, 0),
];

static HMENU: &[Node] = &[
    leaf("MSetColorHMenuNormal", "HMenu.Text", 0, 3),
    leaf("MSetColorHMenuSelected", "HMenu.Text.Selected", 15, 0),
    leaf("MSetColorHMenuHighlighted", "HMenu.Highlight", 14, 3),
    leaf(
        "MSetColorHMenuSelectedHighlighted",
        "HMenu.Highlight.Selected",
        14,
        0,
    ),
];

static KEYBAR: &[Node] = &[
    leaf("MSetColorKeyBarNumbers", "Keybar.Num", 7, 0),
    leaf("MSetColorKeyBarNames", "Keybar.Text", 0, 3),
    leaf("MSetColorKeyBarBackground", "Keybar.Background", 7, 0),
];

static COMMAND: &[Node] = &[
    leaf("MSetColorCommandLineNormal", "CommandLine", 7, 0),
    leaf("MSetColorCommandLineSelected", "CommandLine.Selected", 0, 3),
    leaf("MSetColorCommandLinePrefix", "CommandLine.Prefix", 7, 0),
    leaf("MSetColorCommandLineUserScreen", "CommandLine.UserScreen", 7, 0),
];

static CLOCK: &[Node] = &[
    leaf("MSetColorClockNormal", "Clock", 0, 3),
    leaf("MSetColorClockNormalEditor", "Editor.Clock", 0, 3),
    leaf("MSetColorClockNormalViewer", "Viewer.Clock", 0, 3),
];

static VIEWER: &[Node] = &[
    leaf("MSetColorViewerNormal", "Viewer.Text", 11, 1),
    leaf("MSetColorViewerSelected", "Viewer.Text.Selected", 0, 3),
    leaf("MSetColorViewerStatus", "Viewer.Status", 0, 3),
    leaf("MSetColorViewerArrows", "Viewer.Arrows", 14, 1),
    leaf("MSetColorViewerScrollbar", "Viewer.Scrollbar", 11, 1),
];

static EDITOR: &[Node] = &[
    leaf("MSetColorEditorNormal", "Editor.Text", 11, 1),
    leaf("MSetColorEditorSelected", "Editor.Text.Selected", 0, 3),
    leaf("MSetColorEditorStatus", "Editor.Status", 0, 3),
    leaf("MSetColorEditorScrollbar", "Editor.Scrollbar", 11, 1),
    leaf("MSetColorEditorLineNumbers", "Editor.LineNumbers", 7, 1),
];

static HELP: &[Node] = &[
    leaf("MSetColorHelpNormal", "Help.Text", 0, 3),
    leaf("MSetColorHelpHighlighted", "Help.Text.Highlight", 15, 3),
    leaf("MSetColorHelpReference", "Help.Topic", 14, 3),
    leaf("MSetColorHelpSelectedReference", "Help.Topic.Selected", 15, 0),
    leaf("MSetColorHelpBox", "Help.Box", 0, 3),
    leaf("MSetColorHelpBoxTitle", "Help.Box.Title", 0, 3),
    leaf("MSetColorHelpScrollbar", "Help.Scrollbar", 0, 3),
];

static GROUPS: &[Node] = &[
    group_node("MSetColorPanel", "group.panel", PANEL),
    group_node("MSetColorDialog", "group.dialog", DIALOG),
    group_node("MSetColorWarning", "group.warn", WARN),
    group_node("MSetColorMenu", "group.menu", MENU),
    group_node("MSetColorHMenu", "group.hmenu", HMENU),
    group_node("MSetColorKeyBar", "group.keybar", KEYBAR),
    group_node("MSetColorCommandLine", "group.cmdline", COMMAND),
    group_node("MSetColorClock", "group.clock", CLOCK),
    group_node("MSetColorViewer", "group.viewer", VIEWER),
    group_node("MSetColorEditor", "group.editor", EDITOR),
    group_node("MSetColorHelp", "group.help", HELP),
];

pub fn is_scheme(id: &str) -> bool {
    matches!(id, "default" | "black" | "midnight" | "white")
}

pub fn top_groups() -> Vec<Row> {
    rows_of(GROUPS)
}

pub fn group(id: &str) -> Option<(&'static str, Vec<Row>)> {
    let Node::Group { msg, items, .. } = find(GROUPS, id)? else {
        return None;
    };
    Some((msg, rows_of(items)))
}

pub fn leaf_msg(name: &str) -> Option<&'static str> {
    fn walk(items: &[Node], name: &str) -> Option<&'static str> {
        for node in items {
            match node {
                Node::Leaf(leaf) if leaf.name == name => return Some(leaf.msg),
                Node::Group { items, .. } => {
                    if let Some(msg) = walk(items, name) {
                        return Some(msg);
                    }
                }
                Node::Leaf(_) => {}
            }
        }
        None
    }
    walk(GROUPS, name)
}

pub fn shown_indexes(stored: Option<&[u8]>, scheme: &str, name: &str) -> (u8, u8) {
    if let Some(pair) = stored.and_then(crate::palette::color_indexes) {
        return pair;
    }
    let pal = crate::palette::scheme(scheme);
    if let Some(pair) = crate::palette::drawn_index(&pal, name) {
        return pair;
    }
    fallback(name).unwrap_or((0, 0))
}

fn fallback(name: &str) -> Option<(u8, u8)> {
    fn walk(items: &[Node], name: &str) -> Option<(u8, u8)> {
        for node in items {
            match node {
                Node::Leaf(leaf) if leaf.name == name => return Some((leaf.fg, leaf.bg)),
                Node::Group { items, .. } => {
                    if let Some(pair) = walk(items, name) {
                        return Some(pair);
                    }
                }
                Node::Leaf(_) => {}
            }
        }
        None
    }
    walk(GROUPS, name)
}

fn rows_of(items: &[Node]) -> Vec<Row> {
    items
        .iter()
        .map(|node| match node {
            Node::Leaf(leaf) => Row::Leaf {
                msg: leaf.msg,
                name: leaf.name,
            },
            Node::Group { msg, id, .. } => Row::Group { msg, id },
        })
        .collect()
}

fn find<'a>(items: &'a [Node], id: &str) -> Option<&'a Node> {
    for node in items {
        if let Node::Group {
            id: group_id,
            items: children,
            ..
        } = node
        {
            if *group_id == id {
                return Some(node);
            }
            if let Some(found) = find(children, id) {
                return Some(found);
            }
        }
    }
    None
}
