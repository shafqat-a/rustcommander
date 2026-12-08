# Phase B — Options dialogs and far.db

> **Status:** Approved 2026-10-17. This file is the binding Phase B plan. Do not start these tasks until asked to execute.
>
> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace every Options-menu note with the dialog Far's `config.cpp` actually shows, and store those values in Far's SQLite tables.

**Architecture:** `src/configdb.rs` owns `far.db` and speaks only through `crate::platform`. `src/config.rs` holds the option fields and loads or saves them by the key and name Far uses. `src/lang.rs` is the English column of `old/far/farlang.templ.m4`. Each Options command builds a dialog from those strings and writes the fields that command reads. Dialog controls stay on the scaffold form until Phase E replaces them with `DialogBuilder`. The fields and the saved values must already match Far.

**Tech Stack:** Rust 2021, `rusqlite` with the `bundled` feature, existing ratatui forms, Linux only.

## Global Constraints

- Do not paste Far C++ into Rust. Read the function, reimplement the behavior, and check its row in `docs/far-coverage.md`.
- Do not edit `old/`. Do not commit unless the user asks.
- Linux only. No new Windows or macOS backends. A Windows-only operation still has a Rust function and a saved checkbox, and applying it returns the error Far would see when the OS cannot do it.
- `cargo test` stays green and `cargo build --release` stays usable at the end of every task.
- A one-line note is not an implementation. `actions.rs` must not answer these menu ids with `info(...)`.
- Phase B stops after the Options menu. Do not start `FileList`, the editor, or plugins. After the last task, write the Phase C plan and stop for review.
- JSON remains only as a one-time import of the scaffold `config.json`. After that import, `far.db` is the file that is read on boot.

---

### Task B1: `far.db`

**Files:**
- Create: `src/configdb.rs`
- Modify: `Cargo.toml`, `src/lib.rs`, `src/config.rs`
- Test: `src/configdb.rs` module `tests`

**Interfaces:**
- Consumes: `old/far/configdb.cpp` table statements for `general_config` (line 349), `table_keys` and `table_values` (lines 581–582), `colors` (line 1008), `filetypes` and `commands` (lines 1099–1100), and `history` (line 1966)
- Produces:

```rust
pub struct ConfigDb { /* opens far.db under the Linux config directory */ }
impl ConfigDb {
    pub fn open() -> std::io::Result<Self>;
    pub fn get_string(&self, key: &str, name: &str) -> Option<String>;
    pub fn set_string(&self, key: &str, name: &str, value: &str) -> std::io::Result<()>;
    pub fn get_bool(&self, key: &str, name: &str, default: bool) -> bool;
    pub fn set_bool(&self, key: &str, name: &str, value: bool) -> std::io::Result<()>;
    pub fn import_scaffold_json(&self, json_path: &std::path::Path) -> std::io::Result<bool>;
}
```

`import_scaffold_json` returns true only the first time it copies `config.json`. A second call returns false and does not overwrite `far.db`.

- [ ] **Step 1:** Add a test that opens a temp database, sets `SystemSettings` / `DeleteToRecycleBin` to false, reopens the same file, and reads false. Add a second test that imports a tiny `config.json` once.
- [ ] **Step 2:** Run `cargo test --lib configdb`. Expected: fail because `ConfigDb` is missing.
- [ ] **Step 3:** Add `rusqlite` with feature `bundled`. Create `general_config`, `table_keys`, `table_values`, `colors`, `filetypes`, `commands`, and `history` with that SQL. Store bools as the integers 0 and 1. `table_keys` / `table_values` are the hierarchical store highlight rules use in Task B23.
- [ ] **Step 4:** Run `cargo test --lib configdb`. Expected: pass.
- [ ] **Step 5:** Check `GeneralConfigDb`, `iGeneralConfigDb`, and the history-table creator in `docs/far-coverage.md` only for the statements this task executes. Do not commit.

### Task B2: English string table

**Files:**
- Create: `src/lang.rs`
- Modify: `src/lib.rs`
- Test: `src/lang.rs` module `tests`

**Interfaces:**
- Consumes: `old/far/farlang.templ.m4`. Language order starts with Russian, then English. English is quoted string index 1. There are 13 language lines after each `M...` name.
- Produces: `pub fn msg(id: &str) -> String`. Unknown ids return the id itself.

