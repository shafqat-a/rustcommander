# Phase I — Bundled Linux plugins

The Linux integration milestone covers five native modules discovered by the Phase H host. Each builds into its own directory under the selected plugin root. The build uses the upstream Far headers and a Linux compatibility header. Archive modules link to the system libarchive.so.13. ArcLite also requires the libzip development headers and library. LuaMacro has a separate Phase J milestone.

| Module | Linux behavior |
| --- | --- |
| HelloWorld | Builds the upstream example and displays its translated greeting through F11. |
| Temporary Panel | F5 adds filesystem references to the passive plugin panel. Reopening the common panel retains the references during the session. F4 edits the referenced file. F7 and F8 can remove a reference while preserving the file. |
| Process List | F11 opens a live process listing from procfs. F8 prompts before sending SIGTERM to the selected process. |
| ArcLite | Recognizes ZIP and 7z signatures, including ZIP files with a different extension. Lists nested directories and materializes files for viewing. F4 saves edited members back into writable ZIP files. F5 from a disk panel adds files and directory trees to the active directory in the passive ZIP panel. |
| MultiArc | Reads TAR, including gzip, bzip2 and compress variants supported by the parser. Integration fixtures exercise plain TAR and gzip-compressed TAR. |

Pressing Enter on a file calls native AnalyseW handlers. When multiple plugins claim a file, the host can offer a choice. It releases declined or cancelled analysis handles with CloseAnalyseW and passes the chosen handle to OpenW. The built-in archive path still handles supported files when native plugins decline. Alt+F7 with archive search enabled can find native archive entries by name or contents, open the result in the viewer and locate it inside its archive panel.

F5 extracts marked files and directories from either native archive panel to the passive filesystem panel or a typed destination. With no marks it uses the current entry. A separate archive handle walks the selection and stages regular files in a private directory. The standard copy job then handles directory creation, overwrite, skip, rename and cancellation. Escape can stop the job between archive members or during a staged file copy. A single synchronous plugin read runs to completion before the next key is handled. Temporary space must accommodate the uncompressed selection.

ArcLite rebuilds ZIP files in a private sibling directory, verifies the result, flushes it and atomically replaces the original. It preserves unchanged members, archive comments, file permissions and ownership. If the archive changes externally, the update stops and the user can reopen it. Updates to encrypted ZIPs, ZIPs containing special entries, hard-linked archives and 7z archives return an explanatory error. A failed editor upload keeps the buffer available for retry or Save As.

Enter on an archive member mounts a supported nested archive for reading. Its backing file stays in private storage until the panel and readers close. Returning to the parent restores the selected member. F3, F4 and F5 reads of encrypted ZIP members prompt in a masked field and use the password only for that read. Archive searches skip encrypted contents without prompting.

## Verification

Run the focused checks from the repository root.

```sh
cargo test --offline --test i_bundled_plugins --test i_archive_plugins --test h_native_panel --test f_find_files
cargo build --release --offline
python3 tests/terminal_shell.py target/release/rustcommander
python3 tools/far_coverage.py --check
```

The bundled-plugin test builds and loads the modules in a disposable profile. It checks reference editing and removal and exercises both cancellation and confirmation of process termination against its own child process. The archive tests verify analysis-handle ownership, nested member access, native archive search and fallback. The F5 test checks marked files, nested and empty directories, overwrite confirmation, cancellation, parent traversal and refusal to write through a replaced destination directory. The ZIP update test covers editor writeback, recursive add, overwrite confirmation, nested read-only browsing and stale-archive rejection. A pseudo-terminal test separately checks cancellation, incorrect and correct passwords and checks that the terminal output omits typed answers. The terminal shell test exercises the HelloWorld greeting through the real terminal. The inventory check validates source accounting independently of these integration tests.

## Remaining dependencies

- Encrypted ZIP updates, writes to nested archives and other archive formats, self-extracting archives and full metadata and codec parity remain open. Matching upstream behavior across additional formats requires the ArcLite engine and MultiArc format modules or equivalent Linux implementations.
- Temporary Panel and Process List cover the workflows above. Full upstream options, panel modes and process inspection remain open. Additional bundled plugins require their own Linux ports and the host services they use.
- The coverage ledger tracks individual source functions. Passing a module's Linux integration test establishes only the paths the test exercises.
