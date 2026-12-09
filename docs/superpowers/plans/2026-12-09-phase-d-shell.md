# Phase D shell coverage review

## Linux integration status

The Linux shell integration gate passed for file panels, Tree, Info, Quick View, the command line, key bar and menus. The branch audit and dependency table below identify the callbacks delegated to F through K. The source ledger tracks full Far methods separately.

On 2026-12-09 the integrated C/D/E tree passed 535 distinct offline Rust tests in an isolated Linux profile. The release build produced no warnings. Pseudo-terminal checks exercised shell handoff and restoration, pushd and popd, the child process environment, Ctrl+End command recall and the mouse-opened history menu.

Reference revision for Far Manager: `9d4608def3d5217a7be150c1c3fd64f50f6801b9` in `old/`. This review records Linux behavior exercised through the shell. The [full roadmap](2026-10-16-full-far-port.md) and [per-function ledger](../../far-coverage.md) define completion.

## Initial integration review

The following table records the initial integration checkpoint. Subsequent sections record the fixes and current verification.

| Area | Integrated source and verification | Open at that checkpoint |
| --- | --- | --- |
| FilePanels | `13f6a38` tested panel focus, asymmetric visibility, geometry, swapping provider content and selection, and input routing. | Review remaining key switch arms, mouse dispatch, resize modes and panel lifetime methods against filepanels.cpp. |
| CommandLine | `1b224bc`, `fe6e8de`, `4dd83f3` tested command/history precedence, restoring a typed draft, Unicode word movement and editable selections. `d0271c9` exercised switching between a dirty editor and Panels using F12. | Remaining command-edit, completion, history menu and user-screen behavior depend on the shared edit and execution implementations. |
| InfoList and QuickView | `ed330e4` introduced panel-owned models. `1323faf` also tested updates from the opposite Tree selection. Integration tests exercise viewer paging, directory statistics, section settings, directory-description editing, read errors and provider metadata. | Complete embedded viewer controls, system information sections and plugin-provided previews with the corresponding viewer and plugin interfaces. |
| TreeList and FolderTree | `1323faf` tested normal Tree and modal folder selection. `0faeee4` derives the root from the Linux mount table and opens the current branch lazily. Normal and picker PTY tests enable the private Tree option in an isolated profile. | Finish persistent cache and scan behavior, tree operations, mouse gestures and help contexts. |
| KeyBar and shell menus | `09977f7` exercised modifier labels, press/release hit testing and the folder picker's key bar. `f329aed` exercised the header, submenu selection, reopening the last menu and mouse tracking. | Finish generic HMenu and VMenu behavior, window- and plugin-provided actions and remaining command bodies. |

## Ledger checkpoint

After `0faeee4`, the ten source families assigned to D have 468 generated rows. Twelve are checked. The checked rows cover two FilePanels methods, two TreeList methods, four InfoList methods, one QuickView method, two KeyBar methods and one MenuBar method. The generator also captures some C++ expressions. Each remaining row needs a source-level review before it can count as tested behavior. Phase D remains open.

## Checkpoint after the folder picker and attributes dialog

At `705de6e`, 14 of the 468 Phase D rows are checked, including four TreeList methods. The full core ledger has 129 of 6,537 rows checked. The plugin inventory has 7,234 rows awaiting coverage review.

- Tree cache loading and cancellation landed in `0bdf367` and `b5b209d`. The Linux cache handles UTF-16LE and preserves unrecognized cache files. At `e6e2ff3`, terminal tests exercised updates from directory creation, move and deletion, including changes while the Tree was closed.
- At `aecd1b5`, release terminal tests opened the destination picker from Copy, Move and Create link. They exercised panel roots, quoted destinations, cancellation and mouse activation of the Copy dialog’s Tree button.
- F6 dirty-editor transitions landed in `8ccad13`. Ctrl+F10 locates the current file in its panel and keeps the editor accessible through the screen list at `8081aeb`.

Tree mouse navigation, other Tree operations, remaining FilePanels input cases and shared menu behavior still require method-level review. The earlier table records the initial integration checkpoint.

## Command history and System.SaveHistory

