//! Built-in help. Topics follow Far's help map: panels, keys, viewer, editor, command line.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    Main,
    TreePanel,
    FindFolder,
    InfoPanel,
    QuickView,
    Keys,
    Panels,
    Menus,
    LeftRightMenu,
    FilesMenu,
    CommandsMenu,
    OptionsMenu,
    Viewer,
    Editor,
    Cmdline,
    Find,
    Plugins,
    Options,
}

impl Topic {
    pub fn title(self) -> &'static str {
        match self {
            Self::Main => "rustcommander",
            Self::TreePanel => "Tree panel",
            Self::FindFolder => "Find folder",
            Self::InfoPanel => "Information panel",
            Self::QuickView => "Quick view panel",
            Self::Keys => "Keys",
            Self::Panels => "Panels",
            Self::Menus => "Menus",
            Self::LeftRightMenu => "Left and right menus",
            Self::FilesMenu => "Files menu",
            Self::CommandsMenu => "Commands menu",
            Self::OptionsMenu => "Options menu",
            Self::Viewer => "Viewer",
            Self::Editor => "Editor",
            Self::Cmdline => "Command line",
            Self::Find => "Find file",
            Self::Plugins => "Plugins",
            Self::Options => "Options",
        }
    }

    pub fn body(self) -> &'static str {
        match self {
            Self::Main => MAIN,
            Self::InfoPanel => "Ctrl+F12 chooses information sections. F3 views the opposite directory description and F4 edits it.",
            Self::QuickView => "Browse the opposite file with the viewer keys. + and - change the file. F3 opens the file viewer.",
            Self::TreePanel => "Use the arrow keys to select a directory. Enter opens it in the other panel.
+ and - move between branches at the same level.
Ctrl+R rescans the directory tree.",
            Self::FindFolder => "Type the start of a folder name or use the arrow keys to select it.
Ctrl+Enter finds the next match. Ctrl+Shift+Enter finds the previous match.
Enter accepts the folder. Esc cancels.
F2 or Ctrl+R rescans the tree. F5 toggles the full-screen picker.",
            Self::Keys => KEYS,
            Self::Panels => PANELS,
            Self::Menus => MENUS,
            Self::LeftRightMenu => "Choose a view mode, switch to the Tree, Information or Quick view panel, change the sort order, or open a drive. The command applies to the side named by the menu.",
            Self::FilesMenu => "Choose a command for the highlighted item or marked files. F3 views, F4 edits, F5 copies, F6 moves, F7 makes a directory and F8 deletes. The selection commands change the marked group.",
            Self::CommandsMenu => "Find files or folders, open command and folder history, compare folders, switch screens, or work with plugins. The menu also opens the user menu and file associations for editing.",
            Self::OptionsMenu => "Choose settings for the panels, dialogs, command line, viewer or editor. Save setup writes the current configuration.",
            Self::Viewer => VIEWER,
            Self::Editor => EDITOR,
            Self::Cmdline => CMDLINE,
            Self::Find => FIND,
            Self::Plugins => PLUGINS,
            Self::Options => OPTIONS,
        }
    }

    pub fn all() -> &'static [Topic] {
        &[
            Self::Main,
            Self::Keys,
            Self::Panels,
            Self::Menus,
            Self::Viewer,
            Self::Editor,
            Self::Cmdline,
            Self::Find,
            Self::Plugins,
            Self::Options,
            Self::InfoPanel,
            Self::QuickView,
            Self::TreePanel,
            Self::FindFolder,
            Self::LeftRightMenu,
            Self::FilesMenu,
            Self::CommandsMenu,
            Self::OptionsMenu,
        ]
    }
}

pub const MAIN: &str = "\
rustcommander is a Far Manager clone for Linux, macOS, and Windows.\n\
The screens, menus, and keys follow Far. File-system, process, clipboard,\n\
and drive calls go through the platform layer, so the panels themselves\n\
do not branch on the host.\n\
\n\
F1 Help    F2 User menu    F3 View    F4 Edit\n\
F5 Copy    F6 Rename/Move  F7 Folder  F8 Delete\n\
F9 Menus   F10 Quit        F11 Plugins F12 Screens\n\
\n\
Tab switches panels. Insert marks files. Type to fill the command line.\n\
See the other topics for each screen.\n";

