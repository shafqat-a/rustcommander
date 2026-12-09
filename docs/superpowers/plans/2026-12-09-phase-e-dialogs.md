# Phase E dialog port

The keyboard and control behavior comes from `old/far/dialog.cpp` and the declarations in `old/far/dialog.hpp`. Options dialog construction follows `old/far/FarDlgBuilder.cpp`. The reference for this review is pinned at `9d4608d`.

## E1 keyboard focus and the AutoComplete dialog

`src/dialog.rs` gives each checkbox and button its own item ID. Labels, separators and disabled items are skipped when focus moves. Space toggles a checkbox, and Enter from a checkbox accepts through the enabled default button. Enter on a button activates that button. Ctrl+Enter chooses the default button even when another button has focus. Escape, F10 and the cancel button discard the draft.

The builder implements the checkbox dependency in `Options::AutoCompleteSettings` at `config.cpp:400`. Changing Show list disables or enables Modal mode while preserving its stored value. The dialog accepts through the existing settings save path. `DialogBuilder::AddOKCancel` adds a separator, a default accept button and a cancel button, with standard or custom captions.

The original entry failed `checkbox_enter_activates_the_default_button_in_autocomplete` because Enter toggled the focused checkbox. Run `cargo test --offline --test e1_dialog` for keyboard and builder regressions and `cargo test --offline --lib autocomplete_settings` for the migrated dialog's rendered control styles, linked values and Far settings storage.

## E2 directory creation

F7 opens the item-based Make folder dialog on a filesystem file panel or a selected tree directory. The name and link target accept Unicode editing and paste. F4 opens the link list. Choosing a link enables its target. Escape inside the list discards the pending choice. NewFolder and NewFolderLinkTarget use Far dialog history when edit history is enabled. Setup records the Process multiple names option in System / MultiMakeDir.

The command creates missing parents and diagnoses an existing final name. In multiple-name mode it reads comma and semicolon separators outside quotes. Retry resumes the failed component. Skip, Skip all and Cancel preserve completed work. Directory symbolic links keep relative targets. Linux reports directory junctions as unsupported before creating any parent, and existing links remain intact.

Run `cargo test --offline --test e2_mkdir` for F7 entry, focus, cancellation, namespace boundaries, nested paths, link selection and partial outcomes. The full `ShellMakeDirImpl` row remains open for the tree-cache hook and platform-specific junction behavior. The edit-history picker and the remaining item types are tracked below.

## E3 dialog mouse input

The builder also drives Options → Dialog settings. Rendering and hit testing use the same visible cell bounds, including indented checkboxes, wide labels and each button. A left press toggles an enabled checkbox and moves focus. A button activates on release over the button that received the press. Moving onto another control before release leaves the dialog open. The modal consumes mouse events before panel and keybar dispatch. The F7 edit fields position the caret by visible cell and support drag selection. A left click opens the link type list. A matching press and release selects the choice and updates the target field.

The `Dialog.MouseButton` option follows `dialog.cpp:3172` and the bit definitions in `config.hpp`. An outside left press requests Escape when bit 0 is set. An outside right press requests Enter when bit 1 is set. The current settings govern the open dialog until its draft is accepted.

The original UI ignored checkbox clicks and still constructed Dialog settings as a Form. Run `cargo test --offline --test e3_dialog_mouse` for the input-and-render regressions and `cargo test --offline --lib dialog_settings` for settings storage. The full Far `Dialog::ProcessMouse` row remains open for other control types, user callbacks, moving windows and scrollbars.

## E5 Linux file attributes

Ctrl+A and Files → File attributes open the shared dialog on disk and temporary filesystem panels. Far's `old/far/setattr.cpp` rejects a sole parent row, iterates selected names, and leaves mixed attributes unchanged until edited. The Linux dialog snapshots marked items in panel order and falls back to the current real item. Empty fields preserve each file's original value.

Read only removes all write bits. Making a read-only item writable adds owner write. Three-digit octal permission edits preserve setuid, setgid and sticky bits. Accessed and modified accept RFC 3339 times with offsets and fractional seconds. Each untouched timestamp uses `UTIME_OMIT`. A pinned no-follow descriptor protects symlink targets and detects replacement of a selected path. Linux link permissions cannot be changed. Link timestamps can be changed, including on dangling links. Access-time updates use `utimensat(AT_EMPTY_PATH)` (Linux 5.8 or newer), and Linux mode writes use procfs.

