# Phase E dialog port

## Linux integration status

The Linux native dialog gate passed for the Phase B settings, shared control input, Make folder, Create link and File attributes. The tests also exercise dialog movement, color preview, history, and multiline user-menu editing. The dependency section identifies the external interfaces and platform operations outside these native clients.

The keyboard and control behavior comes from `old/far/dialog.cpp` and the declarations in `old/far/dialog.hpp`. Options dialog construction follows `old/far/FarDlgBuilder.cpp`. The reference for this review is pinned at `9d4608d`.

## E1 keyboard focus and the AutoComplete dialog

`src/dialog.rs` gives each checkbox and button its own item ID. Labels, separators and disabled items are skipped when focus moves. Space toggles a checkbox, and Enter from a checkbox accepts through the enabled default button. Enter on a button activates that button. Ctrl+Enter chooses the default button even when another button has focus. Escape, F10 and the cancel button discard the draft.

The builder implements the checkbox dependency in `Options::AutoCompleteSettings` at `config.cpp:400`. Changing Show list disables or enables Modal mode while preserving its stored value. The dialog accepts through the existing settings save path. `DialogBuilder::AddOKCancel` adds a separator, a default accept button and a cancel button, with standard or custom captions.

The original entry failed `checkbox_enter_activates_the_default_button_in_autocomplete` because Enter toggled the focused checkbox. Run `cargo test --offline --test e1_dialog` for keyboard and builder regressions and `cargo test --offline --lib autocomplete_settings` for the migrated dialog's rendered control styles, linked values and Far settings storage.

## E2 directory creation

F7 opens the item-based Make folder dialog on a filesystem file panel or a selected tree directory. The name and link target accept Unicode editing and paste. F4 opens the link list. Choosing a link enables its target. Escape inside the list discards the pending choice. NewFolder and NewFolderLinkTarget use Far dialog history when edit history is enabled. Setup records the Process multiple names option in System / MultiMakeDir.

The command creates missing parents and diagnoses an existing final name. In multiple-name mode it reads comma and semicolon separators outside quotes. Retry resumes the failed component. Skip, Skip all and Cancel preserve completed work. Directory symbolic links keep relative targets. Linux reports directory junctions as unsupported before creating any parent, and existing links remain intact.

Run `cargo test --offline --test e2_mkdir` for F7 entry, focus, cancellation, namespace boundaries, nested paths, link selection and partial outcomes. Directory creation updates the open Tree and its cache. The NewFolder and NewFolderLinkTarget fields have separate history pickers. The Windows junction path remains outside the Linux implementation.

## E3 dialog mouse input

The builder also drives Options → Dialog settings. Rendering and hit testing use the same visible cell bounds, including indented checkboxes, wide labels and each button. A left press toggles an enabled checkbox and moves focus. A button activates on release over the button that received the press. Moving onto another control before release leaves the dialog open. The modal consumes mouse events before panel and keybar dispatch. The F7 edit fields position the caret by visible cell and support drag selection. A left click opens the link type list. A matching press and release selects the choice and updates the target field.

The `Dialog.MouseButton` option follows `dialog.cpp:3172` and the bit definitions in `config.hpp`. An outside left press requests Escape when bit 0 is set. An outside right press requests Enter when bit 1 is set. The current settings govern the open dialog until its draft is accepted.

The original UI ignored checkbox clicks and still constructed Dialog settings as a Form. Run `cargo test --offline --test e3_dialog_mouse` for the input-and-render regressions and `cargo test --offline --lib dialog_settings` for settings storage. The full Far `Dialog::ProcessMouse` row remains open for other control types, user callbacks, moving windows and scrollbars.

## E5 Linux file attributes

Ctrl+A and Files → File attributes open the shared dialog on disk and temporary filesystem panels. Far's `old/far/setattr.cpp` rejects a sole parent row, iterates selected names, and leaves mixed attributes unchanged until edited. The Linux dialog snapshots marked items in panel order and falls back to the current real item. Empty fields preserve each file's original value.

Read only removes all write bits. Making a read-only item writable adds owner write. Three-digit octal permission edits preserve setuid, setgid and sticky bits. Accessed and modified accept RFC 3339 times with offsets and fractional seconds. Each untouched timestamp uses `UTIME_OMIT`. A pinned no-follow descriptor protects symlink targets and detects replacement of a selected path. Linux link permissions cannot be changed. Link timestamps can be changed, including on dangling links. Access-time updates use `utimensat(AT_EMPTY_PATH)` (Linux 5.8 or newer), and Linux mode writes use procfs.