pub const KEYS: &str = "\
Panel keys\n\
  Up/Down/PgUp/PgDn/Home/End   move the cursor\n\
  Enter                        open a directory, run a program, or insert a name\n\
  Ctrl+PgUp                    parent directory\n\
  Ctrl+\\                      root\n\
  Ctrl+R                       reread\n\
  Ctrl+H                       hidden files (needs a terminal that disambiguates Ctrl+H)\n\
  Insert                       select and move down\n\
  +  -  *                      select, unselect, invert by mask\n\
  Ctrl+1..0                    view modes (brief through alternative full)\n\
  Ctrl+F3..F9                  sort by name, extension, write, size, unsorted, created, access\n\
  Ctrl+F12                     sort menu\n\
  Ctrl+U                       swap panels\n\
  Ctrl+O                       hide both panels\n\
  Ctrl+F1 / Ctrl+F2            hide left / right\n\
  Ctrl+Left/Right              panel width (when the command line is empty)\n\
  Alt+F1 / Alt+F2              change drive\n\
  Alt+F7                       find file\n\
  Alt+F8                       command history\n\
  Alt+F11 / Alt+F12            view history / folder history\n\
  Alt+letter                   fast search in the panel\n\
  Ctrl+Enter                   put the file name on the command line\n\
  Ctrl+E / Ctrl+X              previous / next command\n";

pub const PANELS: &str = "\
Two panels show files. The active panel has a bright frame and a highlighted title.\n\
\n\
View modes (Left or Right menu, or Ctrl+digit):\n\
  Brief, Medium, Full, Wide, Detailed, Descriptions, Long descriptions,\n\
  Owners, Links, Alternative full.\n\
\n\
Other panel types:\n\
  Ctrl+L   info panel (name, attributes, disk space)\n\
  Ctrl+Q   quick view of the other panel's current file\n\
  Ctrl+T   folder tree\n\
\n\
The status line shows the file count and, in another color, the selection.\n\
Sort marks the active column with an arrow.\n";

pub const MENUS: &str = "\
F9 opens the menu bar: Left, Files, Commands, Options, Right.\n\
Hotkeys are yellow. Enter runs the item. Esc closes.\n\
Shift+F10 repeats the last menu command. Shift+F9 saves setup.\n\
\n\
Files: view, edit, copy, move, link, make folder, delete, wipe,\n\
archive add/extract, attributes, apply command, describe,\n\
select group, unselect, invert, restore selection.\n\
\n\
Commands: find file, histories, compare folders, user menu,\n\
file associations, folder shortcuts, filter, plugins, screens,\n\
process list, hotplug (removable volumes).\n";

pub const VIEWER: &str = "\
F3 views the current file.\n\
  F2       toggle wrap\n\
  F4       text / hex\n\
  F7       search, Shift+F7 next\n\
  F8       UTF-8 / Latin-1\n\
  Alt+F8   go to line\n\
  F6       switch to the editor\n\
  + / -    next / previous file\n\
  F3, F10, Esc   close\n";

pub const EDITOR: &str = "\
F4 edits the current file. Shift+F4 asks for a new name.\n\
  F2       save\n\
  Shift+F2 save as\n\
  F7       search\n\
  F8       replace\n\
  Ctrl+Y   delete line\n\
  F6       switch to the viewer\n\
  F10/Esc  close (asks when the file is modified)\n";

pub const CMDLINE: &str = "\
The line under the panels is the command line. Enter runs it in the\n\
active panel's directory, on the user screen, then waits for a key.\n\
\n\
Ctrl+Enter inserts the current name. Ctrl+F inserts the full path.\n\
Ctrl+E and Ctrl+X walk command history. Esc clears the line.\n\
Ctrl+Space completes a file name. Tab switches to the other visible panel.\n\
\n\
Apply command (Ctrl+G) and associations expand:\n\
  !.!  full path     !@  file name\n\
  !^   name only     !   extension\n\
  !!   a literal !\n";

pub const FIND: &str = "\
Alt+F7 searches under a folder.\n\
The mask uses Far rules: *.txt,*.md  and  *|*.bak to exclude.\n\
Groups: <exec> <arc> <dir>.\n\
Text search skips binary files. Enter jumps to the file in the panel.\n\
F3 views a hit. Esc closes the result list.\n";

pub const PLUGINS: &str = "\
F11 opens plugin commands. Built in:\n\
  Temporary panel   a list of paths, deleted from the list only\n\
  Process list      host processes; F8 ends the selected one\n\
  Hello             a sample command\n\
\n\
Zip, tar, and tar.gz open as panels when you press Enter on them.\n\
F5 copies out of an archive (extract) or into a zip (add).\n\
Shift+F1 adds to a zip. Shift+F2 extracts. Shift+F3 lists archive commands.\n";

pub const OPTIONS: &str = "\
Options are stored in the host config directory (see platform::env).\n\
Shift+F9 writes them immediately. Auto-save also writes them on quit.\n\
\n\
Color schemes: default (Far colors), black, midnight, white.\n\
Confirmations cover quit, delete, and overwrite.\n\
Trash moves deletions into the host trash folder instead of erasing them.\n";

#[derive(Clone, Debug)]
pub struct Help {
    pub topic: usize,
    pub scroll: usize,
}

impl Help {
    pub fn open(topic: Topic) -> Self {
        let topic = Topic::all().iter().position(|t| *t == topic).unwrap_or(0);
        Self { topic, scroll: 0 }
    }

    pub fn current(&self) -> Topic {
        Topic::all()[self.topic]
    }
}