Submitting a command records the line before the shell runs, independently of setup autosave. The Far row uses kind 0, an empty key, type 0, an empty plugin GUID and file, the command as `name`, and the execution directory as `data`. `time` is the submission time in 100-nanosecond ticks since 1601. The active list shows the newest 64 normal commands. Resubmitting a name uses SQLite NOCASE matching, preserves a locked entry, updates the spelling and directory, and places it first. Other history kinds, keys and plugin records remain independent.

Disabling Save commands history switches to a session-only list. Re-enabling restores the persistent list and toggling off again restores that process's private list. Restarting clears private entries. Setup serialization never includes newly submitted commands. An existing standalone JSON history stays available for migration when SQLite is unavailable.

The first migration inserts legacy scaffold commands behind native rows, removes the old field and records completion in one transaction. A pre-existing native match keeps its metadata. The imported config.json backup remains intact. Tests cover concurrent duplicate submissions, lock and directory handling, rollback, repeated import, setup saves, and mode changes through the System dialog. The later Linux command-line checkpoint covers the third SaveHistory state and record management. Historical record expiry is a profile database maintenance concern.

## File attributes from the Tree

On Linux, F4, Ctrl+A and Files → File attributes edit the highlighted Tree directory. The shared dialog snapshots that directory and applies edits to its captured inode. The `tree_attributes_apply_to_the_highlighted_directory_from_each_entry_point` regression exercises all three entry points with a marked file in the underlying file panel and verifies the resulting directory and file permissions. The broader `TreeList::ProcessKey` row remains open.

## Tree help and shell menu navigation

F1 in the Tree panel opens its navigation help. F1 in Find folder opens help above the picker, including when the picker belongs to a Copy dialog. Closing help returns to the same search and highlighted directory.

With the F9 menu bar focused, Ctrl+PageUp selects Left and Ctrl+PageDown selects Right. Inside a submenu, the same keys select its first or last selectable command and scroll it into view. This follows the key handling in `old/far/hmenu.cpp` and `old/far/vmenu.cpp`.

## Command-line history completion

At the end of the command line, Ctrl+End cycles through matching entries in the active command history, newest first, and selects the suggested suffix. A typed replacement or paste can replace the suffix under the existing block settings. Inside the line, Ctrl+End moves the caret to the end. The rightmost command-line cell opens command history on a left click. Cancelling that menu preserves the draft.

The command row reserves half its editable width for text when the prompt is long and scrolls long input to keep the caret visible. Tests exercise wide characters, selection highlighting, cycling, and clicks with the key bar shown and hidden. Subsequent prompt and mouse behavior is recorded below.

Custom prompts now expand named environment variables, the local date and time, the directory basename, backspace, and Far's punctuation escapes. Prompt codes are case-insensitive. The `$#nn` directive sets the maximum percentage of the command row used by the prompt. Zero restores the default 50 percent, and other numeric values are clamped to 5–95 percent.

## Paging menus and trees

PageUp and PageDown in shell submenus and ordinary lists use the visible height. Hidden items do not consume rows. Separators and disabled items are displayed and skipped as selection targets. The menu regressions cover history, sort commands, filtering, and resizing.

Tree pages move the cursor and viewport together until a boundary is reached. Opening, resizing, and scrolling a panel use its displayed height and fill the final page. Coverage now includes ToBegin, ToEnd, Up, Down, Scroll, and CorrectPosition in `TreeList`.

Tree synchronization also covers SetDirPosition. Choosing an existing directory centers and marks it in the Tree. Moving the cursor elsewhere keeps the working directory marked. A missing exact match preserves the existing selection.

Ordinary menus now use the drawn list bounds for pointer selection. Outside clicks honor the configured action for the left, middle, and right buttons. Release-terminal checks also exercised typing a mixed-case shell command, recalling it with Ctrl+End, and opening history with a click.

## Tree directory changes and synchronization

