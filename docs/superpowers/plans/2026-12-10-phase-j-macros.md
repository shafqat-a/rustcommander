# Phase J — Linux LuaMacro integration

The Linux host loads the native LuaMacro plugin by Far's original GUID. The bundle runs the pinned scripts from `old/plugins/luamacro`, including its registration, area and key matching, scheduling, coroutine playback, standard macro API and MoonScript compiler. It builds Lua 5.1, LPeg and the Far bit64 library into the module. The Linux adapter supplies the Far callbacks used by these paths. The host and module use native wide Far API structures for macro requests and results.

## Installation and use

Build from the repository root after initializing the Far submodule. Cargo, a C compiler, a C++17 compiler and the `patch` utility are required.

```sh
python3 tools/build_linux_plugins.py --plugin luamacro \
  --output "${XDG_DATA_HOME:-$HOME/.local/share}/rustcommander/plugins"
```

Start RustCommander and place a Lua or MoonScript file anywhere beneath `$XDG_CONFIG_HOME/rustcommander/Macros/scripts`. The default profile uses `~/.config`. Upstream also reads keyboard-recorded definitions from `Macros/internal`. Use `macro:load` after changing a script. For example, this binding opens the selected file and moves to its end of line.

```lua
Macro {
  area = "Shell";
  key = "CtrlG";
  flags = "EmptyCommandLine NoFolders";
  action = function() Keys("F4 End") end;
}
```

F11 → **Macro Browser** lists the loaded scripts. Enter runs an active macro. F3 shows its description, binding, flags and source path. F4 opens the source at the macro definition. The `macro:browser` command opens the same browser. Terminal support for the Ctrl+. key combination is required for keyboard recording.

Start recording in the current area with either Ctrl+. or Ctrl+Shift+. on a terminal that reports the modifier keys. Starting with Shift bypasses editor and panel plugin key handlers during recording and playback. Stop with either chord, press the desired binding and confirm with Enter. Stopping with Shift opens Macro settings, where you can edit the Lua sequence, description and execution flags. A second confirmation protects an existing binding. An empty recording deletes a keyboard-recorded binding after confirmation. Use `macro:save` or Save setup to persist recordings when automatic saving is off.

The Linux build applies two narrow patches to copies of the upstream scripts. `utils.lua` uses Linux path separators and atomic replacement for recorded files in `Macros/internal`. `mbrowser.lua` displays help and details synchronously using the Linux menu host.

## Verified workflows

- Startup executes a `RunAfterFARStart` action. Far's `mf.msave` and `mf.mload` serialize and read a Lua table through the Linux settings store.
- Upstream matches a Shell binding by area, key, command-line and file flags, and a Lua condition that checks the panel filename. When the command line contains text, the normal Ctrl+G Apply command dialog opens.
- A coroutine opens the editor, prints a computed Unicode string, saves the file and returns to the panels. The Editor version of the same key reads the current filename. Each yielded key passes through the application's ordinary input dispatch.
- A Common-area MoonScript macro and `lua: print(12*4)` insert text at the command line. The terminal check sends a real Ctrl+T and observes the computed macro text in the live manager.

```sh
cargo test --offline --locked --test j_macros
cargo build --release --offline --locked
python3 tests/terminal_shell.py target/release/rustcommander
```

`Plugin.Call` from a macro coroutine and `Plugin.SyncCall` both dispatch to a loaded module’s `OpenW(OPEN_FROMMACRO)`. An isolated native fixture exercises unknown IDs, declined calls, a successful sentinel and multiple return values containing Unicode text, booleans, nil, a double, a 64-bit integer and binary data. Both calls release the fixture’s result exactly once after copying it.

The terminal check also opens the browser from F11, reads a script’s details, executes it, and opens its source through the command-line browser. A physical Ctrl+. sequence records F1, assigns it to Ctrl+B and reopens help by replaying the binding. The terminal check also stops a recording with Ctrl+Shift+., confirms its settings and replays it. The integration test verifies saved recordings, reassignment cancellation, deletion and bypassing an editor plugin that consumes the recorded key.

Lua macros can call Far.DisableHistory(mask) and restore the previous mask returned by the call. The four bits control command (1), folder (2), viewed-file (4) and dialog (8) history. The integration test opens the viewer, creates a directory and changes folders under different masks, then verifies that command history resumes after the macro restores its mask.

## Remaining source parity

Advanced key assignment and editing existing bindings, browser modal editing and file location, regex key matching, full duplicate-match chooser behavior, script-defined plugin menus and prefixes, full Unicode key tables, screen-lock and clipboard behavior, and plugin menu/configuration/command yields, panel-return mounting and nested array results still require work. Editor, viewer, dialog and panel macro APIs have partial query support. The broader macro opcode set, LuaFar event exports and LuaJIT/Windows FFI modules remain open. The source inventories mark the individual routines exercised by this integration.
