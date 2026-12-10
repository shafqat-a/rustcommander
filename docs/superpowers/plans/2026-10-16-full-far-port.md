# Full Far Manager port, Linux first

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the simplified Rust shell with a function-by-function port of Far Manager, using `old/` as the specification, and ship a working Linux program at the end of every phase.

**Architecture:** Keep one application codebase. `src/platform` is the only place that talks to Linux. Every other module mirrors one Far translation unit (`old/far/<name>.hpp` + `old/far/<name>.cpp`). A Far function is done only when a Rust function with the same job has a test taken from that function's behavior. The current `src/` tree is a scaffold. Where it disagrees with `old/`, Far wins and the scaffold is rewritten.

**Tech Stack:** Rust edition 2021, crate `rustcommander`, ratatui 0.29 and crossterm 0.28 for the console only, serde for the parts Far stores as config, the same zip 9 / tar / flate2 crates until the archive plugins exist. Linux only. No new Windows or macOS code in this plan.

## Global Constraints

- `old/` is read-only. Do not edit it, do not gitignore it, and do not compile it.
- Do not paste Far source into Rust files. Read the function, write the behavior in Rust, and record `old/far/<file>.cpp` plus the function name in the coverage ledger.
- Far is BSD-3-Clause. Keep that notice in `README.md` because this program is derived from its behavior and module split. The Rust text stays original.
- No `#[cfg(windows)]`, `#[cfg(target_os = "macos")]`, `std::fs`, `std::process`, or `std::env` outside `src/platform`.
- Host key and mouse events become `crate::keys::Input` inside `platform::console` before any panel sees them.
- A menu item that opens a note saying the command is unavailable is not an implementation of that command.
- Windows-only operations still get a Rust function so callers match Far. On Linux the function returns the failure Far would see when the OS cannot do it (for example EncryptFile, virtual disk detach, DOS device query). The body documents the Far function it stands in for. It is not a silent success.
- Do not start the next phase until the current phase's coverage rows are checked and `cargo test` is green.
- Do not commit unless the user asks.

## Scale

`old/far` has 158 `.cpp` files and about 4.6 MB of first-party code, plus `old/plugins` (arclite, multiarc, ftp, luamacro, tmppanel, proclist, and the small editor plugins). `filelist.cpp` alone is 9,303 lines and about 172 methods. This is a sequence of plans, not one coding session. The simplified app already in `src/` covers the screen shape and a thin version of copy, view, edit, and zip. It is not this plan.

## The rule for every Far function

Use this procedure for every row in the coverage ledger. Later phases do not invent a different procedure.

1. Read the declaration in the matching `old/far/*.hpp` and the body in the `.cpp`. Write down the inputs, the outputs, and the edge cases in the test name. Do not copy the C++ into the repo.
2. Add a failing Rust test whose name is the Far function (`filelist::process_key_insert_selects_and_moves_down`).
3. Run that test and confirm it fails.
4. Implement the Rust function until the test passes. Match Far's result, including sort order, the `..` entry, overwrite prompts, and which key does what.
5. Check the ledger row. Run `cargo test`.

A function that only exists to call Win32, and has no Linux behavior beyond "fail", still gets the test that it fails on Linux.

## Coverage ledger

Create `docs/far-coverage.md`. One unchecked box per Far function that has a body in `old/far` or `old/plugins`. Group by source file. A phase is done when every box for its files is checked, or marked `linux-fail` with the Far function name and the reason a Linux process cannot perform it.

Generator: `tools/far_coverage.py`. It scans `old/far/*.hpp` and `old/far/*.cpp` (skip `thirdparty/`). It records lines that define a method (`Name::Name` or a free function with a body). It does not record comments. Re-run it at the start of each phase and keep existing check marks.

## Phase order

Each phase leaves `cargo run --release` usable on Linux.

