# Phase C — FileList, method by method

## Linux integration status

C1–C10 passed. The final integrated checks include Linux filename case collisions, stable provider identity, selection counts, scrolling and the shared filter rule dialog. Native plugin callbacks and recursive file jobs continue in H and F.

> **Status:** Execution authorized 2026-10-17. Phase B's B24 approval and B25 verification gate completed; The C1–C10 Linux file-list integration gate passed on 2026-12-09. The method ledger tracks outstanding parity work.
>
> **For agentic workers:** Use the approved full plan's function procedure: read the Far declaration and body, add a failing behavior test, implement original Rust, check only the matching existing coverage rows, then run the relevant tests. Keep the nine areas below in order.

**Goal:** Replace the scaffold file panel with Far's disk and item listing behavior, sort and selection rules, view modes, descriptions, highlighting, filtering, and a data source for plugin supplied items. Keep the Linux application usable after each integration.

**Architecture:** `src/filelist.rs` remains the public panel model but its scaffold behavior is rewritten as Far shaped methods, without a second compatibility model. Dedicated `src/dizlist.rs`, `src/filefilterparams.rs`, and `src/filefilter.rs` hold their corresponding Far concepts. `src/draw.rs` paints from the model; `src/input.rs`, `src/actions.rs`, and `src/menus.rs` route keys and forms. Host file access stays in `src/platform`; tests use temporary directories and `ConfigDb::open_at` when database state is needed. No plugin loader is introduced here.

**Sources:** `old/far/filelist.hpp` and `filelist.cpp` are primary. Consult `old/far/panel.*`, `filefilter.*`, `filefilterparams.*`, `dizlist.*`, `hilight.*`, and `config.cpp`'s built-in panel modes where each task says so. Read-only `old/`; write original Rust. Linux first. No OS calls, `std::fs`, `std::process`, `std::env`, or OS-specific `cfg` outside `src/platform`. Do not format the whole tree.

## Boundary and ledger rules

The approved Phase C paragraph in the full plan is nine ordered areas, not a promise to check every row under nine whole Far source files. `FileList` contains later-phase command execution, copy/delete, native plugin calls, window integration, and background watcher methods. They remain unchecked until their owning phase; a passing panel test cannot check them. Do not invent rows. Before work, run `python3 tools/far_coverage.py` as instructed by the full plan, preserve existing marks, and review its output against `docs/far-coverage.md`; its heuristic also emits false positives such as `m_Owner`, `operator`, and `std::move`. Do not check those as Far behavior.

The full plan says `ReadFileList`; the function in this Far revision is **`FileList::ReadFileNames`** (`filelist.cpp:6926`), called by `FileList::Update`. The requested `GetSelPosition` is a **field** in `filelist.hpp`, not a method; `FileList::GetSelName` (`filelist.cpp:3990`) mutates it. Test that cursor through `GetSelName` and do not add a `GetSelPosition` ledger row. Numeric keypad Insert is `KEY_NUMPAD0`; `Ctrl+M` invokes `RestoreSelection` (`filelist.cpp:1651`), not a numeric selection count.

The ledger rows listed per task are the existing rows to consider checking **only after a Rust test locks the corresponding behavior**. Some methods have several branches; leave a row open if the implemented slice cannot reasonably represent the method. Record partial evidence in the task review instead of checking it. In particular, B23 checked `highlight::configuration::HiEdit`; its deferred `ContinueProcessing` and sorting behavior still need tests here, but the mark must not be used as evidence that the whole `hilight.cpp` path is complete.

## Execution and parallel work

One integration owner sequences C1 through C9, runs the task gates, and updates the ledger. Many workers can research or implement independent modules in isolated branches/worktrees. No two workers edit the shared `src/filelist.rs`, `src/actions.rs`, `src/input.rs`, `src/draw.rs`, `src/config.rs`, or `docs/far-coverage.md` concurrently; queue their patches for the integration owner. Each worker gets an exact file list and tests. Merge only after predecessor interfaces and tests are green.