Folder history can target either Tree panel. The standalone folder picker opens at the highlighted Tree directory. A successful change centers and marks the requested directory. A failed change preserves the selected row, and a focused shell keeps the requested path for the command prompt. A stale cached tree retries the selection after reloading. Synchronizing a missing directory from a file panel refreshes its subtree in the background. A non-file peer only selects an existing row. The Tree tests cover both panel sides, provider recovery, cache persistence, stale requests, and cancellation of a pending selection when the user moves the cursor.

## FilePanels and shell menu input audit

The Linux panel-shell tests exercise focus and visibility changes, panel swaps with their selections and filters, both resize axes, separate panel heights, geometry limits, and the keypad reset shortcuts. On resize, a focused split panel draws above a passive fullscreen panel. Mouse input goes to the focused panel in their overlap and to the passive panel in its exposed area. Middle-button press dispatches Enter with the held modifiers even over the key bar. The key bar tests cover button release, cancellation and the folder picker's own bar.

The menu tests exercise wrapped header arrows, Tab from edge and interior titles with either panel active, Home and End shortcuts, horizontal terminal wheel events, and resizing an open submenu. Crossterm keypad-event tests distinguish Ctrl+keypad navigation from number-row panel view shortcuts. These tests support the HMenu positioning row and the FilePanels peer and key-bar visibility lookups.

The following audit covers every switch arm of `FilePanels::ProcessKey` in `old/far/filepanels.cpp` and its Linux input destination. Left and right Ctrl and Alt map to the same modifier in the terminal event model.

| Far branch | Linux behavior and verification |
| --- | --- |
| Ctrl+Left/Right before the switch | A nonempty draft or two hidden panels sends the navigation to the command line. With visible panels and an empty draft it moves the divider. The geometry and command-line tests exercise both paths. |
| F1, Tab | F1 first offers help to the active panel. Files use Contents, while Tree, Info and Quick view use their own topics. Tab moves focus to the visible peer and preserves the draft. Ctrl+Space requests filename completion. The Linux hidden-panel command line also accepts Tab when its existing completion setting is enabled. |
| Ctrl+F1/F2, Ctrl+B | Toggle the specified panel and transfer focus if needed. Toggling the key bar updates both the drawn rows and cursor visibility. See the visibility, swap and geometry regressions. |
| Ctrl+T/L/Q | Replace the peer with Tree, Info or Quick view, or restore Files on the active side when it already shows that type. The disabled Tree option is honored. Replacing a Tree drops its scan and rows. Restoring Files reloads that listing and retains surviving marks and the cursor. Merely hiding Quick view preserves its reading position. |
| Ctrl+Shift+S | Toggle byte display when the active panel is visible and either visible panel uses file, Info or Quick totals. Otherwise the event follows default dispatch. The Info and Quick integration tests exercise totals and preservation of viewer position. |
| Ctrl+O/P/I/U | Ctrl+O remembers asymmetric visibility, Ctrl+P needs a visible active panel, and Ctrl+I opens filters only on a file panel. Ctrl+U swaps side contents and filters, or removes the command selection when both panels are hidden. |
| Alt+F1/F2/F7 | Open the drive menu for the specified side or the Find file dialog. The D1 shortcut regression checks the actual destination of all three keys. Find traversal belongs to Phase F and archive search to Phase I. |
| Ctrl+Up/Down, Ctrl+Shift+Up/Down | Resize both heights or only the active height, one cell at a time. The same operations accept keypad 8/2 and clamp at terminal bounds. |
| Ctrl+Left/Right, Ctrl+Clear, Ctrl+Alt+Clear | Move the divider or reset its width or both panel heights. Terminal keypad tests distinguish these chords from number-row view shortcuts. |
| F9, Shift+F10, F11 | Open the shell menu, reopen the previous shell menu, or open the plugin menu. Shell bar and D1 tests inspect the resulting menus. External plugin discovery, actions and completion-menu forwarding to a loaded plugin require Phase H. |
| Default, Ctrl+0…9 | The view digits restore the file panel, set the requested mode, and update the visible cursor. Remaining input goes to its active panel or command-line handler. Tree and Info/Quick tests exercise their handlers, and command-line tests cover draft editing and history. |