| Phase | Far source | Replaces the scaffold's |
| --- | --- | --- |
| A | Inventory, `platform.*`, `filemasks`, `pathmix`, `strmix`, `keyboard`, `interf`, `palette` | OS layer and pure helpers |
| B | `config`, `configdb`, `sqlitedb`, `options`, `farlang.templ.m4` | JSON config and the English-only note |
| C | `panel`, `filelist`, `filefilter`, `filefilterparams`, `dizlist`, `hilight`, `mix`, `namelist`, `scantree` | Thin file panel |
| D | `filepanels`, `treelist`, `foldtree`, `infolist`, `qview`, `cmdline`, `keybar`, `menubar`, `hmenu`, `vmenu` | Screen shell |
| E | `dialog`, `dlgedit`, `FarDlgBuilder`, `stddlg`, `setattr`, `mkdir`, `flink` | Checkbox forms |
| F | `copy`, `copy_progress`, `delete`, `dirinfo`, `findfile`, `execute`, `history`, `usermenu`, `filetype` | One-file jobs |
| G | `viewer`, `fileview`, `editor`, `fileedit`, `edit`, `codepage`, `encoding`, `filestr`, `poscache` | Small viewer and editor |
| H | `plugins`, `plclass`, `plugapi`, `PluginA` | Three hard-coded F11 items |
| I | `old/plugins/tmppanel`, `proclist`, `arclite`, `multiarc` | Built-in zip/tar only |
| J | `macro`, `macroapi`, `old/plugins/luamacro` | No macros |
| K | `help`, language `.hlf.m4` and `.lng` files, remaining `config.cpp` dialogs | Short help topics |
| L | `grabber`, `fastfind`, `hotplug`, `elevation`, `console` video, `taskbar`, bookmarks | Leftover commands |

Windows and macOS backends are not a phase here. They start only after the Linux function list is complete.

## Phase A — foundation that later functions call

### Task A1: Coverage ledger

**Files:**
- Create: `tools/far_coverage.py`
- Create: `docs/far-coverage.md`
- Test: run the script and diff the header names below

**Interfaces:**
- Consumes: `old/far/*.hpp`, `old/far/*.cpp`
- Produces: `docs/far-coverage.md` with a section per file and a box per function

- [ ] **Step 1:** Write `tools/far_coverage.py` that prints a markdown box for each function definition under `old/far`, skipping `thirdparty`. A definition is a line matching a C++ function head that ends with `{` on this line or the next, and is not inside a comment.
- [ ] **Step 2:** Run `python3 tools/far_coverage.py > /tmp/far-coverage.md`.
- [ ] **Step 3:** Confirm the output contains these rows, because later tasks depend on them: `os::fs::get_find_data`, `os::fs::copy_file`, `os::fs::move_file`, `os::fs::delete_file`, `os::fs::GetShortPathName`, `os::fs::get_disk_size`, `FileList::ProcessKey`, `FileList::GetSelName`, `Panel::ProcessKey`, `Dialog::ProcessKey`.
- [ ] **Step 4:** Copy the output to `docs/far-coverage.md`.

### Task A2: Linux `os::fs` surface

**Files:**
- Modify: `src/platform/fs.rs`
- Test: `src/platform/fs.rs` module `tests`

**Interfaces:**
- Consumes: `old/far/platform.fs.hpp` from `find_data` through `get_allocation_size`
- Produces: these Rust functions, all on Linux, all free of `cfg(windows)`:

```rust
pub struct FindData { /* FileName, alternate, four times, size, allocation, attributes, reparse */ }
pub fn get_find_data(path: &Path, scan_symlink: bool) -> io::Result<FindData>;
pub fn exists(path: &Path) -> bool;
pub fn is_file(path: &Path) -> bool;
pub fn is_directory(path: &Path) -> bool;
pub fn is_not_empty_directory(path: &Path) -> io::Result<bool>;
pub fn copy_file(src: &Path, dst: &Path) -> io::Result<u64>;
pub fn move_file(src: &Path, dst: &Path) -> io::Result<RenameOutcome>;
pub fn delete_file(path: &Path) -> io::Result<()>;
pub fn create_directory(path: &Path) -> io::Result<()>;
pub fn remove_directory(path: &Path) -> io::Result<()>;
pub fn get_file_attributes(path: &Path) -> io::Result<Attributes>;
pub fn set_file_attributes(path: &Path, attr: &Attributes) -> io::Result<()>;
pub fn get_short_path_name(path: &Path) -> String;
pub fn get_long_path_name(path: &Path) -> io::Result<PathBuf>;
pub fn get_disk_size(path: &Path) -> io::Result<DiskSize>; // user_total, total_free, user_free
pub fn get_current_directory() -> PathBuf;
pub fn set_current_directory(path: &Path) -> io::Result<()>;
pub fn create_hard_link(link: &Path, existing: &Path) -> io::Result<()>;
pub fn create_symbolic_link(link: &Path, target: &Path, target_is_dir: bool) -> io::Result<()>;
pub fn move_to_recycle_bin(path: &Path) -> io::Result<()>;
pub fn enum_files(dir: &Path) -> io::Result<Vec<FindData>>;
pub fn enum_streams(path: &Path) -> io::Result<Vec<String>>; // Linux: empty, not an error, unless the path is missing
pub fn set_file_encryption(path: &Path, encrypt: bool) -> io::Result<()>; // Linux: error, file unchanged
```