| Wave | Safe concurrent assignments | Integration dependency |
| --- | --- | --- |
| 0 | Source/ledger audits for C1–C9; fixture design for descriptions, filters, and plugin items; no shared edits | B24 approved, B25 green |
| 1 | C1 integration owner on `filelist.rs`; C6 worker on `dizlist.rs`; C7 worker on `filefilterparams.rs`; C3 worker can write a mode/render test brief without changing shared files | C1 defines `Entry` and item-source contract |
| 2 | C2 sorting, C3 modes, C4 selection, C5 selection iterator are separate patches to shared files, merged **in that order**; C6/C7 modules can continue independently | C1 merged; C5 follows C4 |
| 3 | C6 descriptions, C7 highlighting, C8 filter, C9 plugin items integrate **in that order**; workers may prepare isolated patches concurrently | C3/C5 merged; C8 consumes C7 filter params; C9 consumes stable item model |

Every code task: (1) read cited Far declarations and bodies, (2) add a failing test named for the method/behavior, (3) run its targeted `cargo test --offline --lib ...` and capture failure, (4) implement and rerun it, (5) run `cargo test --offline` and `cargo build --release --offline` after integration, (6) check only justified ledger rows. No test may open the user's real `far.db` or depend on the host home directory. Use temporary paths and `ConfigDb::open_at`. Follow the already authorized commit/review workflow from the controller; do not infer commit approval from this draft alone.

---

### Task C1: Read disk items and parent entry

**Far:** `FileList::Update`, `ReadFileNames`, `FillParentPoint`, `MoveSelection`, `CorrectPosition` (`filelist.cpp:6877, 6926, 7796, 7361, 621`); `ShouldHideFilesFromView` at `filelist.cpp:6912`; `Panel::InitCurDir` and `filelist.hpp` item fields.

**Rust:** Rewrite `FileList::open/reload/load_entries/rebuild_view` in `src/filelist.rs`; use `platform::fs::read_directory` and `platform::path` only. Add the smallest explicit item-source contract needed later by C9; record original enumeration position. Keep public state and current-file preservation coherent for `state.rs` and jobs. Add `TreatDotFilesAsHidden` as a separate option only if the Far config value is available or add its Phase C load path; `ShowHidden` alone cannot reproduce the Far predicate. Respect `ShowDotsInRoot` when deciding whether `/` gets `..`; always keep a generated parent outside a non-root disk directory, never treat the host directory entry `.` or `..` as a file.

**Tests:** Temp directory with `a`, `.dot`, an explicitly hidden attribute item where Linux can represent it, a symlink, and a subdirectory. Lock `ShowHidden` versus `TreatDotFilesAsHidden` independently, `..` first outside root, root setting, no duplicate parent, symlink metadata without following it, read failure that leaves a usable/error panel, refresh preserving the current item and valid selection. If Linux lacks an independent hidden attribute setter, test the predicate with synthetic `FileInfo` and a real dotfile separately. Compare Far's selection transfer for same-name replacement before claiming `MoveSelection`.

**Ledger:** `FileList::Update`, `FileList::ReadFileNames`, `FileList::FillParentPoint`, `FileList::MoveSelection`, `FileList::CorrectPosition` and existing `ShouldHideFilesFromView` row; check only the methods covered in full. There is no `ReadFileList` row.

### Task C2: Sort modes and sort switches

**Far:** `default_sort_layers`, `list_less::compare`, `FileList::SortFileList` (`filelist.cpp:168, 725, 807`); `SetSortMode`, `ApplySortMode`, `ChangeDirectoriesFirst`, `SetSelectedFirstMode`, `ChangeSortOrder`, `ReadSortGroups`, `SelectSortMode` (`filelist.cpp:3539–3608, 4896, 5570–5580, 7700 area`). Read the `SortModes` table at `filelist.cpp:130–155`, `panel.hpp` sort enum, and `config.cpp:2408` for saved layer defaults.

**Rust:** Expand `SortBy` and the Left/Right sort menu plus Ctrl+F3–F12 routing to the Far modes that Linux metadata can supply: unsorted, name/name-only, extension, write/create/access/change time, size/allocation, description, owner, hard-link count and stream fields where supported. Apply Far's mode-specific default direction and tie layers, `..` first, directories first, sort group, selected first, and reverse rules. Preserve cursor identity. Unsorted uses original item order (including plugin item order), never an equality comparator over a reordered vector. Read `SortGroups/UpperGroupN` and `LowerGroupN` through temp DB for group sort; do not silently substitute the current `<exec>/<arc>/<dir>` rank. Expose unsupported Linux stream metadata faithfully through platform-derived values, with a focused test.

**Tests:** Deliberately shuffled mixed entries with ties, dirs, parent, selected item and group rules; compare order and cursor after each switch, reverse twice, selected-first toggled after selecting, unsort after several sorts, reload, case-sensitive names on Linux, null timestamps, and sort layer database reopening. Verify Left/Right menu ids and shortcuts set the active panel only.