- [ ] **Step 1:** Test `msg("MYes") == "Yes"` and `msg("MNo")` is the English `No` line from the same file. Test a missing id returns that id.
- [ ] **Step 2:** Run `cargo test --lib lang`. Expected: fail.
- [ ] **Step 3:** Parse the template. Skip `#` comments and `upd:` markers. Do not shell out to `m4`.
- [ ] **Step 4:** Run `cargo test --lib lang`. Expected: pass.
- [ ] **Step 5:** Do not commit.

### Task B3: `Options::SystemSettings`

**Files:**
- Modify: `src/config.rs`, `src/actions.rs`
- Test: `src/config.rs` module `tests`
- Far: `old/far/config.cpp` `Options::SystemSettings` at line 172

**Fields:** `DeleteToRecycleBin`, `UseSystemCopy`, `CopyOpened`, `ScanJunction`, `SaveHistory`, `SaveFoldersHistory`, `SaveViewHistory`, `UseRegisteredTypes`, `UpdateEnvironment`, elevation modify / read / privileges, sort collation (`ordinal`, `invariant`, `linguistic`), `DigitsAsNumbers`, `CaseSensitive`, `AutoSaveSetup`.

Linux apply: elevation, registered types, and environment update are stored and return an error when something tries to perform them. The dialog still shows the checkboxes.

- [ ] **Step 1:** Test that toggling `DeleteToRecycleBin` and setting collation to `linguistic` survives `ConfigDb` reopen, and that the menu id `opt.system` does not call `info`.
- [ ] **Step 2:** Run `cargo test --lib config::tests::system_settings`. Expected: fail.
- [ ] **Step 3:** Add the fields and a checkbox form titled with `msg("MConfigSystemTitle")`. Wire `opt.system`.
- [ ] **Step 4:** Run the same test. Expected: pass.
- [ ] **Step 5:** Check `Options::SystemSettings` in the ledger. Do not commit.

### Task B4: `Options::PanelSettings`

**Far:** `config.cpp` line 225. Menu id `opt.panel`.

**Fields:** `ShowHidden`, `Highlight`, `SelectFolders`, `RightClickSelect`, `SortFolderExt`, `AllowReverseSort`, `AutoUpdateLimit` (0 means off), `AutoUpdateRemoteDrive`, `ShowColumnTitles`, `ShowPanelStatus`, `PanelDetailedJunction`, `ShowPanelTotals`, `ShowPanelFree`, `ShowPanelScrollbar`, `ShowScreensNumber`, `ShowSortMode`, `ShowDotsInRoot`.

- [ ] **Step 1:** Test `AutoUpdateLimit = 0` stays off, and `ShowHidden` round-trips.
- [ ] **Step 2:** Run `cargo test --lib config::tests::panel_settings`. Expected: fail.
- [ ] **Step 3:** Add the fields and the dialog. When the limit checkbox is clear, store 0.
- [ ] **Step 4:** Expected: pass. Check `Options::PanelSettings`. Do not commit.

### Task B5: `Options::TreeSettings`

**Far:** `config.cpp` line 267. Menu id `opt.tree`.

`TREEFILE_PROJECT` is not defined in Far's normal build. The dialog that ships has only `Tree.AutoChangeFolder` and `Tree.MinTreeCount`. Do not add the cache-path fields that sit inside that `#if`.

- [ ] **Step 1:** Test both fields round-trip, and that no cache-path field exists on the struct.
- [ ] **Step 2:** Run `cargo test --lib config::tests::tree_settings`. Expected: fail.
- [ ] **Step 3:** Add the two fields and the dialog.
- [ ] **Step 4:** Expected: pass. Check `Options::TreeSettings`. Do not commit.

### Task B6: `Options::InterfaceSettings`

**Far:** `config.cpp` line 324. Menu id `opt.interface`.

**Fields:** `Clock`, `Mouse`, `ShowKeyBar`, `ShowMenuBar`, `ScreenSaver`, `ScreenSaverTime`, `CopyShowTotal`, `CopyTimeRule`, `ShowTotal` (delete), `PgUpChangeDisk`, `VirtualTerminalRendering`, `FullWidthAwareRendering`, `ClearType`, `SetIcon`, `IconIndex`, `SetAdminIcon`, `strTitleAddons`.

`Clock`, `Mouse`, and `ShowKeyBar` already affect the draw loop. Keep that. Virtual terminal, ClearType, and console icons are stored. Applying an icon on Linux returns an error and does not change the terminal.