Far's `copy_file` progress callback and copy flags stay in the signature as an enum (`FailIfExists`, `AllowOverwrite`) so Phase F can pass them. The Linux body uses `sendfile` or read/write in this platform module.

- [ ] **Step 1:** Add tests in `src/platform/fs.rs` that create a temp directory and assert: `..` is not returned by `enum_files`; a symlink is not followed when `scan_symlink` is false; `move_file` across devices returns `RenameOutcome::CrossDevice`; `enum_streams` on a normal file is empty; `set_file_encryption(true)` returns an error and the bytes stay the same; `get_short_path_name` of `longname.txt` fits 8.3.
- [ ] **Step 2:** Run `cargo test --lib platform::fs` and confirm the new tests fail.
- [ ] **Step 3:** Implement the functions. Read `old/far/platform.fs.cpp` for the semantics of each one. Keep every Linux syscall inside this file.
- [ ] **Step 4:** Run `cargo test --lib platform::fs`. Expected: pass.
- [ ] **Step 5:** Check the matching rows in `docs/far-coverage.md`.

### Task A3: File masks match `filemasks.cpp`

**Files:**
- Modify: `src/filemasks.rs`
- Test: `src/filemasks.rs` module `tests`

**Interfaces:**
- Consumes: `old/far/filemasks.hpp` `FileMasks::Set` and `FileMasks::Compare`
- Produces: `FileMasks::set(&mut self, text: &str) -> bool` and `FileMasks::compare(&self, name: &str) -> bool`

Behavior to lock with tests, taken from Far's mask language:

- `*.*` matches every name, including `Makefile`.
- `*` matches every name. `*.` matches names with no extension.
- Lists split on `,`, `;`, and space.
- `|` starts an exclude. `*|*.bak` matches `a.txt` and rejects `a.bak`.
- `<exec>`, `<arc>`, and `<dir>` are the built-in groups.
- A mask that is only whitespace is rejected by `set` and `compare` is false.
- Case follows `platform::fs::names_case_sensitive()` (true on Linux).

- [ ] **Step 1:** Add those cases as failing tests.
- [ ] **Step 2:** Run `cargo test --lib filemasks`. Expected: at least one new test fails.
- [ ] **Step 3:** Change `src/filemasks.rs` until it matches. Read `old/far/filemasks.cpp`. Do not copy it.
- [ ] **Step 4:** Run `cargo test --lib filemasks`. Expected: pass.

### Task A4: Paths match `pathmix.cpp`

**Files:**
- Modify: `src/platform/path.rs`
- Test: `src/platform/path.rs` module `tests`

**Interfaces:**
- Produces: `parse_user`, `root_of`, `parent`, `is_root`, `append_with_slash`, `point_to_name`, `cut_to_name`

Linux cases:

- `parse_user(base, "a/b")` and `parse_user(base, "a\\b")` both join under `base`.
- `..` from `/` stays `/`.
- A trailing slash marks "into this directory" for the copy dialog in Phase F. `ends_with_separator` is true for both `/` and `\`.
- `point_to_name("/a/b/c.txt")` is `c.txt`.

- [ ] **Step 1:** Add the four tests.
- [ ] **Step 2:** Run `cargo test --lib platform::path` and confirm failures.
- [ ] **Step 3:** Implement from `old/far/pathmix.cpp`.
- [ ] **Step 4:** Run the same test. Expected: pass.

### Task A5: Keys match `keyboard.cpp` names

**Files:**
- Modify: `src/keys.rs`, `src/platform/console.rs`
- Test: `src/keys.rs`

**Interfaces:**
- Produces: `fn far_name(key: &Key) -> &'static str` such as `"Ctrl+M"`, `"Alt+F12"`, `"Shift+F1"`.

- [ ] **Step 1:** Test that Ctrl+M, Ctrl+H, and Ctrl+I stay those chords when the terminal disambiguates them, and that a plain Enter is `"Enter"`.
- [ ] **Step 2:** Run `cargo test --lib keys`. Expected: fail if `far_name` is missing.
- [ ] **Step 3:** Map crossterm events in `platform::console` only. The rest of the program sees `Key`.
- [ ] **Step 4:** Tests pass.

Phase A stops here. Do not start panels until A1–A5 are green.

## Phase B — options are real dialogs

Approved 2026-10-17. The task list is `docs/superpowers/plans/2026-10-17-phase-b-options.md` (tasks B1–B25). That file replaces this paragraph. Do not start Phase B until asked to execute it. After B25, write the Phase C plan and stop.

