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
