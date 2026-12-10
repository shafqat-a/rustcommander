# Phase G Linux viewer and editor

**Linux integration passed on December 10, 2026.** All 616 Rust tests passed in an isolated profile. The offline release build and Linux terminal smoke test passed. The coverage ledger now marks 235 of 6,537 upstream rows complete, up 40 since Phase F.

Phase G covers opening ordinary files from the Linux panels, viewing and editing their contents, switching between the two screens, and recovering positions from the profile. The [source ledger](../../far-coverage.md) tracks individual methods against Far revision `9d4608d`.

| Workflow | Linux behavior | Verification |
| --- | --- | --- |
| Viewer | Text, hex and dump display, wrapping, byte and percentage jumps, text and hex search in both directions, and switching files in panel order. Large files use bounded reads and 64-bit positions. | `tests/g_viewer.rs`, including a sparse file beyond 4 GiB and a match spanning a read boundary |
| Editor | Stream and rectangular selections, clipboard operations, grouped undo and redo, search and interactive replacement. Replacement can skip a match or replace all remaining matches. | `tests/g_editor_editing.rs` |
| File formats | Open files containing NULs and files over 16 MiB. Open and save UTF-8, UTF-16 and supported single-byte code pages. Preserve signatures and mixed line endings. Save As can change the destination, encoding, signature and newline convention. | `tests/g_editor_io.rs` |
| External commands | Ordinary panel files honor the viewer and editor command templates. Alt+F3/F4 reverses the default and Ctrl+Shift+F3/F4 forces the internal screen. | External command and shell quoting regression in `tests/g_viewer.rs` |
| Navigation | F6 carries the current file position and encoding between screens. Editor line endings, byte-order marks and multibyte characters count toward the byte offset. | Position and screen-switch tests in `src/input.rs` |
| Profile | Editor and viewer positions, code pages, and ten numbered bookmarks use the active SQLite profile. Editor bookmarks track row insertions and deletions. History cleanup observes the configured age and minimum count. | `src/configdb/positions.rs` and `src/input.rs` |

## Search and replacement follow-up

F7 in the viewer and editor accepts line-oriented regular expressions. Both support case sensitivity, reverse search and repeat, including slash-delimited patterns with flags. The viewer searches decoded physical lines across read boundaries and reports offsets in the original encoding. Regex search buffers one physical line, so memory use grows with the longest line. Invalid patterns produce a diagnostic.

The editor's Ctrl+F7 dialog can preview each expanded replacement, skip it, or replace all remaining matches in one undo operation. Replacement templates accept numbered groups, Far named groups, and literal dollar signs. Preserve style matches identifiers across camel case, Pascal case, and consistent underscore, dash or dot separators. When one word expands into several, adjacent identifier tokens can supply their case and separator.

The dialog tests in `tests/g_editor_editing.rs` and `tests/g_viewer.rs` cover capture expansion, invalid capture references, zero-width repeats, mixed styles, and UTF-16 byte positions across a read boundary. Exact Far regex dialect parity, configurable word dividers, the editor's Find All result list, and the full viewer match-selection display remain open.

## File associations and new files

The File associations dialog stores independent enabled commands for Enter, Ctrl+PgDn, F3, Alt+F3, F4 and Alt+F4. On an ordinary file panel, enabled associations take precedence over the configured external programs. Ctrl+Shift+F3/F4 opens the internal screen directly. The Linux profile uses the Far `filetypes` and `commands` tables. Existing mask-and-command records migrate as Enter associations. Tests cover all six actions, independently disabled commands, migration, editing and clearing.

Shift+F4 accepts a quoted or unquoted name and a code page for the internal editor. Named files honor the configured external editor, with its working directory set to the target's parent. An empty name opens an untitled internal document. Saving prompts for the destination, encoding and line endings. The document stays open if the save is cancelled or fails.

Windows-1250 and OEM 852 are available in the viewer and editor code-page menus and in Save As. The editor I/O tests round-trip every assigned byte and check the undefined Windows-1250 bytes.

## Dependencies and remaining parity

- Phase H supplies native viewer and editor plugin events and control calls. Phase I supplies archive-plugin extraction and writeback. The internal viewer and editor exclude temporary archive paths from position history.
- External-command replay in the viewer history and external editing of temporary plugin documents remain open.
- Phase J supplies macro dispatch. Phase K owns the complete upstream help and menus.
- The editor keeps the decoded document in memory. Available memory bounds the file size it can edit. Advanced block-shift operations and the full undo memory policy remain open in the source ledger.
- The supported legacy encodings include CP437, CP850, CP852, CP866, Windows-1250, Windows-1251, Windows-1252, ISO-8859-1 and KOI8-R. Additional code pages and the full upstream detection and selection rules remain open.

## Reproducing verification

Use disposable XDG config, cache and data directories. Run `cargo test --offline`, `python3 tools/far_coverage.py --check`, `cargo build --release --offline`, and `python3 tests/terminal_shell.py target/release/rustcommander`. The terminal check opens a panel file in the viewer, switches to the editor, pastes and saves text, then verifies the bytes on disk.