- [ ] **Step 1:** Test `ShowKeyBar = false` hides the key bar in the existing draw test setup, and `ScreenSaverTime` round-trips.
- [ ] **Step 2:** Run `cargo test --lib config::tests::interface_settings`. Expected: fail.
- [ ] **Step 3:** Replace the short interface form with these fields.
- [ ] **Step 4:** Expected: pass. Check `Options::InterfaceSettings`. Do not commit.

### Task B7: Languages

**Far:** `config.cpp` lines 3469–3516, `SelectInterfaceLanguage` and `SelectHelpLanguage`. Menu id `opt.language`.

The menu lists every language named in `farlang.templ.m4` (Russian, English, Czech, German, Hungarian, Polish, Spanish, Slovak, Italian, Ukrainian, Belarusian, Lithuanian, Portuguese). Choosing one stores `strLanguage` and `strHelpLanguage`. Only the English column is loaded in this phase, so a non-English choice is stored and the visible strings stay English until that language file is parsed. The menu must not say that English is the only language.

- [ ] **Step 1:** Test the menu contains `English` and `Русский`, and that choosing `Russian` stores `strLanguage = "Russian"` while `msg("MYes")` is still `"Yes"`.
- [ ] **Step 2:** Run `cargo test --lib config::tests::language_choice`. Expected: fail.
- [ ] **Step 3:** Replace the `info` note. Remove the string `"The interface language is English."`.
- [ ] **Step 4:** Expected: pass. Do not commit.

### Task B8: `Options::PluginsManagerSettings`

**Far:** `config.cpp` line 754 area. Menu id `opt.plugman`.

**Fields:** `OEMPluginsSupport`, `ScanSymlinks`, `OpenFilePlugin`, `StandardAssociation`, `EvenIfOnlyOnePlugin`, `SetFindList`, `Prefix`.

OEM plugins are a Windows loader flag. Store it. The Linux plugin host does not exist until Phase H, so applying OEM support returns an error.

- [ ] **Step 1:** Test `ScanSymlinks` round-trips and the menu id does not call `info`.
- [ ] **Step 2:** Run `cargo test --lib config::tests::plugins_manager`. Expected: fail.
- [ ] **Step 3:** Replace the short plugin-manager form.
- [ ] **Step 4:** Expected: pass. Check `Options::PluginsManagerSettings`. Do not commit.

### Task B9: `Options::DialogSettings`

**Far:** `config.cpp` line 651. Menu id `opt.dialog`.

**Fields:** `EditHistory`, `EditBlock`, `DelRemovesBlocks`, `AutoComplete`, `EULBsClear`, `MouseButton`. Far stores `MouseButton` as `0xFFFF` when the box is checked.

- [ ] **Step 1:** Test a checked mouse button is stored as `0xFFFF`, and a clear box is stored as 0.
- [ ] **Step 2:** Run `cargo test --lib config::tests::dialog_settings`. Expected: fail.
- [ ] **Step 3:** Replace the dialog-settings note.
- [ ] **Step 4:** Expected: pass. Check `Options::DialogSettings`. Do not commit.

### Task B10: `Options::VMenuSettings`

**Far:** `config.cpp` line 670. Menu id `opt.vmenu`.

**Fields:** left, right, and middle click, each one of `cancel`, `apply`, `ignore`.

- [ ] **Step 1:** Test left click `apply` survives reopen.
- [ ] **Step 2:** Run `cargo test --lib config::tests::vmenu_settings`. Expected: fail.
- [ ] **Step 3:** Replace the menu-settings note with three combos.
- [ ] **Step 4:** Expected: pass. Check `Options::VMenuSettings`. Do not commit.

### Task B11: `Options::CmdlineSettings`

**Far:** `config.cpp` line 699. Menu id `opt.cmdline`.

**Fields:** `EditBlock`, `DelRemovesBlocks`, `AutoComplete`, `UsePromptFormat`, `strPromptFormat`, `UseHomeDir`, `strHomeDir`.

- [ ] **Step 1:** Test `strPromptFormat = "$p$g"` round-trips and the prompt helper reads it when `UsePromptFormat` is set.
- [ ] **Step 2:** Run `cargo test --lib config::tests::cmdline_settings`. Expected: fail.
- [ ] **Step 3:** Replace the command-line form.
- [ ] **Step 4:** Expected: pass. Check `Options::CmdlineSettings`. Do not commit.

