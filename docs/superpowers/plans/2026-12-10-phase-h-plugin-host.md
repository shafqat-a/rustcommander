# Phase H Linux native plugin host

**Linux host integration passed on December 10, 2026.** All 625 Rust tests passed using an isolated profile. The offline release build and terminal checks passed, including the upstream HelloWorld plugin, a synchronous message and a native dialog close veto. This milestone added 27 checked core rows, bringing the total to 262 of 6,537.

## Native ABI and module discovery

Linux plugins are trusted, in-process ELF shared libraries built for the host architecture. Exports use the C calling convention, native Linux `wchar_t`, pointer-sized handles, and the field order in [Far's wide API header](../../../old/far/plugin.hpp). A module supplies a nonzero GUID and nonempty title, description and author. The loader checks its minimum version against Far 3.0 build 6744 at reference revision `9d4608d`. The native `Instance` field is null, as in `native_plugin_module::opaque()`.

Place the shared library in `$XDG_DATA_HOME/rustcommander/plugins` (default `~/.local/share/rustcommander/plugins`) or under `rustcommander/plugins` in an XDG system data directory. Discovery searches subdirectories and prefers the first module for each GUID. F11 uses the plugin's menu entries and their GUIDs. The configuration and drive menus open the corresponding native entries. A command prefix can also open the plugin from the command line. Installing a native module for HelloWorld, the temporary panel or the process list suppresses the corresponding built-in menu entry.

## Wide export inventory

| Export | Linux host behavior |
| --- | --- |
| `GetGlobalInfoW` | Reads identity and version requirements before startup. |
| `SetStartupInfoW` | Passes the module name and startup callback table. A plugin can retain the module-name pointer throughout its lifetime. |
| `GetPluginInfoW` | Copies menu GUIDs and labels, configuration entries, disk entries, flags and command prefix into host-owned memory. |
| `OpenW` | Passes the selected GUID, open context and context data. A regular panel handle stays associated with its native module. |
| `ConfigureW` | Passes the selected configuration GUID to the module. |
| `ExitFARW` | Notifies an initialized module before unloading its shared library. |
| `GetOpenPanelInfoW` | Reads the current directory and parent-entry behavior. |
| `GetFindDataW`, `FreeFindDataW` | Copies plugin items into a panel listing and returns ownership of the array. Item user data has a separate lifetime and release callback. |
| `ProcessPanelEventW` | The FE_CLOSE event can veto leaving the root of a native panel or switching to a different panel type. Other panel events remain open. |
| `ProcessPanelInputW`, `SetDirectoryW`, `ClosePanelW` | Routes panel keys and virtual directory changes to the owning handle and closes the handle at the end of its lifetime. |
| `ProcessViewerEventW`, `ProcessEditorEventW` | Emits screen read, focus and close events and the editor save notification with a stable viewer or editor ID. |
| `ProcessEditorInputW` | Offers keyboard input to native handlers before applying the editor action. |
| `ProcessDialogEventW` | Sends init and close notifications for item dialogs. A handler can veto closure. |
| `AnalyseW`, `CloseAnalyseW` | Phase I added file-content analysis, selection among accepting modules and release of analysis handles. |
| `GetFilesW`, `PutFilesW` | Materializes the selected entry for F3/F4 and writes editor changes back to its originating panel. |
| `DeleteFilesW`, `MakeDirectoryW` | F8 passes the selected native rows to the plugin. F7 invokes native directory creation and refreshes the listing, distinguishes cancel from error, and positions on the returned name. Real-name panels can delegate creation to the filesystem. |
| `ProcessHostFileW` | Host-file operations remain open. |
| `CompareW`, `SetFindListW` | Open for custom sorting and find-list injection. |
| `GetVirtualFindDataW`, `FreeVirtualFindDataW` | Open for Far's internal virtual listing extension. |
| `ProcessConsoleInputW`, `ProcessSynchroEventW` | Open for raw console filtering and queued synchronization. |
| `GetContentFieldsW`, `GetContentDataW`, `FreeContentDataW` | Open for content-provider columns and data ownership. |

The startup table supplies `GetMsg` for UTF-8 English language catalogs and `Message` for synchronous terminal questions. The return value identifies the button the user chose. `EditorControl` and `ViewerControl` support GETINFO and GETFILENAME for windows participating in UI input and lifecycle callbacks. The host also supplies `PanelControl`, `DialogInit`, `DialogRun`, `DialogFree`, `SendDlgMessage` and `DefDlgProc`. Additional startup services, including the Far standard functions table, remain open. Linux modules requiring more services must check the callback pointers.

During `ProcessPanelInputW`, `PanelControl` accepts the native handle or `PANEL_ACTIVE`. A plugin can query `FCTL_GETPANELINFO`, check whether the panel exists and is active, begin or end a selection, set or clear marks, update the listing and request a redraw. Changes to marks, ordering, cursor and listing are applied when the input callback returns. During panel input, active and passive metadata queries support panel info, active status, directory, host file, format and prefix. The directory result packs strings into the caller’s buffer. Passive item queries and mutations, additional control commands, mouse input and scan-code fidelity remain open. The C fixture in `tests/h_native_panel.rs` verifies callback layouts, listing and user-data ownership, navigation, selection, refresh, rollback and close veto.

The native dialog path supports labels, frames, edit fields, buttons, checkboxes, radio groups and list boxes. Radio groups follow contiguous declarations and `DIF_GROUP`. A plugin can change the selected radio with `DM_SETCHECK`, query it with `DM_GETCHECK`, and veto changes in `DN_BTNCLICK`. List boxes copy the plugin's `FarList` at initialization, track declaration indices across hidden and disabled rows, expose selection and scroll position through `DM_LISTGETCURPOS` and `DM_LISTSETCURPOS`, and call `DN_LISTCHANGE` when a selection changes. The procedure can veto a selection, veto closing the dialog and release the handle. The C fixture in `tests/h_native_dialog.rs` exercises reentrant selection messages, and `tests/terminal_shell.py` drives the same controls from the terminal. Combo boxes, editable list contents, additional positioning flags and other dialog messages remain open.

Plugin document staging uses a private directory. F6 retains the staged file while changing screens. If upload fails, the editor keeps the changes available for retry or Save As. Bulk transfers, external viewer/editor handoff and content in the embedded Quick View remain open.

## Reproducing the Linux checks

Use disposable XDG configuration, data and cache directories and run `cargo test --offline`, `cargo build --release --offline`, `python3 tests/terminal_shell.py target/release/rustcommander` and `python3 tools/far_coverage.py --check`. The Linux integration tests require a C compiler. The terminal test also requires a C++17 compiler. It builds the unchanged upstream HelloWorld source against its own public Far header, loads the resulting shared library from a temporary profile, opens it through F11 and checks the translated message. Nothing is installed into the user's plugin directories.

The native loader and these host tests establish the entry point for Phase I. Packaging the bundled Linux plugins and porting the archive providers are Phase I work. Phase J owns Lua macro integration. The export inventory above tracks the remaining Phase H source parity.