**Ledger:** `default_sort_layers`, `FileList::SortFileList`, `FileList::SetSortMode`, `FileList::ApplySortMode`, `FileList::ChangeDirectoriesFirst`, `FileList::SetSelectedFirstMode`, `FileList::ChangeSortOrder`, `FileList::ReadSortGroups`, `FileList::SelectSortMode` as genuinely covered. Leave custom plugin sort callback rows open for Phase H.

### Task C3: Built-in view modes 0–9 and column-major layout

**Far:** `FileList::SetViewMode`, `PrepareViewSettings`, `PreparePanelView`, `PrepareColumnWidths`, `PrepareStripes`, `GetPlainString`, `ShowList`, `IsColumnDisplayed`, `GetColumnsCount` (`filelist.cpp:3465, 3830, 7890–9303`); built-in mode definitions in `config.cpp:966–1117`.

**Rust:** Derive all ten built-in modes from Far's panel/status columns, widths, title/visibility, and full-screen rules. Use saved panel mode definitions from B16 where present, keeping the built-in defaults accurate. `src/draw.rs` must render brief and medium column-major as Far stripes; selection/cursor, scroll, clipping, and status line must address the same item index. Render descriptions, owner, links, and allocation from the item model, with platform-only metadata access.

**Tests:** Headless buffers at fixed terminal sizes assert headers and the position of item 0, item `rows`, and the last visible item in modes 1 and 2; all modes 0–9 show expected columns from Far's defaults; narrow panel clips safely and modes 6/7 differ in description width. Test view switch preserves selected/current entry. Do not assert every pixel of the whole screen where one semantic cell is enough.

**Ledger:** `FileList::SetViewMode`, `FileList::PrepareViewSettings`, `FileList::PreparePanelView`, `FileList::PrepareColumnWidths`, `FileList::PrepareStripes`, `FileList::GetPlainString`, `FileList::ShowList`, `FileList::IsColumnDisplayed`, `FileList::GetColumnsCount` only where matching tests cover the body. Panel shell rows stay for D.

### Task C4: Select, invert, save, and restore

**Far:** `FileList::Select`, `SelectFiles`, `SaveSelection`, `RestoreSelection`, `ClearSelection`, `IsSelected`, `MoveSelection` and the selection branches of `ProcessKey` (`filelist.cpp:2635, 4114, 4649–4687, 1167–2630`). `Ctrl+M` branch at 1651; Insert/numpad 0 at 2476; plus/minus/asterisk at 1336–1375.

**Rust:** Give one selection path to keyboard, menu, and jobs. Insert toggles current then advances; `+`/`-` use Far's mask selection form; `*` inverts according to `SelectFolders`; Shift+plus/minus, Ctrl/Alt variants and `Ctrl+M` follow their Far branches. Parent is never selected. Update counts and selected-first ordering immediately. Save prior state at the points Far does, so restore actually restores the prior selection; avoid duplicating selection logic in `actions.rs`.

**Tests:** Real key events through `input.rs` plus model tests: parent and directory policy, Insert at last row, keypad Insert, matching and invalid mask, plus/minus/asterisk variants, previous selection restored by Ctrl+M, selection preserved by refresh and sort, selected-first and counts after each change. A dialog cancel must leave selection unchanged.

**Ledger:** `FileList::Select`, `FileList::SelectFiles`, `FileList::SaveSelection`, `FileList::RestoreSelection`, `FileList::ClearSelection`, `FileList::IsSelected`, `FileList::GetSelCount`, `FileList::GetRealSelCount`; `FileList::ProcessKey` only after this and other owned branches have a defensible complete test set, otherwise leave it open.

### Task C5: Selection enumeration for file jobs

**Far:** `FileList::GetSelName`, `ClearLastGetSelection`, `GetLastSelectedItem`, `GetCurName`, `GetCurBaseName`, `GetFileName` (`filelist.cpp:3990–4098, 4694`); `GetSelPosition` and `LastSelPosition` fields in `filelist.hpp:453`.

**Rust:** Provide an explicit reset/next selection iterator matching the Far call protocol. When nothing is selected, yield the current item once; when selected, yield each selected item in panel order. Preserve the last yielded identity for `ClearLastGetSelection` after a successful copy/delete. Replace `targets()` snapshots in the job entry points where they produce different iteration or clearing behavior, without beginning Phase F's job rewrite. `GetSelName` itself can yield the current `..` item when nothing is selected; the consuming file job decides whether that item is actionable. Keep `ReturnCurrentFile` semantics explicit.

