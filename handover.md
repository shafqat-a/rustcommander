# Handover — Phase B options, 2026-10-17

Continue this work. Do not start over. Do not edit `old/`. Do not gitignore `old/`.

## Where the tree is

- Repo: `/home/shafqat/git/rustcommander`
- Branch: `master`
- Last commit: `b8c04a4` `Store Far file highlighting in far.db.`
- Phase B tasks B1–B23 are committed and review-approved.
- B24 was dispatched and the implementer was cancelled. It did not commit.
- Dirty files, uncommitted, unreviewed:
  - `src/config.rs` — `save_with` now calls `save_highlights` and a new `Config::write_colors`. New test `config::tests::save_setup`.
  - `docs/far-coverage.md` — `Options::Save` is already checked. That box is early. Keep it only if the B24 test passes and the review approves.
- Do not commit `tools/__pycache__/`.
- `cargo test` was not run on this dirty tree after the cancel. Do not treat B24 as done.

## What B24 must still finish

Plan: `docs/superpowers/plans/2026-10-17-phase-b-options.md` (Task B24).
Brief: `.superpowers/sdd/2026-10-17-phase-b-options/task-B24-brief.md`

Binding resolutions already given to the cancelled implementer:

- Shift+F9 already calls `actions::run_menu(app, "save")`. The Options item id is `save`. Keep those ids. Do not rename them to `opt.save`.
- Tests must not call `ConfigDb::open()`, `Config::load`, `Config::save`, or `run_menu`. Those open the user's real `far.db`. Use `open_at` and `save_with`. `load_with` is allowed.
- `save_with` already writes system, panel, tree, interface, language, plugins, dialog, vmenu, cmdline, autocomplete, info panel, confirmations, descriptions, viewer, and editor. `write_system` copies `use_trash` onto `DeleteToRecycleBin`.
- Also persist in-memory B22/B23 state:
  - `save_highlights` for `cfg.highlights`
  - `general_config` key `Colors`, name `Scheme`, when `color_scheme` is `default`, `black`, `midnight`, or `white`. Do not write `Scaffold` / `color_scheme`.
  - when `panel_text` is `Some`, write the `Panel.Text` blob with `palette::index_color`
- Mask groups and panel modes have no `Config` field. Their dialogs already write the database. Do not rebuild them inside save.
- After the import marker is set, `save_with` must not create `config.json`. That return-before-write already exists. Keep it. Auto-save on quit stays.
- Test `config::tests::save_setup`: `use_trash` false, scheme `black`, one highlight `*.log` / fg 10, reopen, `DeleteToRecycleBin` is false, `Colors`/`Scheme` is `black`, `Highlight`/`Group0` mask is `*.log`. With the import marker set, a missing JSON path stays missing.
- Check only `Options::Save`. Leave `Options::SaveSortLayers` and `Options::SavePanelModes` unchecked.
- Commit message when it is actually green: `Save Far setup into far.db.`
- The plan says "Do not commit". The user allowed commits after the repo was created. Commit this task.

Then review it. The controller does not edit `src/` itself. One implementer, then one reviewer. If the review is Approved, record minors and move on. If it has an Important finding, resume the implementer. Do not start B25 in parallel.

## B25, then stop

Plan task B25:

1. Search `src/` for `is English`, `is not available`, and `info(app, "Dialog settings"`. No Options-menu note remains. `opt.plugins` may stay a note until Phase H.
2. `cargo test --offline` passes with no warnings.
3. `cargo build --release --offline` succeeds.
4. Write the Phase C FileList plan, method by method, from the approved phase list, and stop. Do not start panels, editor internals, or plugins.

Do not run `finishing-a-development-branch`. That is end of the whole A–L plan, and Phase B is not the end.

## How this session worked

Subagent-driven development. Skill: `/home/shafqat/.grok/installed-plugins/superpowers-21e2a56d/skills/subagent-driven-development/`.

Ledger: `.superpowers/sdd/2026-10-17-phase-b-options/progress.md` (gitignored). Trust it plus `git log`. B1–B23 have `Task BN: complete` lines. B24's last line is `Task B24: dispatched`.

`spawn_subagent` has no model parameter. Do not invent one.

Plan headings are `### Task BN:`. The skill's numeric brief extractor cannot slice them. Briefs are the plan section from `### Task BN:` to the next task, plus the controller resolutions in the dispatch prompt.

Review package base is the commit before the task, never `HEAD~1` when a task has more than one commit.

