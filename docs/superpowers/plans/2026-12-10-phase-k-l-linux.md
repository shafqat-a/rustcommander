# Phases K and L on Linux

## K — Help and menu commands

The build embeds the eight help templates shipped with the pinned Far source and generates their alphabetical topic indexes. The first use of a language loads its catalog. F1 uses the configured help language, including context topics for panels, the viewer, editor, F9 menus, the folder picker and settings dialogs. Tab and Shift+Tab select links. Enter or a mouse click follows a link, Backspace or Alt+F1 returns, Shift+F1 opens Contents, and F7 searches topic titles and text. Closing a help overlay returns to the underlying dialog.

The dispatch audit compared the Left/Right, Files, Commands and Options switches in old/far/config.cpp with src/menus.rs and src/actions.rs. Panel entries target the selected side. File actions use the existing operation dialogs, archive commands or jobs. Commands and Options use their corresponding menus and settings handlers. Video mode now issues a terminal window request. Filesystem archive write commands still depend on the built-in archive handlers. Plugin configuration and per-dialog behavior inherit the limits recorded in phases B, E and H.

The built-in viewer supports topic aliases, highlights, internal links, paragraph reflow, hanging indents, centered text, verbatim blocks and page-width separator lines. Shift+F2 opens the installed plugin help index. Shift+F1 in the F11 plugin list opens the selected module's help. Installed HLF files are selected by their language header, with English as fallback. Plugin-internal links, links back to built-in topics, scoped search and navigation history use the active book. Macro-list topics enumerate live keys and descriptions from LuaMacro. F5 switches between the reduced and full help window, and F1 inside the viewer opens help on help. Web, mail and news links use the Linux URL handler. The Help.ActivateURL setting controls opening, confirmation or disabling. Named links to other help files and full Far layout-directive handling remain open. The help corpus describes upstream features and keyboard bindings, including ones the Linux application has yet to implement.

## L — Console windows and shortcuts

| User action | Linux integration |
| --- | --- |
| Alt plus a character on a file panel | Starts incremental name search. Type or paste text, including wildcards. Ctrl+Enter and Ctrl+Shift+Enter cycle forward and backward in display order. |
| Alt+Insert | Freezes the current application frame. Select a rectangle or stream with the keyboard or mouse and copy through the configured Linux clipboard provider. Resizing cancels the capture. |
| Ctrl+Shift+digit and Right Ctrl+digit | Store the current directory and recall the slot. Distinguishing right Ctrl requires terminal modifier reporting. The Folder shortcuts menu also opens saved locations. |
| F12 | Switches among panels and open screens, including help topics. |
| Commands → Hotplug list | Enumerates whole removable, optical and USB drives using sysfs, refreshes on Ctrl+R and confirms removal on Delete. It rechecks the device identity and invokes udisksctl or eject. |
| Alt+F9 | Sends the xterm maximize or restore request. Actual resizing depends on terminal support. |

The Linux elevation function reports an unsupported operation. Physical device removal still needs a designated test drive. The automated checks cover synthetic sysfs identities, cancellation, the udisksctl and eject command arguments, helper failures and terminal request bytes. In a private 1280 × 960 Xvfb display, Alt+F9 enlarged the xterm window from 496 × 342 to 1276 × 927 pixels under Openbox. A second Alt+F9 restored its original dimensions. The grabber covers application cells. Selection from terminal scrollback and full Far input and clipboard fidelity remain open.

## Verification

Run `cargo test --offline --workspace` for panel selection, contextual help, screen switching, clipboard-provider and hotplug tests. Build with `cargo build --release --offline --workspace`, then run `python3 tests/terminal_shell.py target/release/rustcommander` to exercise the release binary in a pseudo-terminal.