**Tests:** Reset then enumerate two selected entries; exhaustion; reset and repeat; zero selection/current fallback; `ReturnCurrentFile`; current parent is yielded but ignored by file jobs; clear last after a selected item; selection changed or sorted between calls; copy/delete target collection uses the same order and no duplicate. Test names mention `GetSelName`; there is no `GetSelPosition` method row.

**Ledger:** `FileList::GetSelName`, `FileList::ClearLastGetSelection`, `FileList::GetLastSelectedItem`, `FileList::GetCurName`, `FileList::GetCurBaseName`, `FileList::GetFileName` where tests cover them. Leave `FileList::CopyFiles` and delete job rows for F.

**C5 Linux review (2026-12-09).** C4 at `d982705` merged with master at `63ff79e` in `0e4b9c5`. All 175 baseline tests passed. The release binary opened a two-item copy dialog after two Insert presses in a Linux pseudo-terminal. The source reference for C5 was the pinned `old` revision `9d4608d`.

Copy and delete take marked items in visible panel order at job start, per the user's ordering decision. The stepped job clears each completed root by identity. A skipped child keeps its directory marked. The descending-name regression previously left all three rows marked after one copy succeeded and the next failed. It now leaves the failed and pending rows marked. The temporary-panel F8 regression previously removed two same-name rows for one selection. It now removes the yielded path and preserves both disk files.

The Linux model and job changes are in `src/filelist.rs`, `src/actions.rs` and `src/jobs.rs`. Run `cargo test --offline --lib get_sel_name` for the eight model and input-dispatch tests in `src/filelist/selection_tests.rs`. The ledger records the tested enumeration, last-item clearing and lookup, current-name and indexed file-info behavior. The archive-host basename case has a test. Native plugin basename handling remains open under `FileList::GetCurBaseName`. File-job engine coverage belongs to Phase F.

On a Linux filesystem panel, Shift+F5 and Shift+F6 enumerate only the current row. The dialog starts with its filename and resolves relative destinations in its source directory. Cancelling leaves marks available for the next ordinary F5 or F6. A successful current-file copy also keeps its source marked. A replaced source is rejected at confirmation. Run `cargo test --offline --lib shifted_transfer` for both commands, the parent row, cancellation and selection retention. Virtual provider copies still depend on the plugin transfer API.

### Task C6: `DizList` descriptions

**Far:** `DizList::Reset`, `Read`, `Get`, `Find`, `Insert`, `Erase`, `Flush`, `Set`, `CopyDiz` (`dizlist.cpp`); `FileList::ReadDiz`, `GetDizName`, `GetDescription`, `DescribeFiles`, `DeleteDiz`, `FlushDiz`, `CopyDiz` (`filelist.cpp:5098–5199, 7687`). Read `DizList::Read`'s quoted-name and indented continuation parser and `Get`'s optional leading file-size stripping.

**Rust:** Add `src/dizlist.rs` with ordered entries and multiline description text. Use the B17 `DizSettings` fields by their actual names: `ListNames`, `SetHidden`, `ROUpdate`, `StartPos`, `UpdateMode`, `AnsiByDefault`, and `SaveInUTF`. Read and write bytes only through `platform::fs`. `Read` detects a supported Unicode signature/code page as Far's `GetFileCodepage` does; without a signature it uses `AnsiByDefault` to choose the platform ANSI or OEM fallback. Retain the detected/fallback encoding on the `DizList`. `Flush` preserves that encoding for an existing file unless `SaveInUTF` requests UTF-8; a new file chooses UTF-8 when `SaveInUTF` is true and otherwise the configured ANSI/OEM fallback. Prepare and validate the complete encoded output before replacing any file bytes. If the required decoder or encoder is unavailable or cannot represent text, implement the narrow conversion prerequisite or return a visible error with the existing bytes intact; never use lossy conversion or mark `Read`/`Flush` covered on that path. On a read-only file, `ROUpdate=false` requires the Far confirmation and declining leaves bytes and attributes unchanged; `ROUpdate=true` proceeds without that prompt, with a real write failure reported. Keep `SetHidden` and `UpdateMode` behavior tied to their B17 settings. Wire mode 6 and 7, sort by description, and Describe command. Save through a platform replace helper after successful conversion.