The integration tests in `tests/e5_attributes.rs` cover mixed and current-item operations, cancel, pre-write validation, symlinks, item replacement and continuing after a per-item failure. Owner and group accept numeric Linux IDs or names resolved by the host account service. Process subfolders walks real directories through pinned descriptors, edits children before their parents and leaves symlink targets alone. Linux exposes no ordinary setter for inode change time or birth time. NTFS reparse points, compression and encryption are outside the Linux attribute dialog. The Windows dialog remains on its existing implementation. These Linux operations do not complete Far's `ShellSetFileAttributes` ledger entry.

## E6 System settings

The first legacy Options family in the Phase B plan, B3 System settings, now uses the shared dialog. It follows `old/far/config.cpp` lines 172–222 for checkbox order, elevation and sorting indentation, and the three localized collation choices. The generic edit field for collation is gone. Accept writes the System and System.Sort controls in one database transaction and updates live recycle-bin and autosave settings. Cancel discards the draft. The separate FolderInfo option keeps its stored value.

### Applying text sort changes

Opening a panel uses the profile's System.Sort options. Accepting a change reorders both panels without rereading the directories. Name, extension, name without extension, description and owner layers use the new ordering, including secondary layers and reversed sorts. The file lookup and mask comparisons keep their own case rules.

Ordinal comparison uses UTF-16 order. The case-insensitive option uses Unicode uppercase mapping. Numeric sorting compares ASCII digit runs by magnitude at arbitrary length and puts longer runs of leading zeroes first for equal numbers. On Linux, invariant ordering uses a fixed English UTF-8 collation and linguistic ordering uses `LC_ALL`, `LC_COLLATE`, and `LANG` through POSIX locale objects. If the requested locale is unavailable, comparison falls back to ordinal. These use the system's weighting tables. Exact Windows invariant weights and Windows locale-specific casing remain open. This implementation uses the existing libc dependency and keeps the process locale unchanged.

## Dependencies outside the native dialog clients

- The native control implementations and their tested interactions are listed below. External plugin dialog procedures, raw input records and the Far dialog message ABI depend on a plugin runtime. Plugin-defined control flags and callbacks belong to Phase H. The macro binding dialog in `macro.cpp` uses an editable combobox and depends on Phase J. The options builder, Make folder, links and panel filters use dropdown lists.
- Phase F owns shared job conflict resolution and long-running transfer progress. Linux permissions, ownership, timestamps and recursive changes are exercised by E5. Native Windows reparse-point and volume operations require a Windows backend.
- Review `Dialog::ProcessKey`, `Dialog::ProcessMouse`, focus methods, `DialogBuilder::LinkFlags` and the remaining ledger rows when their additional item types and notification paths are exercised.

## E4 filesystem link dialog

Files → Create link and Alt+F6 enter the item-based ShellCopy link dialog. The reference is `config.cpp:3123`, `filelist.cpp:5563`, `copy.cpp:653–975,1086–1107,1549–1563,2493–2506` and `flink.cpp:508–526,675–758` at `9d4608d`.

A file selection defaults to a hard link. Directory-only selections default to a directory junction. The destination starts at the visible passive directory, or at the single source name when both panels show the same directory or the passive panel is hidden. Multi-destination mode accepts comma and semicolon separators outside quotes. The dialog stores accepted destinations in the Far Copy history and saves the System / MultiCopy option. Use filter evaluates the configured Copy-area predicates.

The Linux backend creates hard-linked file entries and absolute symbolic links. Hard linking a directory builds directories containing hard links to the source files. A symbolic directory in this traversal remains a link. Linux represents automatic, file and directory symbolic links with the same link type. Junctions report the unavailable reparse-point operation before creating parent paths. Existing destinations, including dangling symlinks, remain intact. A hard-link error pauses the batch. Retry repeats the failed path, Skip continues with the next path, Skip all suppresses subsequent errors for that batch, and Cancel or Escape ends it. Symbolic-link failures stop and report the error. Completed objects persist and unfinished source rows stay marked. Each real directory created on the way updates open and persisted folder trees, including changes made before a later failure.