## Rules that still bind

- `old/` is a read-only submodule at `9d4608def3d5217a7be150c1c3fd64f50f6801b9`. Rust text is original. Do not paste Far C++.
- Where `src/` and `old/` disagree, Far wins. A menu note that a command is unavailable is not an implementation.
- One codebase. OS APIs only in `src/platform/`. No `#[cfg(windows|unix|macos)]`, `std::fs`, `std::process`, or `std::env` outside `src/platform/`.
- Linux first. No new Windows or macOS backends. A Windows-only operation returns `ErrorKind::Unsupported`, not a fake success.
- Root `.gitignore` stays `/target` and `**/*.rs.bk`.
- Do not rustfmt the whole tree.
- Dialog controls stay on the scaffold `Form` until Phase E. Do not add form scrolling. Do not strip `&` in the shared label painter.
- JSON is a one-time import of `config.json`. After import, boot reads `far.db`. Quit must not write `config.json` except when import has not run.
- `rusqlite` 0.32 with `bundled`. `ConfigDb::open()` uses `platform::env::config_dir()/far.db`. Tests use `open_at` under the temp dir.
- English strings: `msg(id)` in `src/lang.rs`, English column index 1 of `old/far/farlang.templ.m4`. Do not shell out to m4.
- Check a `docs/far-coverage.md` row only when a Rust test locks that function. Do not invent rows. There are several `SetColors` rows; only the `old/far/setcolor.cpp` one is checked.

## Committed Phase B tasks

| Task | Commit | Subject |
| --- | --- | --- |
| B14 | `6506b85`, fix `6ef4366` | mask groups |
| B15 | `89ab397` | confirmations |
| B16 | `fecb20e` | panel modes |
| B17 | `34b28bc` | descriptions |
| B18 | `c750cea` | folder info files |
| B19 | `834704f` | viewer |
| B20 | `882785a` | editor |
| B21 | `de75428` | code pages |
| B22 | `85161d2`, fix `a7dc797` | colors; scheme name in `Colors`/`Scheme` |
| B23 | `b8c04a4` | file highlighting |

Earlier tasks B1–B13 are below `6ef4366` on `master`.

## Deferred minors (do not fix unless a later task owns them)

- Failed option writes are ignored. Many tests never press button 0, because OK calls `ConfigDb::open()`.
- `Field::Label` draws `&` literally. Forms clip on a short terminal. Button hotkeys run before check hotkeys.
- B15: `src/helptext.rs` still describes the old three confirmation boxes.
- B16: custom-mode renumber is not one transaction; deleting the first custom mode lands on Alternative; dead `on_pick` arm for menu id `modes`.
- B18: `folder_info_files` is not drawn. The test does not submit button 0.
- B19: viewer form clips; Alt+C hits Cancel before Save code page. `viewer_wrap` is not `SaveViewerWrapMode`. No external viewer. F8 still toggles the open viewer.
- B20: editor hotkeys collide with Ok/Cancel; form clips. ExpandTabs and most editor flags are stored only. 16MB and NUL refusals stay until Phase G.
- B22: theme letters D, M, and W hit Dialog, Menu, and Warning first. Nested color menus use the group name, not `MSetColorItemsTitle`. Long leaf titles clip. Only `Panel.Text` changes painting.
- B23: highlight test does not press Ins, Del, Ctrl+Up, Ctrl+Down, or OK. `save_highlights` is not one transaction. `ContinueProcessing` is stored; `row_style` still stops at the first match and still paints directories before rules.

## B22 and B23 facts the next task relies on

- Palette row `Panel.Text` is a 24-byte little-endian color. Flags `u64` `0x0F`. Foreground index at byte 8, background index at byte 12, alpha `0xFF` at bytes 11 and 15. Default panel is foreground 11, background 1. Black's panel is foreground 7, background 0.
- Chosen scheme is `general_config` `Colors` / `Scheme`. Boot reads it before applying `Panel.Text`. A missing row keeps the JSON document's `color_scheme`. Do not overwrite `Scaffold` / `color_scheme`.
- Highlight rules are `Highlight` / `Group0..` only. No `SortGroups` yet. `NormalColor` uses the chosen foreground and background 1. Absent `Highlight` key keeps the built-in rules. A present key replaces `config.highlights`.

## Last release builds

B22 and B23 release builds succeeded (`cargo build --release --offline`, about 12–13s). No release build has been run on the dirty B24 tree.