Scope that file locks in: every Options-menu command from `SystemSettings` through `Options::Save`, the English column of `farlang.templ.m4`, and SQLite tables `general_config`, `table_keys`, `table_values`, `colors`, `filetypes`, `commands`, and `history`. JSON is a one-time import of `config.json`. `TREEFILE_PROJECT` stays out. Highlight uses the hierarchical store (`Highlight/GroupN`, `Highlight/LastGroupN`, `SortGroups/UpperGroupN`, `SortGroups/LowerGroupN`). A one-line note is not an implementation. `opt.plugins` may stay a note until Phase H.

## Phase C — `FileList` method by method

`old/far/filelist.hpp` class `FileList` is the spec. Port in this order, each with tests:

1. `ReadFileList` / insert of `..` / hidden attribute vs dotfile on Linux
2. Sort modes from the Left menu, including unsort, group sort, selected-on-top, directories first, reverse
3. Column modes 0 through 9, column-major brief and medium
4. Selection: Insert, `+`, `-`, `*`, restore, numeric `Ctrl+M`
5. `GetSelName` / `GetSelPosition` used by copy and delete
6. Descriptions via `DizList` (`descript.ion`, both the one-line and the long form)
7. Highlight via `FileFilterParams` masks, not a three-row default list
8. Filter `Ctrl+I` as the Far filter dialog, including size and date
9. Plugin panel items, even before plugins load: a `FileList` can show items it did not read from disk

The scaffold's `src/filelist.rs` is rewritten to these methods. Do not wrap the old struct in a compatibility layer once the Far methods exist.

## Phase D — the screen is `FilePanels`

`old/far/filepanels.cpp` owns Left and Right, the command line, and the key bar. Port `ProcessKey` by reading its switch, one key at a time, and adding a test or a headless render check per key. In particular:

- Up and Down move the panel when the command line is not in selection mode. Command history is Ctrl+E and Ctrl+X.
- Enter on an empty command line enters a directory, runs an association, or inserts the name. Enter on a non-empty command line runs it on the user screen.
- Ctrl+PgUp goes to the parent. Backspace edits the command line and does not leave the directory.
- Alt+F12 is folder history. F12 is the screen list.
- Ctrl+Left and Ctrl+Right change the split. The passive panel is what Info and Quick view describe.

`TreeList`, `InfoList`, and `QuickView` are their own classes (`treelist.cpp`, `infolist.cpp`, `qview.cpp`), not branches inside the file painter.

## Phase E — dialogs

`old/far/dialog.cpp` `Dialog::ProcessKey` and `ProcessMouse` are the spec for every dialog, including the ones Phase B stores. `DialogBuilder` (`FarDlgBuilder.cpp`) is how options dialogs are built, so Phase B's dialogs should be rebuilt on it once this phase exists. Attribute, link, and mkdir dialogs call `setattr.cpp`, `flink.cpp`, and `mkdir.cpp` rather than a hand-written form in `actions.rs`.

## Phase F — file operations

The [Linux integration record](2026-12-10-phase-f-file-operations.md) lists the tested workflows and remaining source-parity and plugin dependencies.

Port `copy.cpp`, `delete.cpp`, `findfile.cpp`, `dirinfo.cpp`, and `execute.cpp` as the real jobs.

Copy destination rules from `Copy::ShellCopy`: one file onto an existing directory copies into it; a trailing separator copies into it; several files copy into the destination directory; a cross-device move is copy plus delete. Overwrite has Ask, All, Skip, Skip all, and Cancel, including the append and rename choices Far's dialog shows.

Delete and wipe follow `Delete::ShellDelete`, including the recycle path already in `platform::fs::move_to_recycle_bin`.

Find file walks with `ScanTree` and honors the archive flag by asking the archive plugin once Phase I exists. Until then the flag is stored and the walker still searches the directory.

The Linux Alt+F7 dialog retains the last accepted mask, text, case, archive and negative-search choices for the running process. Files-first depth-first traversal handles all seven search areas, stops symlink cycles using active ancestors, and advances one entry or content block per job step. UTF-8 matching spans block boundaries. Search scope, folder matching and symlink traversal use Far's `System` profile values. The result screen supports stopping a search, opening a hit in the viewer, and locating it on a file panel. `tests/f_find_files.rs` exercises these paths. The complete upstream searcher also has filter actions, additional code pages, hex and whole-word modes, and plugin streams. Those methods remain open in the ledger.

