# Phase E dialog port

The keyboard and control behavior comes from `old/far/dialog.cpp` and the declarations in `old/far/dialog.hpp`. Options dialog construction follows `old/far/FarDlgBuilder.cpp`. The reference for this review is pinned at `9d4608d`.

## E1 keyboard focus and the AutoComplete dialog

`src/dialog.rs` gives each checkbox and button its own item ID. Labels, separators and disabled items are skipped when focus moves. Space toggles a checkbox, and Enter from a checkbox accepts through the enabled default button. Enter on a button activates that button. Ctrl+Enter chooses the default button even when another button has focus. Escape, F10 and the cancel button discard the draft.

The builder implements the checkbox dependency in `Options::AutoCompleteSettings` at `config.cpp:400`. Changing Show list disables or enables Modal mode while preserving its stored value. The dialog accepts through the existing settings save path. `DialogBuilder::AddOKCancel` adds a separator, a default accept button and a cancel button, with standard or custom captions.

The original entry failed `checkbox_enter_activates_the_default_button_in_autocomplete` because Enter toggled the focused checkbox. Run `cargo test --offline --test e1_dialog` for keyboard and builder regressions and `cargo test --offline --lib autocomplete_settings` for the migrated dialog's rendered control styles, linked values and Far settings storage.

## Remaining Phase E work

- Extend the model to edit fields, radio and three-state controls, lists, comboboxes and user controls. Port the corresponding keyboard, hotkey, multiline and scrolling behavior.
- Add item geometry and hit testing for dialog mouse dispatch, notifications and close vetoes. Extend builder bindings, flag dependencies, separators with text, columns and layout.
- Migrate the other Phase B dialogs with their existing settings and tests. Port attribute, link and mkdir behavior from `setattr.cpp`, `flink.cpp` and `mkdir.cpp`.
- Review `Dialog::ProcessKey`, `Dialog::ProcessMouse`, focus methods, `DialogBuilder::LinkFlags` and the remaining ledger rows when their additional item types and notification paths are exercised.
