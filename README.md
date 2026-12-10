# <img src="docs/images/rustcommander.png" width="64" height="64" align="absmiddle" alt=""> RustCommander

A dual-panel file manager in the shape of Far Manager. The panels, menus, viewer, editor, and jobs are one codebase. Every host call goes through `src/platform`, so the same program is meant to run on Windows, Linux, and macOS.

![RustCommander on Linux with survey files in the active panel and an archive directory in the other panel](docs/images/file-panels.png)

`old/` is a checkout of [Far Manager](https://github.com/FarGroup/FarManager) (BSD-3-Clause). It provides the behavior reference, public plugin headers and bundled-plugin sources.

Far compatibility is tracked in the [core function checklist](docs/far-coverage.md) and the [plugin source inventory](docs/far-plugin-coverage.md). Each plugin row identifies a routine and its line in the pinned checkout. Run `python3 -B tools/far_coverage.py --check` to compare core rows with the pinned source. Use `--plugins --check --ctags PATH` for the plugin ledger. Both checks preserve annotations and report the first missing, moved or extra row.

## Run

```bash
cargo run --release
```

The program takes over the terminal. F10 quits and, unless auto-save is off, writes the setup. F1 is the help screen.

Setup is stored in `config.json`:

| Host | Directory |
| --- | --- |
| Windows | `%APPDATA%\rustcommander` |
| macOS | `~/Library/Application Support/rustcommander` |
| Linux and other Unix | `$XDG_CONFIG_HOME/rustcommander` or `~/.config/rustcommander` |

## Bundled Linux plugins

Build into the XDG discovery directory and restart RustCommander to use the native plugins. The helper accepts repeatable `--plugin` options to build individual modules. The C++ plugins use a C++17 compiler and the Far source checkout. Both archive plugins use libarchive. Building ArcLite also requires the libzip development headers and library for ZIP updates.

```sh
python3 tools/build_linux_plugins.py --output "${XDG_DATA_HOME:-$HOME/.local/share}/rustcommander/plugins"
```

F11 lists installed plugin commands. With the temporary panel on the passive side, F5 adds file references. On the temporary panel, F3 and F4 open the referenced file, while F7 and F8 remove entries from the list. The process panel displays local Linux process names and PIDs. F8 asks for confirmation before sending SIGTERM, and checks process identity before delivery.

LuaMacro uses Far's original Lua and MoonScript macro definitions. Put scripts in `$XDG_CONFIG_HOME/rustcommander/Macros/scripts` (default `~/.config/rustcommander/Macros/scripts`). Press F11 and choose Macro Browser to inspect or run them. Ctrl+. starts and stops keyboard recording. Starting with Ctrl+Shift+. bypasses plugin key handlers, and stopping with it opens Macro settings. Enter `macro:load` to reload scripts or `lua: print(6 * 7)` to insert `42` at the command line. See the [Linux macro milestone](docs/superpowers/plans/2026-12-10-phase-j-macros.md) for supported host services.

## OS layer

`src/platform` is the only module that calls the operating system. The panels never see `std::fs`, process spawning, or `#[cfg(windows)]`.

| Module | What the rest of the program asks for |
| --- | --- |
| `fs` | List, copy, rename, links, wipe, trash, volumes, disk space |
| `security` | Attributes. Windows shows RHSA. Unix shows `drwxr-xr-x`. A leading dot is the Unix hidden flag |
| `process` | Shell, inherited commands, process list, terminate |
| `env` | Home, config directory, temp, current directory |
| `path` | Both slash styles, prompt, root, parent |
| `clipboard` | Copy and paste text |
| `console` | Raw mode, keys, mouse. Host events become `Input` before the panels see them |
| `chrono` | Timestamps and the clock |

Rename reports `Moved` or `CrossDevice`. The copy job turns a cross-device result into copy-then-delete. The panels do not look at OS error numbers.

The Windows branches live in that layer (`GetLogicalDrives`, `GetDiskFreeSpaceExW`, `SetFileAttributesW`, `GetShortPathNameW`, `tasklist`). They are not compiled on a Linux host.

## What the screens do

- Two panels. Brief, medium, full, wide, detailed, descriptions, long descriptions, owners, links, and alternative full. Full is the default. `..` stays first.
- Info, tree, and quick view. The info and quick-view panels describe the file on the other side.
- Command line under the panels. The prompt is `path>`. Up and Down move the panel. Command history is Ctrl+E and Ctrl+X.
- Menus: Left, Files, Commands, Options, Right (F9). Dialogs use a single-line box. Panels use a double-line box.
- Viewer (F3) and editor (F4). The editor is line oriented and refuses binary files and files over 16 MB. The viewer switches to hex above 8 MB.
- Find file (Alt+F7), folder history (Alt+F12), command history (Alt+F8), view history (Alt+F11), screen list (F12).
- Copy (F5), rename/move (F6), mkdir (F7), delete (F8), wipe (Alt+Del). Overwrite can be once, always, or skip. Delete can use a trash folder when that option is on.
- Apply command (Ctrl+G) with `!!`, `!.!`, `!@`, `!^`, and `!`.
- File masks, including `<exec>`, `<arc>`, and `<dir>`.
- Descriptions in `descript.ion`. Folder compare marks files that differ by name, directory flag, size, or write time.
- Associations, folder shortcuts 0–9, user menu (F2), highlighting, and the color schemes default, black, midnight, and white.
- F11 uses native plugin commands when the matching Linux modules are installed. HelloWorld, temporary panels and process lists have built-in fallbacks.
- Enter opens supported archives through installed ArcLite or MultiArc modules. They browse ZIP, 7z and TAR-family archives, including supported archives inside other archives. ArcLite saves edits and adds files to writable ZIP archives. It prompts for a password when opening an encrypted ZIP member. The built-in ZIP and TAR handlers remain available as fallbacks. Shift+F1, Shift+F2 and Shift+F3 open the archive commands.
- F1 reads the bundled Far help in the configured help language. Tab selects a link, Enter follows it, Backspace returns and F7 searches topics. F5 zooms the help window and Shift+F2 lists installed plugin help.

## Keys that differ from a raw terminal

Ctrl+C cancels a copy, move, delete, or find. It does not quit.

An empty command line and Backspace stays in the folder. Ctrl+PgUp goes to the parent.

The program asks the terminal to disambiguate Ctrl+M from Enter and Ctrl+H from Backspace. Ctrl+M restores the selection. Ctrl+H toggles hidden files. If a terminal refuses that mode, those two keys stay Enter and Backspace, and the Files menu still has both commands.

Alt+F9 requests maximize or restore on terminals that implement xterm window operations. Ctrl+Left and Ctrl+Right change the split. Ctrl+Up and Ctrl+Down change the gap above the command line.

## Tests

```bash
cargo test
```

The tests cover masks, sort order, paths, short 8.3 names, a zip round trip, a directory listing, and a headless panel render that must show the file name and the Help key.