**Tests:** Temp `descript.ion` with plain/quoted names, spaces, one-line description, indented long continuation, blank lines, optional size prefix, duplicate names, configured alternative names and fallback, read disabled, modification then reopen, erase, and cancellation leaving file bytes unchanged. Add non-ASCII read/edit/flush/reopen fixtures for UTF-8 and one supported legacy code page: assert the existing encoding is retained when `SaveInUTF=false`, then assert `SaveInUTF=true` converts to UTF-8 and reopens with the same text. Test the `AnsiByDefault` fallback on an unsigned file and the new-file encoding choice. An unavailable converter or unrepresentable character must produce a visible failure before replacement, preserving original bytes exactly. Use a read-only fixture to test `ROUpdate=false` with No and Yes outcomes and `ROUpdate=true` without confirmation; verify original permissions on a refused update. Check short-name fallback and mode 6/7 rendering.

**Ledger:** `DizList::Reset`, `Read`, `Get`, `Find`, `Insert`, `Erase`, `Flush`, `Set`, `CopyDiz`; `FileList::ReadDiz`, `GetDizName`, `GetDescription`, `DescribeFiles`, `DeleteDiz`, `FlushDiz`, `CopyDiz` only where corresponding tests exist. Do not check `dizlist.hpp`'s `GetDizName` without its behavior test.

**C6 Linux review (2026-12-09).** The C5 integration includes the ordered DizList and safe replacement foundation from `phase-c-diz`. Integrating `5930216` connects that data to panel loading, both description modes, description sorting, and Ctrl+Z. Selected Describe targets follow C5 panel order. Saving one clears its mark, and cancelling leaves the remaining items marked. Disk copy, move, and delete apply the source panel's UpdateMode only to completed roots. A read-only metadata prompt or encoding error preserves the file operation's completion status. The batch rereads destination descriptions before replacement, including on confirmation.

Regression fixtures first reproduced a Describe prompt for an unmarked cursor row, missing description records after a partial copy, a blocking read on a named pipe, and a missing description after renaming a file to its short alias. The tests exercise the public key and job paths, mode 6/7 rendering, the read-only confirmation, modes 0/1/2, preservation of unrelated records and ordered multiline text. The Linux pseudo-terminal check used two marked files, Ctrl+Z, a saved edit, Esc on the second, Ctrl+6, and F5 with an existing destination description list.

Linux preserves the configured list filename. A leading dot controls native hidden-name behavior. Linux lacks Far's independent SetHidden bit and an implicit OEM code page. An unsigned list with no configured converter reports an error before replacement. Signed UTF files and the Linux ANSI UTF-8 setting work through the UI. Native plugin description retrieval, legacy best-fit name lookup, and SetHidden-specific flush behavior remain open in the ledger. Recursive file-job engine coverage remains with Phase F.

### Task C7: `FileFilterParams` highlighting

**Far:** `FileFilterParams::SetMask`, `SetDate`, `SetSize`, `SetAttr`, `SetColors`, `FileInFilter` (`filefilterparams.cpp`); `highlight::configuration::GetHiColor`, `GetGroup`, `UpdateHighlighting`, `ApplyFinalColor` (`hilight.cpp`); `FileList::GetShowColor`, `ReadSortGroups` (`filelist.cpp:7774`). Use the B23 hierarchical `Highlight/GroupN` store, and distinguish it from `SortGroups`.

**Rust:** Model highlight rules as file filter parameters, rather than treating the three built-in masks as the entire rule list. Match mask, attributes, size and date where enabled; compose colors and marks with Far's `ContinueProcessing` rule across multiple matches. Include the normal and selected row palette states. Keep `src/draw.rs` a painter that consumes the resolved style; do not let it decide first-match precedence. Load/save through `ConfigDb::open_at` in tests and preserve B23 data compatibility.

**Tests:** Rule order; overlapping masks where first rule continues and second changes color/mark; first rule stops; directory rule versus selected row; mask exclusion; size/date/attribute conditions; saved rule reopens unchanged; normal fallback when nothing matches. These tests directly close B23's deferred first-match limitation.

**Ledger:** Relevant existing `FileFilterParams::SetMask`, `SetDate`, `SetSize`, `SetAttr`, `SetColors`, `FileInFilter` rows and the named `highlight::configuration` rows only after their behavior is fully represented. Do not re-check B23's already checked `HiEdit` or claim every `hilight.cpp` helper is done.