Run `cargo test --offline --test e4_links` for the menu command, Alt+F6, source selection, panel defaults, link kinds, multiple destinations, filters, partial completion and destination checks. The full ShellCopy, MkHardLink and MkSymLink rows remain open. Reparse-point and volume-mount operations, the shared existing-file overwrite/rename job and background operation progress are tracked with Phase F. The Filter button opens the Copy-area filter editor while the destination draft stays open.


## E4 destination folder picker

F5, F6 and Alt+F6 display the F10-Tree button when folder trees are enabled. F10 opens the active tree, Alt+F10 opens the passive tree (or the active tree when the passive panel is hidden), and Shift+F10 opens the directory in the destination edit. With multiple link destinations, Shift+F10 uses the first nonempty quoted token. Selecting a directory appends a trailing separator and refocuses the destination. Multiple-destination mode appends the choice after a semicolon and quotes a directory containing a comma or semicolon. Cancelling the picker preserves the draft.

The destination controls dispatch the same picker on a button click, mnemonic or function key. Copy and move submit through their existing transfer path. The behavior follows `old/far/copy.cpp:422–446,506–569`. The folder picker and its cache use the Phase D4 implementation.


### Hard-link errors during a batch

Far's `ShellCopy` handles hard-link I/O errors in `old/far/copy.cpp:2319–2359`; `MkSymLink` reports its own native errors in `old/far/flink.cpp:741–754`. The hard-link operation retains the remaining source rows, destination list and child paths while the error prompt is active. An existing real destination folder can receive missing linked children. A symbolic folder encountered in that destination tree produces an error before traversal. A mark clears only after all destinations for that source complete successfully.

The E4 regression tests cover repeated retry before repair, retry after repair inside an existing folder tree, skip and skip-all across multiple destinations, and cancelling by button or Escape after partial success. Hard-link errors leave existing destination files intact while the separate overwrite/rename dialog remains pending.

## Keyboard focus on the default button

End and PageDown move focus to the enabled default button without submitting the dialog. In an edit field, End still moves the caret to the end of the text. An open combo list retains keyboard focus. The shared-dialog regressions in `tests/e1_dialog.rs` exercise these cases against the behavior in `old/far/dialog.cpp`.

## Three-state checkboxes

File attributes shows a three-state Read only checkbox for a selection with mixed write permissions. Accepting the indeterminate state preserves each item's permissions. Space and mouse clicks cycle through the three states. Plus, minus, and asterisk choose checked, unchecked, and indeterminate directly. Uniform selections use a two-state checkbox. The E1, E3, and E5 tests cover the builder, rendering, input, and changes to actual files.

## Radio groups in File descriptions

Options → File descriptions now displays all three update modes together. Tab visits the selected mode, arrows move focus, and Space, a mnemonic, or a click changes the selection. Accepting updates both panels and saves the mode in the profile database. A stored mode outside the known range survives opening and accepting the dialog without choosing a replacement.


## E6 Options dialog migration

Panel, tree, interface, plugin configuration, plugin manager, menu, command line, information panel, confirmations, folder description files, viewer, and editor settings now open the shared item dialog. The editors launched from panel modes, mask groups, highlighting, and color groups use the same controls. Language, code pages, and the selection levels of the hierarchical menus still use their list controls.

Menu click actions, editor tab expansion, and information-panel name formats submit their stored numeric IDs. An unrecognized stored ID survives opening and accepting the dialog. In Viewer settings, selecting Save file position also checks and disables Save code page. Clearing Save file position unlocks the existing value. Cancelling an insertion returns to the parent menu and clears its insertion state.

Run `cargo test --offline --lib config::tests` for the option schemas, drawing, navigation, cancellation, and acceptance through the application input path. The acceptance test uses a temporary Linux profile and reopens its database to check saved values. The Phase B forms have all moved to the shared dialog. The remaining plugin and macro interfaces are listed under dependencies.

## Edit history, link filters and recursive attributes

Ctrl+Up, Ctrl+Down and the arrow on a history-enabled edit open that field’s history. Escape restores the draft. Choosing a row fills the edit and leaves the dialog open. Make folder keeps the name and link target separate. Copy, Move and Create link share the destination history. Conflict rename has its own key. Disabling edit history removes these controls.

The Create link filter button follows the Use filter checkbox. Changes apply to the Copy filter area. The E4 regression edits a filter and returns to the destination text already entered. In File attributes the E5 regressions validate the owner before changing permissions, visit a nested directory, and check a symlink target outside the selected directory.

