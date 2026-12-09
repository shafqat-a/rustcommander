# Phase D shell coverage review

Reference revision for Far Manager: `9d4608def3d5217a7be150c1c3fd64f50f6801b9` in `old/`. This review records Linux behavior exercised through the shell. The [full roadmap](2026-10-16-full-far-port.md) and [per-function ledger](../../far-coverage.md) define completion.

| Area | Integrated source and verification | Remaining work |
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

The first migration inserts legacy scaffold commands behind native rows, removes the old field and records completion in one transaction. A pre-existing native match keeps its metadata. The imported config.json backup remains intact. Tests cover concurrent duplicate submissions, lock and directory handling, rollback, repeated import, setup saves, and mode changes through the System dialog. Far's third SaveHistory state, expiry and history-menu record management remain separate work.

## File attributes from the Tree

On Linux, F4, Ctrl+A and Files → File attributes edit the highlighted Tree directory. The shared dialog snapshots that directory and applies edits to its captured inode. The `tree_attributes_apply_to_the_highlighted_directory_from_each_entry_point` regression exercises all three entry points with a marked file in the underlying file panel and verifies the resulting directory and file permissions. The broader `TreeList::ProcessKey` row remains open.

## Tree help and shell menu navigation

F1 in the Tree panel opens its navigation help. F1 in Find folder opens help above the picker, including when the picker belongs to a Copy dialog. Closing help returns to the same search and highlighted directory.

With the F9 menu bar focused, Ctrl+PageUp selects Left and Ctrl+PageDown selects Right. Inside a submenu, the same keys select its first or last selectable command and scroll it into view. This follows the key handling in `old/far/hmenu.cpp` and `old/far/vmenu.cpp`.

## Command-line history completion

At the end of the command line, Ctrl+End cycles through matching entries in the active command history, newest first, and selects the suggested suffix. A typed replacement or paste can replace the suffix under the existing block settings. Inside the line, Ctrl+End moves the caret to the end. The rightmost command-line cell opens command history on a left click. Cancelling that menu preserves the draft.

The command row reserves half its editable width for text when the prompt is long and scrolls long input to keep the caret visible. Tests exercise wide characters, selection highlighting, cycling, and clicks with the key bar shown and hidden. The complete prompt-format parser and command-line mouse editing remain open.

Custom prompts now expand named environment variables, the local date and time, the directory basename, backspace, and Far's punctuation escapes. Prompt codes are case-insensitive. The `$#nn` directive sets the maximum percentage of the command row used by the prompt. Zero restores the default 50 percent, and other numeric values are clamped to 5–95 percent.

## Paging menus and trees

PageUp and PageDown in shell submenus and ordinary lists use the visible height. Hidden items do not consume rows. Separators and disabled items are displayed and skipped as selection targets. The menu regressions cover history, sort commands, filtering, and resizing.

Tree pages move the cursor and viewport together until a boundary is reached. Opening, resizing, and scrolling a panel use its displayed height and fill the final page. Coverage now includes ToBegin, ToEnd, Up, Down, Scroll, and CorrectPosition in `TreeList`.

Tree synchronization also covers SetDirPosition. Choosing an existing directory centers and marks it in the Tree. Moving the cursor elsewhere keeps the working directory marked. A missing exact match preserves the existing selection.

Ordinary menus now use the drawn list bounds for pointer selection. Outside clicks honor the configured action for the left, middle, and right buttons. Release-terminal checks also exercised typing a mixed-case shell command, recalling it with Ctrl+End, and opening history with a click.