**C7 Linux review (2026-12-09).** The C7 branch at `25e32a7` supplied the filter and color model, B23 persistence and composition tests. The original painter targeted the pre-C3 layout. In the integrated buffer test, a continued rule should replace mark A with B, but the pre-C7 painter displayed the filename's first letter. The current painter prepares the predicates once per panel draw, resolves each visible item once and applies its colors across the stripe. A selection check precedes a separately colored highlight mark.

The pinned defaults in `old/far/hilight.cpp` cover hidden, system and directory attributes plus executable, archive and temporary masks. On disk, paint order is `Highlight/GroupN`, `SortGroups/UpperGroupN`, `SortGroups/LowerGroupN`, then `Highlight/LastGroupN`. The GroupN editor preserves the other sections and refreshes both panels while retaining selection. Tests exercise all four sections, transparent and inherited marks, legacy colors, four row states, persisted predicates, and the extended indexed palette. The edits are in `src/hilight.rs`, `config.rs`, `filefilterparams.rs`, `filelist.rs`, `filemasks.rs`, `actions.rs` and `draw.rs`, with a module declaration in `lib.rs`.

The ledger checks the six tested filter methods plus `GetGroup` and `GetHiColor`. `ApplyFinalColor` and `GetShowColor` retain partial evidence for Linux terminal color rendering. `UpdateHighlighting` retains partial evidence for the live panel refresh. B14 now refreshes profile mask groups in both panels after group edits. Native plugin panel flags need further integration.

### Task C8: Ctrl+I Far panel filter

**Far:** `filters::EditFilters`, `multifilter::FileInFilterEx`, `FileInFilter`, `IsEnabledOnPanel`, `filters::LoadFilter`, `SaveFilter` (`filefilter.cpp`); `FileFilterConfig` (`filefilterparams.cpp:862`); `FileList::EditFilter`, `FilterIsEnabled`, `FileInFilter`, `GetFilteredExtensions` (`filelist.cpp:3695–3707, 4707–4895`).

**Rust:** Replace the single mask text form opened by Ctrl+I with Far's include/exclude filter list and edit form, using C7's `FileFilterParams`. Support mask, size above/below and absolute/relative date bounds, the panel's left/right filter area, and directory inclusion rules. Persist filters in the existing hierarchical database model when Far does. Update current time when the filter executes so relative dates remain relative; apply to disk and C9 item-source entries. Keep visibility filtering separate from selection and highlighting.

**Tests:** Ctrl+I opens the filter list, adds/edits/deletes an include/exclude item, cancel leaves prior panel and DB state intact; file at size boundaries; before/after date and relative date after clock advance; directory behavior; left/right independence; excluded extension tracking; refresh after filter change; persisted filter reopens via temp DB. Use deterministic timestamps and a controllable clock, not wall-clock sleeps.

**Ledger:** `filters::EditFilters`, `multifilter::UpdateCurrentTime`, `FileInFilterEx`, `FileInFilter`, `IsEnabledOnPanel`, `filters::LoadFilter`, `SaveFilter`; `FileFilterConfig`; `FileList::EditFilter`, `FilterIsEnabled`, `FileInFilter`, `GetFilteredExtensions` after matching tests. Leave unrelated find/copy filter area rows until their phases.

**C8 Linux review (2026-12-09).** At the pinned `old` revision `9d4608d`, `filefilter.cpp` processes user rules, the folders rule, and extension rules in that order. The Linux implementation in `src/filefilter.rs` reads the Far hierarchy and legacy flags and applies each panel's flags to C7 predicates. The Ctrl+I list and condition form in `src/filtermenu.rs` use the normal input, widget, and action dispatch. Accepting changes refreshes both panels with their own flags. The database write is transactional. Cancelling discards the draft. Bulk selection changes only visible rows.

The original Ctrl+I entry opened a mask form. Bulk selection marked a filtered-out row. The first accepted-edit implementation missed a file created while the list was open, and the first form implementation accepted an invalid enabled size. Input tests now cover all four cases. Indexed panel tests advance a supplied clock across a relative-date boundary. Matcher tests cover strong precedence, directories, inclusive size/date bounds, and case-insensitive automatic extensions. A temporary database test checks legacy import, modern save, and reopen. A release pseudo-terminal test applies an extension include, restarts, cancels an exclusion and checks both area flags in SQLite.

