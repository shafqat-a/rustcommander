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

## Remaining Phase E work

- Extend the model to edit fields, radio and three-state controls, lists, comboboxes and user controls. Port the corresponding keyboard, hotkey, multiline and scrolling behavior.
- Extend mouse coverage to the remaining controls, notifications and close vetoes. Extend builder bindings, flag dependencies, separators with text, columns and layout.
- Migrate the other Phase B dialogs with their existing settings and tests. Port attribute, link and mkdir behavior from `setattr.cpp`, `flink.cpp` and `mkdir.cpp`.
- Review `Dialog::ProcessKey`, `Dialog::ProcessMouse`, focus methods, `DialogBuilder::LinkFlags` and the remaining ledger rows when their additional item types and notification paths are exercised.