### Task B12: `Options::AutoCompleteSettings`

**Far:** `config.cpp` line 400. Menu id `opt.complete`.

**Fields:** `ShowList`, `ModalList`, `AppendCompletion`. `ModalList` is stored even when `ShowList` is off, and the dialog disables that box the way Far's `LinkFlags` does.

- [ ] **Step 1:** Test all three bools round-trip.
- [ ] **Step 2:** Run `cargo test --lib config::tests::autocomplete_settings`. Expected: fail.
- [ ] **Step 3:** Replace the completion form.
- [ ] **Step 4:** Expected: pass. Check `Options::AutoCompleteSettings`. Do not commit.

### Task B13: `Options::InfoPanelSettings`

**Far:** `config.cpp` line 412. Menu id `opt.info`.

**Fields:** `ShowPowerStatus`, `ShowCDInfo`, `ComputerNameFormat` (8 NetBIOS/DNS values from the `CNListItems` array), `UserNameFormat` (12 values from `UNListItems`).

Power status and CD info are stored. On Linux the info panel shows the stored choice and, when the OS has no battery or disc, shows an empty value rather than inventing one.

- [ ] **Step 1:** Test `ComputerNameFormat = ComputerNameDnsHostname` round-trips.
- [ ] **Step 2:** Run `cargo test --lib config::tests::info_panel_settings`. Expected: fail.
- [ ] **Step 3:** Replace the info-panel note.
- [ ] **Step 4:** Expected: pass. Check `Options::InfoPanelSettings`. Do not commit.

### Task B14: `Options::MaskGroupsSettings`

**Far:** `config.cpp` line 501 and `ApplyDefaultMaskGroups` at line 471. Menu id `opt.groups`.

Defaults written under general config key `Masks`:

- `arc` = the long archive mask in `ApplyDefaultMaskGroups`
- `temp` = `*.bak,*.tmp`
- `exec` = `*.exe,*.cmd,*.bat,*.com,%PATHEXT%`

Insert adds a name and a mask. Delete removes that name. Ctrl+R restores the three defaults. F7 filters the list with `FileMasks::compare`. The active profile supplies named groups to selection, panel filters, sort groups, highlighting, associations and Find Files. Insert, edit, delete and restore refresh both panels. The stored defaults keep their original values. Linux matches shell scripts for the default executable group and recognizes an undefined `<dir>` as a directory predicate.

Far expands groups before parsing the mask list. Unknown names and references to previously expanded names contribute empty text. The Rust implementation rejects expansions above 256 KiB or 512 substitution passes. The regression tests cover nested exclusions, cycles, growth limits, two isolated profiles, and live panel updates.

- [ ] **Step 1:** Test insert `mine` / `*.mine`, reopen, compare `a.mine` true, delete `mine`, and Ctrl+R restores `exec`.
- [ ] **Step 2:** Run `cargo test --lib config::tests::mask_groups`. Expected: fail.
- [ ] **Step 3:** Store groups as `general_config` rows with key `Masks`.
- [ ] **Step 4:** Expected: pass. Check `Options::MaskGroupsSettings`. Do not commit.

### Task B15: `Options::SetConfirmations`

**Far:** `config.cpp` line 727. Menu id `opt.confirm`.

**Fields:** `Copy`, `Move`, `RO`, `Drag`, `Delete`, `DeleteFolder`, `Esc`, `RemoveConnection`, `RemoveSUBST`, `DetachVHD`, `RemoveHotPlug`, `AllowReedit`, `HistoryClear`, `Exit`.

`Delete` and `Exit` already gate the running app. Keep that. `DetachVHD`, `RemoveSUBST`, and `RemoveHotPlug` are stored. Performing those operations on Linux returns an error.

- [ ] **Step 1:** Test `Confirm.Exit = false` lets quit skip the confirm, and `DetachVHD` round-trips.
- [ ] **Step 2:** Run `cargo test --lib config::tests::confirmations`. Expected: fail.
- [ ] **Step 3:** Replace the short confirm form with all 14 boxes.
- [ ] **Step 4:** Expected: pass. Check `Options::SetConfirmations`. Do not commit.

### Task B16: `Options::SetFilePanelModes`

**Far:** `config.cpp` line 1140. Menu id `opt.modes`.