The ledger records the tested panel editing, predicate evaluation, extension tracking and persistence. The broader `FileFilterConfig` dialog remains open for Far's full control layout, date shortcuts and highlighting-specific controls. Non-panel filter workflows and native plugin metadata are outside C8.

### Task C9: Plugin supplied panel items, without loading plugins

**Far:** `FileList::UpdatePlugin`, `SetPluginMode`, `GetItem`, `PluginGetPanelItem`, `PluginGetSelectedPanelItem`, `PluginBeginSelection`, `PluginSetSelection`, `PluginClearSelection`, `PluginEndSelection` (`filelist.cpp:7460 area, 6649–6812`); plugin item structure in `filelist.hpp` and `PluginA.hpp`. Also inspect `FileList::ReadFileNames` virtual-find-data merge, without invoking a plugin host.

**Rust:** Define an in-memory item provider/fixture implementing the data boundary a future Phase H host can supply: name, attributes, times, size, description, original order, and optional user data/virtual path. A `FileList` can switch to and display that provider without reading disk or requiring a real plugin. The same sort, columns, selection, highlighting, and filter paths must work; selection changes are observable by the provider, and `..` is synthesized only when the panel info calls for it. Keep existing archive/temp scaffold behavior working until Phase I replaces it; do not build native loading, F11 discovery, file transfer, or plugin calls.

**Tests:** A provider with items absent from disk renders and sorts, preserves provider order in unsorted mode, filters/highlights/describes, selects and enumerates items, refreshes while keeping cursor/selection, and handles duplicate names using stable identity. A provider failure leaves a usable panel with a reported error. Assert no disk file is needed for the virtual item.

**Ledger:** Check `FileList::GetItem`, `FileList::UpdatePlugin`, `FileList::SetPluginMode`, and selection-query rows **only if** the Rust provider actually matches their Far behavior and tests cover it. Most `Plugin*`, `OpenFilePlugin`, host transfer and event rows require Phase H/I and stay unchecked; the C9 item-provider tests alone do not close them.

**C9 Linux review (2026-12-09).** `App::set_panel_provider` pushes an owned provider listing into either file panel. `MemoryPanel` and the `PanelProvider` trait live in `src/filelist/provider.rs`. Providers supply stable item keys, metadata, descriptions, and optional virtual paths and user data. Panel selection updates report the marked keys to the provider. Duplicate keys or a failed listing produce a panel error and retain the last complete listing. Parent navigation restores the previous panel and its cursor, marks, and display settings.

The real input and render tests in `src/filelist/provider_tests.rs` cover duplicate names, changed names and order, marks, cursor identity, failures, Far's current-position sentinels, and display of descriptions and highlight marks. Host file jobs exclude provider items. Quick View shows an unavailable preview for virtual content. Compare reads visible rows and sends its completed selection change through the panel model. A startup settings regression initially lost the disk directory when saving with a provider open. The saved setup now uses the underlying panel. Combined C8/C9 tests exercise size and mask rules against virtual metadata, visible-only Compare and selection, and a Ctrl+I filter edit that remains active after returning from a provider to disk.

The `FileList::GetItem` ledger row covers indexed access, both current-position sentinels, and bounds. The native plugin ABI, discovery, callbacks, virtual-find-data merging into disk listings, and transfer of plugin-owned content belong to later phases.

### Task C10: Phase C integration gate

- [x] Confirm B24 is review-approved and B25's no-warning `cargo test --offline` and `cargo build --release --offline` gates completed before Phase C implementation.
- [x] For C1–C9, record Far method/source, failing-before/passing-after test, touched files, and checked existing ledger rows in task reviews. Reconcile the ledger with the generator without discarding prior marks or fabricating rows.
- [x] Run `cargo test --offline` and `cargo build --release --offline`; perform a Linux headless render of a temp directory for Full, Brief, Medium, descriptions, filter and provider items. Keep a release launch smoke check if the terminal is available.
- [x] Inspect `src/` for the old single-mask Ctrl+I form, first-match highlight painter, three-rule shortcut, and duplicate selection paths. Resolve any remaining Phase C owned behavior. Record later-phase rows and B-phase minors as deferred without checking them.
- [x] Keep the C10 integration branch scoped to the file list. The subsequent A–L authorization covers the next phases.

#### C10 review evidence

The archived B24 review approved the options work. B25 recorded 73 passing offline library tests and a warning-free release build. The following C1–C4 regressions were recorded during implementation. Source paths refer to the pinned Far checkout and implementation paths are relative to `src/`. C5–C9 have individual review entries above.