## Shared native dialog controls and validation

Edit fields use the profile word dividers for Ctrl+Left, Ctrl+Right and word deletion. Shift extends a selection. A multiline paste flattens each interior run of line endings to a space while preserving the other text. The fixed-height command editor follows the adjacent `DIF_EDITOR` edit controls in Far's user menu. Enter splits, Backspace and Delete join at line boundaries, Ctrl+Y removes a row, Up and Down retain the cursor column, and Tab visits the group once. Far's standalone `DI_MEMOEDIT` user-menu branch is guarded by a legacy build option. On Linux, F2 → Insert or F4 opens the ten-row editor. Ctrl+Enter saves the entry and Escape discards it. The profile retains its existing label and command syntax, comments and surrounding entries. Multiline entries use Far’s hotkey and colon header followed by indented command lines. Existing single-line entries retain their label and vertical-bar command syntax. The Commands menu still opens the whole file for editing. See `old/far/edit.cpp`, `old/far/dialog.cpp` and `old/far/usermenu.cpp`.

Ctrl+Up and Ctrl+Down open a combobox. Page keys and the mouse wheel navigate the visible popup, Enter applies its draft, and Escape discards it. Dialog list boxes retain declaration indexes for visible choices and skip disabled rows and separators. The keyboard, mouse wheel, held scrollbar arrows and dragged scrollbar thumb share the same visible selection. A list with no selectable row returns an empty selection. Named separators and side-by-side columns share drawing and mouse rectangles. Interface, Viewer and Editor settings use the column groups from `old/far/config.cpp`.

File Associations validates a mask before closing. Keyboard and mouse submission both leave the draft open when the mask parser rejects it. Viewer settings updates the Save code page checkbox in response to Save file position. Make folder enables its link target when a link is selected. These are native callbacks and dependency bindings for the bundled clients.

File Highlighting uses a non-focusable 15-by-4 user control for the normal, selected, cursor and selected cursor sample rows. It resolves the draft mark and colors with the same rules used to draw panel entries. Clicking the first mark cell or the filename opens the corresponding color editor. The Colors button exposes all eight components from the keyboard. The editor accepts indexed and RGB channels, inherited channels, style flags and underline styles. Cancelling the color dialog discards its changes. Accepting updates the parent preview, and accepting the rule writes its Far color blobs. See `old/far/filefilterparams.cpp:784` and `old/far/hilight.cpp:637`. Terminal rendering uses the underline styles supported by the renderer, while the profile retains the chosen Far style.

The isolated-profile user-menu test covers insert, edit, cancellation and reloading a multiline entry. The E1 and E3 integration tests cover the shared control input and rendering. The highlighting regression opens an isolated profile and checks the stored selected-mark color after accepting the rule.

## File panel input dialogs and confirmations

Select, Unselect, Describe and the panel filter rule editor use the shared dialog builder. An invalid enabled filter condition keeps the draft open. Disabled conditions retain their text. The Create link filter editor uses the same controls. The live search, replace, go-to and save-as prompts also use the shared controls while their operation bodies belong to their respective phases.

Confirmation buttons use the same terminal rectangles for drawing and pointer input. Pressing one button and releasing over another leaves the confirmation open. The quit regression verifies that clicking No closes the prompt and returns to the application.

## Moving and resizing typed dialogs

Ctrl+F5 enters keyboard move mode. Arrows move one cell, Ctrl+Left/Right move ten columns, and Ctrl+Up/Down move five rows. Home, End, PageUp and PageDown align the corresponding edge. The corner markers follow the frame. Enter or Ctrl+F5 accepts the position. Escape restores the previous position. The focused control and its draft survive both outcomes.

A left press on the frame or unused dialog space starts a drag. Releasing the left button commits it, and pressing the right button during the drag restores the start. A dialog can extend past any terminal edge while one row or column remains available. Resizing clamps an explicitly moved origin to the new terminal and recenters a dialog that retained its original centered placement. Mouse hit targets and the painted fields follow the same geometry.

Five typed-dialog regressions in `tests/e3_dialog_mouse.rs` exercise these paths with Dialog settings and Make folder. They include both screen extremes, a terminal shrink, continued checkbox and Cancel-button operation, and preservation of an edit through typing and paste while moving. Upstream `DN_DRAGGED` and `DN_RESIZECONSOLE` delivery to external callbacks requires the Phase H plugin interface.