The integration tests in `tests/e5_attributes.rs` cover mixed and current-item operations, cancel, pre-write validation, symlinks, item replacement and continuing after a per-item failure. Unsupported Far features include creation and change time edits, ownership, recursive directory changes, reparse-point editing, compression, encryption, and the Windows-specific attribute flags. The Windows dialog remains on its existing implementation. These Linux operations do not complete Far's `ShellSetFileAttributes` ledger entry.

## E6 System settings

The first legacy Options family in the Phase B plan, B3 System settings, now uses the shared dialog. It follows `old/far/config.cpp` lines 172–222 for checkbox order, elevation and sorting indentation, and the three localized collation choices. The generic edit field for collation is gone. Accept writes the System and System.Sort controls in one database transaction and updates live recycle-bin and autosave settings. Cancel discards the draft. The separate FolderInfo option keeps its stored value.

### Applying text sort changes

Opening a panel uses the profile's System.Sort options. Accepting a change reorders both panels without rereading the directories. Name, extension, name without extension, description and owner layers use the new ordering, including secondary layers and reversed sorts. The file lookup and mask comparisons keep their own case rules.

Ordinal comparison uses UTF-16 order. The case-insensitive option uses Unicode uppercase mapping. Numeric sorting compares ASCII digit runs by magnitude at arbitrary length and puts longer runs of leading zeroes first for equal numbers. On Linux, invariant ordering uses a fixed English UTF-8 collation and linguistic ordering uses `LC_ALL`, `LC_COLLATE`, and `LANG` through POSIX locale objects. If the requested locale is unavailable, comparison falls back to ordinal. These use the system's weighting tables. Exact Windows invariant weights and Windows locale-specific casing remain open. This implementation uses the existing libc dependency and keeps the process locale unchanged.

## Remaining Phase E work

- Complete the remaining edit-field and combobox behavior, including multiline editing and scrolling. Add list boxes and user controls, and extend control notifications. Radio groups and three-state checkboxes are covered below.
- Extend mouse coverage to the remaining controls, notifications and close vetoes. Extend builder bindings, flag dependencies, separators with text, columns and layout.
- Migrate the other Phase B dialogs with their existing settings and tests. Complete the unsupported attribute operations and the remaining link and directory creation behavior from `setattr.cpp`, `flink.cpp` and `mkdir.cpp`.
- Review `Dialog::ProcessKey`, `Dialog::ProcessMouse`, focus methods, `DialogBuilder::LinkFlags` and the remaining ledger rows when their additional item types and notification paths are exercised.

## E4 filesystem link dialog

Files → Create link and Alt+F6 enter the item-based ShellCopy link dialog. The reference is `config.cpp:3123`, `filelist.cpp:5563`, `copy.cpp:653–975,1086–1107,1549–1563,2493–2506` and `flink.cpp:508–526,675–758` at `9d4608d`.

A file selection defaults to a hard link. Directory-only selections default to a directory junction. The destination starts at the visible passive directory, or at the single source name when both panels show the same directory or the passive panel is hidden. Multi-destination mode accepts comma and semicolon separators outside quotes. The dialog stores accepted destinations in the Far Copy history and saves the System / MultiCopy option. Use filter evaluates the configured Copy-area predicates.

The Linux backend creates hard-linked file entries and absolute symbolic links. Hard linking a directory builds directories containing hard links to the source files. A symbolic directory in this traversal remains a link. Linux represents automatic, file and directory symbolic links with the same link type. Junctions report the unavailable reparse-point operation before creating parent paths. Existing destinations, including dangling symlinks, remain intact. A hard-link error pauses the batch. Retry repeats the failed path, Skip continues with the next path, Skip all suppresses subsequent errors for that batch, and Cancel or Escape ends it. Symbolic-link failures stop and report the error. Completed objects persist and unfinished source rows stay marked. Each real directory created on the way updates open and persisted folder trees, including changes made before a later failure.

Run `cargo test --offline --test e4_links` for the menu command, Alt+F6, source selection, panel defaults, link kinds, multiple destinations, filters, partial completion and destination checks. The full ShellCopy, MkHardLink and MkSymLink rows remain open. Reparse-point and volume-mount operations, the existing-file overwrite/rename dialog, the filter button inside the link dialog, and background progress for folder operations require further work.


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