Apply command expands `!!`, `!.!`, `!@`, `!^`, and `!` the way `execute.cpp` does, then suspends the TUI.

## Phase G — viewer and editor

[Linux integration milestone and remaining source parity](2026-12-10-phase-g-viewer-editor.md)

`viewer.cpp` and `editor.cpp` are 4k–7k lines. Port by class method, not by rewriting the scaffold's 200-line versions in place.

Viewer: code pages from `encoding.cpp`, hex and text, search, goto, wrap, dump, and file switching with `+` and `-`. Files larger than the text limit stay seekable. They are not refused.

Editor: undo, vertical and stream blocks, search and replace, code pages, bookmarks (`poscache.cpp`), and save-as. The 16 MB refusal and the binary refusal go away. A NUL file opens as the viewer would, or as hex, according to Far's `FileEditor` open path.

## Phase H — plugin host

[Linux host implementation, tested exports and remaining parity](2026-12-10-phase-h-plugin-host.md)

`old/far/plugapi.cpp`, `plugins.cpp`, and `plclass.cpp` define the panel, viewer, editor, and dialog plugin calls. On Linux the native module is a `cdylib` loaded with `libloading`, using a C ABI that matches Far's exported names (`GetGlobalInfoW`, `SetStartupInfoW`, `OpenW`, `GetFindDataW`, `ProcessPanelInputW`, and the rest of `PluginA.hpp`). Document each exported function in the ledger as it is implemented. The F11 menu lists plugins from this host. Delete the hard-coded hello, temp, and process entries when their real plugins load.

## Phase I — bundled plugins

[Linux modules, archive search and remaining parity](2026-12-10-phase-i-bundled-plugins.md)

Port these trees function by function, Linux first, in this order:

- `old/plugins/helloworld`
- `old/plugins/tmppanel` (delete removes the panel item, not the file)
- `old/plugins/proclist` (F8 ends a process after confirm)
- `old/plugins/arclite` and `old/plugins/multiarc` for the formats their Linux builds support

The built-in zip/tar code in `src/archive.rs` stays only until arclite or multiarc opens that extension. Then Enter on an archive is a plugin panel.

## Phase J — macros

[Linux LuaMacro integration, supported bindings and remaining parity](2026-12-10-phase-j-macros.md)

`old/far/macro.cpp` and `old/plugins/luamacro`. This phase starts only after Phase H can load a plugin. The Lua macro plugin is the Far one, ported, not a new macro language.

## Phase K — help and the rest of the menus

[Linux help, menu dispatch and remaining parity](2026-12-10-phase-k-l-linux.md)

`help.cpp` reads `FarEng.hlf`. Ship that English help, then the other `.hlf` files. Every `HItem` in `config.cpp`'s menu tables must call the Far function that item calls. Audit by reading the menu builder and checking the ledger. Any item that still opens a one-line note is an open row.

## Phase L — remaining windows

[Console windows, shortcuts and verification](2026-12-10-phase-k-l-linux.md)

`grabber.cpp`, `fastfind.cpp`, `hotplug.cpp`, screen switching, panel bookmarks, and the console video commands. `elevation.cpp` is `linux-fail`: Linux has no UAC elevate-this-file. The function exists and returns the error.

## What this plan does not do

- It does not copy `old/` into `src/`.
- It does not implement the Windows or macOS platform backends. Those files stay absent until a later plan. Callers still use the Linux `platform` API, which already has the Far-shaped function names.
- It does not treat the current 11 tests as coverage of Far. Those tests stay, and they are extended when a Far function proves them wrong.

## How to know the Linux copy is full

All of these are true:

- Every row in `docs/far-coverage.md` and `docs/far-plugin-coverage.md` is checked or marked `linux-fail`.
- `cargo test` is green.
- `cargo run --release` on Linux opens the current directory and the home directory, and the F9 menus run the Far commands rather than a note.
- A headless render of a temp directory shows the Full-mode header, `..` first, and the key bar labels from `keybar.cpp`.

## Execution

The Linux integration work has reached Phase L. The phase records above describe the verified workflows and their remaining source-parity gaps. Subsequent Linux work includes native ZIP extraction and updates, macro recording and browsing, viewer and editor regex search, native panel and dialog callbacks, and installed plugin help. The core and plugin function checklists remain the acceptance criteria for full parity.

On December 11, 2026, all 659 workspace tests passed offline. All six Linux plugins built into an isolated profile. The release binary passed the terminal workflow tests and the xterm maximize/restore check. The ledgers contained 277 checked core functions and 44 checked plugin routines. Physical removal of a test drive remains unverified.