`FilePanels::ProcessMouse` first offers the top row to panels when column titles are hidden. The Tree can take focus there, and file panels can open the drive or sort menu at their sort mark. Other top-row left/right clicks toggle both panels at column zero or open the shell menu. Middle press dispatches modified Enter once. Panel hits resolve the active rectangle first and then the passive rectangle. Right press and drag mark or unmark rows on the hit file panel. The key bar owns its press/release pair, and the command row owns its history cell, text clicks and drag selection. Far's manager converts wheels into keys before ordinary mouse routing. The Linux dispatch likewise scrolls the active panel even while the pointer is elsewhere. The file-panel scrollbar follows the visible row count and column stripes. Its arrows step and repeat while held. Dragging the thumb uses the captured panel even when the pointer crosses its edge.

`SetPanelPositions`, `SetScreenPosition` and `ResizeConsole` share the current terminal rectangle with drawing and hit testing. The geometry tests cover even and odd widths, fullscreen sides, saved decrements and terminal clamps. A shortened active split panel remains above a passive fullscreen panel. Each stacked folder picker updates its viewport even underneath Help. Submenu and ordinary-menu resize tests check the selected item and the mouse hit after resizing. No console screen-image copy is required by the terminal renderer.

The D1 normal-panel dispatch and replacement audit is closed. Full upstream methods that also deliver plugin events remain unchecked. In particular, changing panel type can be vetoed through `FE_CLOSE` and the right-button context menu can invoke EMenu through Phase H. The H plugin control interface also provides viewer IDs, and J supplies macro area and VM queries. Embedded viewer commands use the Phase G viewer, Find uses Phase F, and help contents use Phase K. Native file-list scrollbar and file drag/drop behavior belong to the file-list and file-operation handlers. These are distinct from the shell's choice of input destination. Startup configuration and the manager's modifier-only fast-hide policy are separate from this dispatch audit.

## Linux command line, history and information panel

Mouse coordinates use the same grapheme widths and horizontal viewport as the command row. A double click selects a word and a third click selects the line. Pasting or inserting a panel name respects the configured selection mode. Ctrl+Backspace and Ctrl+Delete use the configured word delimiters. The input regressions exercise these operations on Unicode text.

Standalone cd, chdir and pushd change the active directory. Popd restores the last stacked directory and clrd clears the stack. The prompt expands the stack depth, remote mount, drive and administrator directives. It renders indexed and RGB color segments with terminal text attributes, clips to terminal cells, and applies backspace across style boundaries. Child commands receive the top of the directory stack. Compound commands and expressions requiring shell expansion are delegated intact to the configured shell. Phase F owns the alternate launch modes and process execution backend.

The command-history menu shows the submission directory with F3. Insert toggles the lock, Shift+Delete removes an unlocked entry, and Delete clears unlocked entries with the configured confirmation. Ctrl+C and Ctrl+Insert copy the selected command. Edits apply to the active private list or SQLite profile. The third SaveHistory state uses the same database, showing earlier sessions and entries submitted by this process while hiding additions from concurrent processes. Persistent edits identify the displayed record by its ID, timestamp and name to avoid acting on a replacement.

The Info panel centers section headings and marks expanded and collapsed sections. Clicking a heading changes the open panel. The Ctrl+F12 menu reads the effective flags and saves an explicit change to the profile. Directory-description clicks use the existing viewer and editor entry points. Phase G supplies the embedded viewer engine and Phase H supplies native plugin description and preview data.


## D3 Linux Info and Quick View

Info reads the mount containing the opposite directory, including a directory reached through a symlink. It shows the mount point, filesystem type, device, and available Linux volume labels and UUIDs. The optical-drive option displays the selected device’s model when sysfs identifies a CD/DVD device. Disk space, commit limit, physical memory, and a finite process address-space limit use total, available, and used rows. Account access and effective elevation use the process UIDs. The optional power section reports AC state, each present battery, and charge and runtime estimates supplied by the hardware. System readings refresh every five seconds while the panel is visible. The description viewer keeps its position during these updates.