The menu lists the ten view modes in display order: Brief, Medium, Full, Wide, Detailed, Descriptions, Long descriptions, Owners, Links, Alternative. Enter edits that mode's column types, widths, and status line. Ins adds a mode after the ten. Del removes only an added mode. The ten predefined names stay when the custom name is empty.

- [ ] **Step 1:** Test Full (display index 2, Far mode id 3) keeps a custom column string through reopen, and Del on Brief does nothing.
- [ ] **Step 2:** Run `cargo test --lib config::tests::panel_modes`. Expected: fail.
- [ ] **Step 3:** Read `SetFilePanelModes` and store one row per mode. Do not copy the C++.
- [ ] **Step 4:** Expected: pass. Check `Options::SetFilePanelModes`. Do not commit.

### Task B17: `Options::SetDizConfig`

**Far:** `config.cpp` `SetDizConfig`. Menu id `opt.desc`.

**Fields:** `strListNames`, `SetHidden`, `ROUpdate`, `StartPos`, `UpdateMode` (`NotUpdate`, `UpdateIfDisplayed`, `AlwaysUpdate`), `AnsiByDefault`, `SaveInUTF`.

- [ ] **Step 1:** Test `strListNames = "descript.ion,files.bbs"` round-trips and the description reader splits on that comma list.
- [ ] **Step 2:** Run `cargo test --lib config::tests::diz_config`. Expected: fail.
- [ ] **Step 3:** Replace the description form.
- [ ] **Step 4:** Expected: pass. Check `Options::SetDizConfig`. Do not commit.

### Task B18: `Options::SetFolderInfoFiles`

**Far:** `config.cpp` line 937. Menu id `opt.folderinfo`.

**Field:** `InfoPanel.strFolderInfoFiles`. Far's default string is `DirInfo,File_Id.diz,Descript.ion,ReadMe.*,Read.Me`.

- [ ] **Step 1:** Test the default string is that value, and an edited string round-trips.
- [ ] **Step 2:** Run `cargo test --lib config::tests::folder_info_files`. Expected: fail.
- [ ] **Step 3:** Replace the folder-info note with the edit field.
- [ ] **Step 4:** Expected: pass. Check `Options::SetFolderInfoFiles`. Do not commit.

### Task B19: `Options::ViewerConfig`

**Far:** `config.cpp` line 792. Menu id `opt.viewer`.

**Fields from that function:** external viewer toggle and command, `PersistentBlocks`, `TabSize`, `ShowArrows`, `Visible0x00`, `ShowScrollbar`, `SavePos`, `SaveCodepage`, `SaveShortPos`, `MaxLineSize`, `SaveViewMode`, `SaveWrapMode`, `DetectDumpMode`, `AutoDetectCodePage`, `DefaultCodePage`.

The viewer does not honor all of these until Phase G. This task stores them and makes the viewer read `TabSize`, wrap, and visible-NUL. It must not refuse a file for size.

- [ ] **Step 1:** Test `TabSize = 4` is what the viewer uses for a line that contains a tab, and `MaxLineSize` round-trips.
- [ ] **Step 2:** Run `cargo test --lib config::tests::viewer_config`. Expected: fail.
- [ ] **Step 3:** Replace the viewer form with every field in `ViewerConfig`.
- [ ] **Step 4:** Expected: pass. Check `Options::ViewerConfig`. Do not commit.

### Task B20: `Options::EditorConfig`

**Far:** `config.cpp` line 880. Menu id `opt.editor`.

**Fields from that function:** external editor toggle and command, `ExpandTabs`, `PersistentBlocks`, `DelRemovesBlocks`, `AutoIndent`, `TabSize`, `ShowWhiteSpace`, `CursorBeyondEOL`, `SearchSelFound`, `SearchCursorAtEnd`, `ShowScrollBar`, `ShowLineNumbers`, `SavePos`, `SaveShortPos`, `EditOpenedForWrite`, `ReadOnlyLock` (two bits: lock, and warn), `AutoDetectCodePage`, `DefaultCodePage`.

This task stores them and makes the editor use `TabSize` and `AutoIndent`. The 16MB and NUL refusals stay until Phase G. Do not remove them in this phase.

- [ ] **Step 1:** Test `TabSize = 2` and `AutoIndent = true` round-trip.
- [ ] **Step 2:** Run `cargo test --lib config::tests::editor_config`. Expected: fail.
- [ ] **Step 3:** Replace the editor form.
- [ ] **Step 4:** Expected: pass. Check `Options::EditorConfig`. Do not commit.

