# Phase F Linux file operations

**Linux integration passed on December 10, 2026.** All 582 Rust tests passed in an isolated profile. The offline release build finished without warnings and the release binary passed the terminal handoff, batch-execution and interruption checks. The source inventory matched all 6,537 core rows. This milestone added 26 verified rows, bringing the total to 195.

The Linux milestone covers the file-manager workflows below. The full port has a separate per-function acceptance rule in the [roadmap](2026-10-16-full-far-port.md#coverage-ledger). The reference is Far revision `9d4608d`.

| Workflow | Linux behavior | Verification |
| --- | --- | --- |
| Copy and move | F5 and F6 target an existing directory, a new directory named with a trailing slash, or an explicit filename. Multiple selected sources need a directory. F5 accepts multiple destinations. Copy-area filters apply to recursive transfers. Overwrite, overwrite all, skip, skip all, cancel, rename and append resolve conflicts. Cross-device moves copy before removing the source. | `tests/f_transfer_conflicts.rs`, `src/jobs/move_tests.rs`, file-list selection tests |
| Transfer progress | Regular-file copying and appending yield between blocks. Cancellation discards the unpublished output for the active file and preserves unfinished selections. | Transfer conflict and selection tests |
| Delete, recycle and wipe | Recursive deletion processes children before the containing directory. The job can pause for nonempty folders, read-only files, shared hard links and errors. A failed recycle requires a separate choice before permanent deletion. Wipe updates progress between writes. | `tests/f_delete.rs` |
| Folder information | The directory-size job reports file and directory counts, logical bytes and allocated space. The scan accounts for shared inodes. | Folder information tests in `tests/f_delete.rs` and Quick View tests in `tests/d3_panels.rs` |
| Find file | Alt+F7 uses incremental files-first traversal. Search area, filename masks, text and negated text, directory inclusion, symlink traversal and cancellation work through the results screen. Content search carries matches across read boundaries. | `tests/f_find_files.rs` |
| Apply command | Ctrl+G recalls its last accepted template. It substitutes names in active or passive panel context, runs one command per selected file, and clears each completed selection. Temporary selection lists survive process execution and are released afterward. | File-list selection tests and `tests/terminal_shell.py` |
| Execution, associations and user menus | An executable selected on a Linux panel launches by its literal path. Matching associations honor chained IF EXIST and IF DEFINED conditions and present a choice when several qualify. Nested F2 menus support function keys, navigation, editing and confirmed deletion. Multiline menu commands execute independently. | File-list selection tests and `tests/e1_user_menu.rs` |
| History maintenance | Profile cleanup on normal exit applies the configured age and minimum count to command, folder, view and individual dialog histories in SQLite. Locked entries survive cleanup. | `compact_history_on_quit_preserves_locked_recent_and_minimum_entries_per_dialog` |

## Dependencies and remaining parity

- Phase H supplies native plugin panel callbacks, plugin-directory lists and plugin-provided file operations. Phase I added Alt+F7 search through installed archive analyzers, member preview and location on a native panel. Find retains the archive choice for the next search.
- Phase G owns the full viewer/editor opened from search results and the external viewer/editor modes. Phase J owns macro execution and macro-controlled suppression of history.
- Transfer parity still includes speed and time estimates, read-only and newer-file conflict modes, and the behavior of other hard links to an overwritten destination. Regular-file overwrite and append publish a staged replacement at the chosen name. Other names pointing to the old inode retain their previous data.
- Find parity still includes hex and whole-word modes, additional code pages, and plugin streams. Dialog search history, complete association editing, and the wider set of Far command-template macros remain tracked by the source ledger.
- The source-parity ledger still covers branches beyond this Linux integration gate, including the full upstream copy and find dialogs, progress presentation, conditional execution and history menus. Windows shell associations, console detachment, NTFS streams and Windows security descriptors require platform-specific handling.
- The [core ledger](../../far-coverage.md) includes names recovered by a signature heuristic, including call expressions such as `std::ranges::find_if` under `execute.cpp`. Each check requires review against the actual definition.

## Reproducing verification

Use fresh XDG config, cache and data directories. Run `python3 tools/far_coverage.py --check`, `cargo test --offline`, `cargo build --release --offline`, and `python3 tests/terminal_shell.py target/release/rustcommander`. The terminal test applies an exiting command to two files and verifies both results before returning to the panels. It also interrupts a foreground process with Ctrl+C and checks that the file manager resumes.