Quick View counts each file name toward logical bytes and each multiply linked inode once toward allocated bytes. Sparse files use their actual allocated blocks. The folder view shows its allocation unit, slack, and the target of a selected directory symlink. The footer keeps the selected name visible and shows the registered MIME type for a recognized file extension. F2 wrapping survives changes of the previewed file independently of the full-screen viewer setting. Num5 and Shift+Num5 open the opposite file through its regular F3 action.

Run `cargo test --offline --test d3_panels` for rendered Linux metrics, sparse files and hard links, the filename footer, wrapping and directory navigation. The platform unit tests use simulated multiple supplies to verify battery reporting without requiring a laptop.

D3 still depends on the Phase G viewer for its full set of modes, selection, and embedded mouse commands, Phase H for plugin directory statistics, descriptions, and temporary preview files, and Phase J for macro queries. Linux has no NTFS MFT-overhead counter, Windows drive serial, or token-elevation type. An unlimited address space and memory physically installed outside the kernel’s usable total have no finite value in these data sources.

### D3 rendering, lifetime and key-bar review

The review of `infolist.cpp` and `qview.cpp` covered title and data drawing, open and close transitions, host measurements, section settings, and the key-bar groups. Info data values use the information color and align to the right inside the frame. Quick directory counts line up in a separate value column, and the preview reserves its last two rows for the type separator and filename. The terminal title includes the full Quick View name. The panel heading displays the localized Quick view title while the footer identifies the selected file.

Replacing the panel drops the embedded viewer and directory scan. Hiding the panel keeps its reading position. Each auxiliary panel remembers its wrap setting independently. Info skips a description candidate it cannot open and tries the next configured name. F4 opens the existing description or starts an editor for the first literal configured filename, relative to the opposite directory. F3, Num5, and Shift+Num5 view a displayed description. Shrinking the panel past the description removes its viewer key bindings until it fits again. Ctrl+R refreshes Info without changing the opposite listing. An empty Info description returns an empty current filename to the screen list.

The key bar loads Info or Quick defaults, applies the running viewer’s text/hex and encoding indicators, restores the panel commands when there is no visible viewer, and applies custom labels last. `tests/d3_panels.rs` verifies these transitions, the clipped frames, and the editor/viewer handoff.

| Far operation | Owning dependency | Verified D3 entry point |
|---|---|---|
| Viewer processing, hit testing, search selection, mode switches, wrap types, scrollbar and numeric viewer IDs | Phase G viewer | Paging, text/hex, wrap, full-screen viewing/editing, search/goto, geometry and key-bar tests use the available viewer. The Info and Quick panels own the viewport and the target. |
| Plugin info lines, plugin directory enumeration and materialized temporary files | Phase H host | Two provider entries with the same name show their own metadata. An opaque virtual path never opens a host file. F3 delegates to the actual opposite file panel. |
| `VMProcess`, including the empty query and viewer forwarding | Phase J VM | The D3 model exposes the current viewer and current name. Macro execution requires the Phase J caller. Screen-menu and viewport tests exercise the empty and populated D3 states. |

The Linux panel-owned review is complete. Shared viewer, plugin and VM functionality remains tracked by those phases.

## Key bar focus and menu commands

The terminal adapter requests focus reports and disables that mode when suspending the UI. Focus loss and gain clear the last modifier group, including when the terminal missed a key release. The key bar then displays its unmodified labels until another key reports held modifiers. A console-event regression covers both transitions through shell input.

F1 from the F9 header opens Menus help. An open submenu selects its own help for Left/Right, Files, Commands or Options. Alt+F9 from the header or a submenu opens the same Video mode information as the shell command. The Linux terminal owns its external window size. The application reports the current dimensions and accepts the host's resize events. Closing help or Video mode restores the previous menu and cursor. The shell bar test exercises all five titles.

Configured key-bar labels are scoped to language, panel area and modifier chord. Choosing a different interface language reloads the labels before the next draw. The regression switches between two distinct F1 overrides in an isolated profile. Runtime label replacement through Far's `KeyBar::Change(KeyBarTitles*)` requires the Phase H plugin API. The F9 menu routes archive creation, extraction and archive commands to the archive handlers, external plugin management to H, and user-menu file editing and the full help corpus to K. These command bodies have separate coverage from opening or navigating the menu.