### Task B21: Code pages

**Far:** `config.cpp` lines 3561–3565, `codepages::instance().SelectCodePage`. Menu id `opt.codepage`.

The dialog lists the code pages Far offers in `codepage.cpp` for the select-all mode: UTF-8, the system ANSI page, and OEM. On Linux the system ANSI page is UTF-8 and OEM is not a console code page. The list still contains UTF-8 and the named legacy pages Far shows (437, 850, 866, 1251, 1252, 20866). The chosen page is stored as `DefaultCodePage` for both viewer and editor. Switching pages in the viewer screen is Phase G. This task only stores the choice and stops saying that F8 toggles UTF-8 and Latin-1 as the whole feature.

- [ ] **Step 1:** Test choosing 1252 stores `1252` and the menu contains `UTF-8`.
- [ ] **Step 2:** Run `cargo test --lib config::tests::code_pages`. Expected: fail.
- [ ] **Step 3:** Replace the code-page note.
- [ ] **Step 4:** Expected: pass. Check the `SelectCodePage` row. Do not commit.

### Task B22: `SetColors`

**Far:** `old/far/setcolor.cpp` `SetColors`. Menu id `opt.colors`.

Store each palette index Far writes into the `colors` table (`name TEXT PRIMARY KEY`, `value BLOB`). The dialog edits the indexes `SetColors` puts on screen. Built-in schemes default, black, midnight, and white remain selectable and write those indexes.

- [ ] **Step 1:** Test setting the panel background index, reopening the database, and reading the same byte.
- [ ] **Step 2:** Run `cargo test --lib config::tests::set_colors`. Expected: fail.
- [ ] **Step 3:** Read `SetColors` and save through `colors`. Do not copy the C++.
- [ ] **Step 4:** Expected: pass. Check `SetColors`. Do not commit.

### Task B23: File highlighting

**Far:** `old/far/hilight.cpp` `HighlightFiles::HiEdit`. Menu id `opt.highlight`.

Each rule has a mask, mark, file and mark colors, and `ContinueProcessing`. Built-in groups `<exec>`, `<arc>`, and `<dir>` use Phase A's `FileMasks`. Insert, edit, delete, and move are the keys `HiEdit` handles. `highlight::configuration::Save` writes the hierarchical store from Task B1: key `Highlight` with children `Group0..` and `LastGroup0..`, and key `SortGroups` with `UpperGroup0..` and `LowerGroup0..`. Each child stores the filter plus `Colors`, `Mark`, `MarkChar`, and `ContinueProcessing` as `SaveHighlight` does in `hilight.cpp`.

- [ ] **Step 1:** Test a rule `*.log` with a chosen foreground survives reopen and matches `a.log`.
- [ ] **Step 2:** Run `cargo test --lib config::tests::highlight`. Expected: fail.
- [ ] **Step 3:** Replace the highlight form. Drawing already calls `Mask::matches`. Point it at the saved rules.
- [ ] **Step 4:** Expected: pass. Check `HighlightFiles::HiEdit`. Do not commit.

### Task B24: Save setup

**Far:** `config.cpp` line 3573, `Options::Save(true)`. Menu id `opt.save` and Shift+F9.

Save writes every field from B3–B23 into `far.db` immediately. Auto-save on quit stays. After B1's import, quit must not write `config.json` except when the import has not run yet.

- [ ] **Step 1:** Test Shift+F9 handler calls save, then a new `ConfigDb::open` sees the edited `DeleteToRecycleBin`.
- [ ] **Step 2:** Run `cargo test --lib config::tests::save_setup`. Expected: fail.
- [ ] **Step 3:** Wire `opt.save`.
- [ ] **Step 4:** Expected: pass. Check `Options::Save`. Do not commit.

### Task B25: Close Phase B

- [ ] **Step 1:** Search `src/` for `is English`, `is not available`, and `info(app, "Dialog settings"`. Expected: no Options-menu note remains. Plugin configuration (`opt.plugins`) may stay a note until Phase H.
- [ ] **Step 2:** Run `cargo test --offline`. Expected: pass, no warnings.
- [ ] **Step 3:** Run `cargo build --release --offline`. Expected: success.
- [ ] **Step 4:** Write the Phase C plan for `FileList` method by method, from the approved phase list, and stop. Do not start panels.