| Task | Source and evidence | Implementation files | Coverage rows added (prefix FileList unless indicated) |
| --- | --- | --- | --- |
| C1 | filelist.cpp:6926,7796,7361. A dot file disappeared with dot-name treatment off. The independent show-hidden and dot-name test passed after fixing listing. Refresh no longer selected both duplicate rows. | actions.rs, config.rs, filelist.rs, platform/fs.rs, state.rs | ShouldHideFilesFromView, FillParentPoint |
| C2 | filelist.cpp:168,725,807,3539–3608. Selected-first reordering and missing description-sort menu failed before the corresponding fixes. A shrinking reload panicked from an index into the old view. | actions.rs, config.rs, draw.rs, filefilterparams.rs, filelist.rs, input.rs, menus.rs, platform/chrono.rs, platform/fs.rs, state.rs | default_sort_layers, SortFileList, SetSortMode, ApplySortMode, ChangeDirectoriesFirst, SetSelectedFirstMode, ChangeSortOrder, ReadSortGroups, SelectSortMode |
| C3 | config.cpp:966–1117 and filelist.cpp:7890–9303. The owners layout lacked Size. Mode switches initially scrolled the current item out of view. Buffer, viewport and titles tests exercise these repairs. | actions.rs, config.rs, draw.rs, filelist.rs, input.rs, state.rs | PrepareStripes, IsColumnDisplayed, GetColumnsCount |
| C4 | filelist.cpp:2635,4114,4649–4687. Shift+plus initially selected one of four rows; Shift+Down marked zero. The bracketed-basename test caught a wildcard false match. | actions.rs, filelist.rs, filemasks.rs, input.rs, keys.rs, state.rs | Select, GetRealSelCount, ClearSelection, SaveSelection, RestoreSelection |

C10 also exercised the three remaining consumers of marked disk paths. Before the change, adding marked files to the temporary panel included a hidden row. The command expansion and ZIP tests now check the same sorted, visible list used by copy and delete.

On 2026-12-09 the combined tree passed 240 offline tests and a warning-free offline release build. Focused library runs covered all ten headers, Brief and Medium stripes, both description modes, marked auxiliary commands, provider items and panel filters. Release PTYs exercised F5/F8, Ctrl+Z, mode 6/7, continued/stopped highlight groups, and Ctrl+I accept/cancel/restart. A separate client linked the release library, rendered two identically named virtual files and identified their marks by provider key.

Regenerating the checklist from pinned Far `9d4608d` produced 6,537 rows identical to the tracked ledger after normalizing marks. There are 111 checked rows, up 56 since B24. The catalog currently scans `old/far`; it omits the plugin trees and its signature heuristic needs review. These counts measure recorded coverage of the core catalog.

The original Ctrl+I mask field, fixed three-rule painter, raw target enumerator and direct Compare selection writes are gone. At the C10 checkpoint the filter dialog and settings UI still used legacy forms. The later E integration migrated those clients. Native plugin flags such as `OPIF_DISABLEFILTER`, recursive job semantics and viewer/editor internals belong to H, F and G. The C10 gate covers the Linux contracts in this plan. The full-roadmap criteria also require reviewing and covering the remaining method rows.

## File lookup, selection counts and panel navigation

The Linux panel searches visible rows in display order. An exact filename takes precedence over an earlier case-insensitive match. A basename query compares the final component. A directory fixture exercises two case-colliding names, a reversed sort, a filtered-out marked file and a filename containing ß. Provider tests verify the selected row's key and copied user data with similar names in separate virtual directories. Named selection queries use the same lookup.

The current-file enumeration mode reports one target on a file and zero on the parent row, including after reading the current entry. Ordinary enumeration reports the marked visible targets and preserves marks outside the filter. Tests exercise both modes on the same panel.

On Home, End, arrow and page input, the panel renders the cursor at the corresponding visible index. The wheel moves the cursor and the top row together by three rows, or one with Alt, and clamps both positions at each end. An empty provider remains at zero through navigation. The new navigation tests compare the rendered row with the model's current position.

Run `cargo test --offline --lib filelist::` for the model and input tests. This checkpoint records `ToBegin`, `ToEnd`, `MoveCursorAndShow`, `Scroll`, `FindFile`, `GetSelCount`, `GetFileCount` and `GetCurrentPos`. The broader `ProcessKey`, `ProcessMouse`, plugin-host interfaces and other outstanding FileList rows still require review.
