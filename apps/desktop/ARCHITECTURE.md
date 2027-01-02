# Architecture

Stacks is a Cargo workspace; the window is built on [GPUI](https://www.gpui.rs/) (pinned in the root
`Cargo.toml`). This page is the map: where things live, which way the dependencies go, and the rules the
code keeps. Paths such as `logic/rows.rs` mean `crates/logic/src/rows.rs`; `ui/`, `views/` and `shell/`
are in `apps/desktop/src/`.

## Layers

```
apps/desktop      the window
  main.rs         entry point: sends `stacks mcp` to mcp::run(&args), then shell::run()
  actions.rs      the app's actions, dispatched by shortcuts, menus and the palette
  ui/             the look shared by every view: theme, icons, widgets, shortcut names
  views/          gpui entities: editor, side panel, palette, grid, canvas, graph, viewer, board
  shell/          the window: owns the panes and the views, routes events, runs the commands
    tests/        the whole app driven by simulated keystrokes
apps/sync         `stacks-sync`: sync with no window, over `crates/replica`
crates/mcp        `stacks mcp`: JSON-RPC over stdio for an agent. Its texts stay in English
crates/host       the library's doors to the real computer, and the index of a vault as a program shares it
crates/query      list views: the notes a .base file asks for, as rows
crates/replica    a vault of this computer kept in sync: the folder, the bucket, the keychain, the loop (`live::Live`)
crates/sync       the sync engine: log, encryption, S3, pairing. No disk, no network of its own
crates/library    the research library: lookups, citekeys, inbox, importers, citations
crates/store      the vault on disk and its index: the only crate that writes the user's files
crates/platform   the outside world: processes, network, the OS, the app's own files, fonts, drawings
crates/logic      pure functions: no disk, no window. `lang::tr("English", "Français")` lives here
xtask             repository chores (`cargo xtask make-vault`), and the test of the crate graph
```

A crate only uses the crates below it, and `xtask/tests/graph.rs` reads that from Cargo. Inside the app a
layer only uses the layers below it: `shell`, then `views`, then `ui`.

The test `layers_only_depend_downwards` fails when a file breaks this rule, and when a view
reaches into the shell.

## The shell

`Shell` (`shell/mod.rs`) is the window's state. Its methods are grouped by subject, one file
each, all `impl Shell`:

| File | Subject |
|---|---|
| `pane.rs` | the panes and their tabs, which one is active, the file a tab shows (`FileView`), splitting, moving a tab between panes, the saved layout; the panes are placed by the tree `logic/layout.rs` (`Node`, leaves = groups; `read_panes` reads the saved file), drawn by `render_layout` |
| `tabs.rs` | the tab bar of a pane |
| `notes.rs` | opening, previewing, creating, saving notes; links and wikilinks |
| `vaults.rs` | several vaults: the switcher (`Ctrl+O`), each vault's session kept and brought back on a switch (`switch_to`), names, colours and the rail's band; the list and session formats are pure, in `logic/vaults.rs` |
| `library.rs` | the vault: choosing it, its lists in memory, icons, backup |
| `indexing.rs`, `opening.rs` | the vault's index (`host::VaultIndex`: one connection that writes, one that reads, shared with the library), what is to be looked at again (`Look`) and what the lists do with the answer; opening it, the launch, the watch on other programs |
| `shelf.rs` | the research library of the open vault (`host::Shelf`, `Shell::library.shelf`): opened once the vault is read, told when another program changes `.stacks/library.json` |
| `library_dialog.rs` | the one dialog shown (`Shell.dialog`): `show_dialog`, `close_dialog`, `dialog_of`, `question`, `show_report`; its look is in `views/library/dialog.rs` (`frame`, `Step`) |
| `library_jobs.rs` | long work on the library, one job at a time with a message (`start_job`, `Ticker`, `Finished`), and one answer for a dialog (`ask_library`) |
| `library_notes.rs` | open notes the library is about to change or has renamed: `ready_for_library` before, `follow_library_moves` after |
| `library_places.rs`, `library_add.rs` | the Library and Inbox rows with their counts; adding a source, by lookup or by hand |
| `library_auto.rs`, `library_watch.rs`, `library_work.rs` | what the library does by itself while `app.automations` is on: the loop and its messages; what changed and what to do about it, off the UI thread; doing one thing |
| `library_inbox.rs`, `library_pdf.rs`, `library_tablet.rs` | the inbox page; finding a PDF, its highlights, expanding them with Parabloom, completing a source; the tablet folder and the question about two copies |
| `library_batch.rs`, `library_merge.rs`, `library_upkeep.rs`, `library_repair.rs` | many sources changed at once, and the undo they all share (`take_back`, `Undo::Library`); duplicates and their merge; a lookup again and a new citekey; attachments repaired |
| `library_health.rs`, `library_health_rows.rs` | the page of the library's health, a `HealthPage` whose `library` is set: checked while it is open; its lines and their buttons |
| `library_menu.rs` | what the library adds to the menu of files |
| `library_command.rs` | the yes a vault's `preExtractionCommand` needs before it runs on this computer |
| `library_settings*.rs` | the Library section of the settings page: `library_settings_table.rs` has one row for each setting |
| `renames.rs` | files that change name and headings that change words, with the links that follow (`Change`, `Shell::carry`), and when a title being typed counts as one (`settle_titles`) |
| `lookups.rs` | what the panels ask the index off the UI thread: backlinks, the palette's text search, the front matter of list pages |
| `replacing.rs` | replacing in the whole vault, and undoing it |
| `sync.rs` | git sync and cloning |
| `places.rs`, `rail.rs` | the left side: the open panel's column (head row, palette field, places, strip of buttons), and the rail of icons it folds into; the button that folds and unfolds it is the same in both (`panel_button`) |
| `sync_live.rs`, `sync_hand.rs`, `sync_turn.rs` | Stacks Sync of the open vault (`Shell::stacks`): started by `open_stacks` when a vault opens, followed, paused, ended. `replica::live::Live` is started and dropped on other threads only (`Running`), one at a time for a folder (`Turn`), and never while the folder is being set up, left or given another key (`Claimed`): what ends such work on the open vault calls `open_stacks`, since a start refused meanwhile is not tried again. `Hand` asks the engine about the devices: the one that runs, or one beside it when that one is off or busy |
| `sync_state.rs`, `sync_page.rs`, `sync_lists.rs` | what sync is doing in words (`Said`, for the settings, the rail and the status line), the question about missing files; its rows in the settings; the same as lists for the keyboard |
| `sync_setup.rs`, `sync_access.rs`, `sync_pairing.rs` | its dialogs: the bucket and keys, the rules, leaving, taking a device off; another access key; adding a device and joining a vault, each side asking the bucket while its dialog is shown. The views are in `views/sync/` |
| `sidebar.rs`, `files.rs`, `menu.rs`, `listing.rs` | the side panel, file operations, the context menu, list pages |
| `docks.rs` | the shell side of the panel's tools: where each view lives is `Nav`'s (`dock_tools`, `put_tool`, `stack_tool`, `hide_tool`, `place_tool`, `toggle_fold`, which take the tools open as tabs, `Shown::Tool`); this file gathers those tabs (`Pane::tool`), moves focus and refreshes after each, and holds `ToolDragged`. Each dock stacks its shown views (`Nav::left_shown`, `Nav::right_shown`, `Nav::folded`); each view has its own rows and scroll: the active one is in `Nav`, the others wait in `Nav::parked` (`Nav::activate`) |
| `palette_open.rs` | every way the palette opens: notes, commands, outline, questions |
| `help.rs`, `keymap.rs` | the help panel; `keymap.rs`: the help's layout (sections, text rows) and the installation of the shortcuts; `command_table.rs`: the command table, one `CommandSpec` per action (typed: label, icon, group, help line, editable flag, default keys, and what the window does on the action), from which the palette's commands, `defaults`, the help's lines, the context menu's labels and the window's action handlers derive |
| `travel.rs` | back and forward |
| `documents.rs` | the documents of the vault in its search: read in the background (`host::catch_up_documents`), found under the notes, and those that cannot be searched |
| `bases.rs`, `search.rs`, `templates.rs`, `tables.rs`, `diagrams.rs`, `board.rs`, `drops.rs`, `capture.rs`, `print.rs` | one feature each |
| `health.rs` | the vault health page (`Cover::Health`), shown in place of the note like a list page, opened by `VaultHealth` in the command table; scans off the UI thread with `logic/health.rs`, only while shown |
| `sharing.rs` | the document-aware Share / Export menu, clipboard formats and save-copy dialog; pure text conversion in `logic/sharing.rs`, atomic no-replace copies in `platform/export.rs` |
| `settings.rs`, `toasts.rs`, `updates.rs` | settings (the palette's choice lists, restyling), status messages, new versions |
| `settings_page.rs` | the settings tab (`Shown::Settings`, one at most, saved as `@settings`): its sections and rows (`Section`, `Row`), keys, search, and the agents' configuration to copy |
| `vim.rs` | Vim mode from the window's side: the setting, the vault's `.obsidian.vimrc` (read off the UI thread, never written), `:w` and `:q` |
| `render.rs` | drawing the window (a pure function of the state), and `sync_after_change`: what follows from a change (active pane, history, title, comments, window frame, docks) is settled there, from the shell's own `notify`, the panes' focus events and the window's bounds, never while drawing |

A `Pane` is what **one tab** holds (a note, or a file in its place); `Shell::panes` lists every
tab of the window, shown or not, so what must reach every open note (saving, renames, the watcher,
the theme) loops over it. A `Group` is a pane as the user sees it: its tabs in order and the one it
shows. A tab out of sight calls `Editor::rest` and keeps its text, cursor and undo only.
What the user opens goes through `Shell::open`: the tab that already shows the file, otherwise a
new tab (a preview or an empty tab is used in place); `open_note` loads into the active tab and
is for code that has already chosen it (restoring, the history).
The active tab is `self.pane()` / `self.pane_mut()`; `each_pane` and `in_pane` reach the others.
`Pane::shows_note` is the one test for "the note's own text is shown" (no file, no list page in its place).
`Pane::shown` is one `Shown`: a page (`Base`: the note or a `FileView` in its place, plus an optional `Cover`: a list page or a figure, one at a time, over either) or a `Tool`, which shows nothing else, or the `Settings` page. Read it with `file()`, `listing()`, `figure()`, `tool()`, `page()`, `settings()`.
`Pane::displayed_path` identifies its current document, preferring `FileView` over the note kept
underneath. The tree and graph use it; `Pane::path` stays the note's identity for editing and saving,
and backlinks keep their own note anchor, separate from the displayed file and tree selection.
A view talks to the shell only through its events (`EditorEvent`, `SheetEvent`, `CanvasEvent`…).

## Where to look

| To change… | Go to |
|---|---|
| how Markdown is read (headings, links, tags, styles) | `logic/markdown/` (`mod.rs`; `tables.rs` with the comment `Scope`, `lists.rs`, `front.rs`; `fences.rs` and `walk.rs`: the one walk over the lines outside code blocks, comments and formulas, a stray fence opens nothing; `scan.rs`: the one reader of what is inside the lines; `refs.rs`: `read` gives every link, tag and footnote of a note; `relink.rs`: `rewrite` is the one rewriter of links; `wiki.rs`: `WikiLink` reads `target#anchor|alias`; `picture.rs`: pictures and their size) |
| dates (day numbers, calendar months, the dates offered after `@`), find and replace, word counts | `logic/dates.rs`, `logic/search.rs` |
| CSV/TSV parsing and writing | `logic/table.rs` |
| zooming around a point, with each surface's limits (viewer, canvas, graph) | `logic/zoom.rs` (`zoom_at`, `wheel`, `Limits`) |
| undo and redo of the canvas and the grid (two capped stacks) | `logic/undo.rs` (`History`); the text editor keeps its own compressed stack (`Snapshots` in `views/editor/edit.rs`) with the same depth |
| the system's text input (IME composition) into a `Line` | `ui/line.rs` (`LineInput`, `line_input!`): the palette and the grid cell; `views/field.rs` has its own handler (it places the candidate window) |
| kanban boards read from a note (columns, cards, moves) | `logic/kanban.rs`; the pane's state and card widgets in `views/kanban.rs`, drawn by `shell/board.rs` |
| graph maths (edges, force layout, node sizes, drag propagation) | `logic/graph.rs`; drawn by `views/graph.rs` |
| rows of the folder tree and the tags (`Row`, `tree_rows`, `tag_rows`) | `logic/tree.rs`; panel state in `views/nav.rs` (private fields, changed through `Nav` methods), drawn by `shell/sidebar.rs` |
| the panel's tools (`Mode`, `Panel`) and the `layout` file line (`parse`, `write`) | `logic/dock.rs`; the panel state in `views/nav.rs` |
| names and kinds of files from the path alone (`natural` sort key, `is_image`, `is_table`, `is_attachment`) | `logic/files.rs`, re-exported by `store/vault.rs` |
| fitting a name and its detail in a panel row (`share`, `ellipsize`, `split_ext`) | `logic/rows.rs`; measured and drawn by `shell/sidebar.rs` |
| embedded sections (`![[Note#Heading]]`: reading the line, finding the section, rewriting links to a renamed heading) | `logic/embed.rs`; laid out and drawn by `views/editor/embed.rs` (a read-only `Editor` per section, framed under its line) |
| formulas of the cells of a table (parser, evaluator, numbers as written) | `logic/formula.rs`; shown by `views/editor/grid.rs` (`results`, `Shown`), written and completed by `views/editor/formulas.rs` |
| diagrams (shapes, arrows, SVG with its source) and their import | `logic/diagram/` (`scene.rs`: the primitives of a drawing, painted by both the SVG file and the canvas; `file.rs`: the SVG and its source; `hold.rs`: what a package or a frame holds; `pick.rs`: what a click grabs); Mermaid class, sequence and state diagrams turned into canvas diagrams (`logic/mermaid.rs`); relationships (`logic/relation.rs`), class notation (`logic/uml.rs`), `logic/import.rs`; styled text of their labels: `logic/richtext.rs` (the marks of `markdown::emphasis`); the editor: `views/canvas/` |
| the vault on disk (scan, save, rename) | `store/vault.rs` |
| the trash, and the folder each item came from | `store/trash.rs` |
| the app's config files (`File`, one `config_dir`, old-name fallback) | `platform/config.rs` |
| wake-up signal of the watcher and the door | `platform/signal.rs` |
| system terminal, capture shortcut (GNOME), vault backup (tar.gz) | `platform/terminal.rs`, `platform/shortcut.rs`, `platform/backup.rs` |
| git commands, update check | `platform/git.rs`, `platform/update.rs` |
| a note saved as PDF | `ui/print.rs` (A4 pages as SVG, text kept as `<text>`, pure), `platform/pdf.rs` (svg2pdf, links), `Shell::export_pdf` in `shell/print.rs` (dialog, pictures and embeds read, free name) |
| the window's door for `stacks mcp` (`show`) | `platform/link.rs` (127.0.0.1 and a secret in `<config>/stacks/agent`), `Shell::listen` in `shell/library.rs` |
| a note written elsewhere while typed in | `logic/merge.rs` (three-way, by lines), `Shell::take_outside` in `shell/notes.rs` |
| colours, themes, page width | `ui/theme.rs` |
| icons and fonts | `ui/assets.rs` |
| the text editor | `views/editor/`: `edit.rs` (changes, undo), `cursor.rs`, `style.rs`, `table.rs`, `blocks.rs`, `find.rs`, `completion.rs`, `links.rs` (links and comments, in a table too), `notes.rs` (which rows, columns and cells of a table carry a comment, for the marks drawn on it), `embed.rs` (sections of other notes shown in place), `format_bar.rs`, `mouse.rs`, `clipboard.rs`, `input.rs` (IME) |
| Vim mode | `logic/vim/` (pure: keys in, `EditOp`s out; its contract is in `docs/design.md`); the editor's side in `views/editor/vim/`: `keys.rs` (keys caught before the shortcuts), `apply.rs` (the operations carried out), `page.rs` (the note as Vim reads it, the block cursor). One `VimKeys` a window, owned by the editor that has the keys |
| what a keystroke costs | `views/editor/layout.rs` (`plan` redoes only the damaged lines) then `paint.rs`; the test `layout_reuse_matches_full_layout` checks every reuse against a full layout |
| the tree, recent notes, calendar | `views/nav.rs` (state), `shell/sidebar.rs` (drawing) |
| the command palette | `views/palette.rs`, `shell/palette_open.rs` |
| what the vault health page finds (broken links, orphans, conflict copies…) and its fixes | `logic/health.rs` (pure, unit-tested); the page: `shell/health.rs` |
| the size of the window | `logic/dock.rs` (`window=` in the `layout` file), `shell/window_size.rs` (when it is written, what the next window opens at) |
| the layouts named in a vault | `logic/layouts.rs` (format), `platform/config.rs` (`File::Layouts`), `shell/layouts.rs` |
| the links of the open note, both ways | `shell/linked.rs` (rows and drawing), `shell/lookups.rs` (read off the UI thread) |
| the preview of a link | `views/editor/aim.rs` (which link is pointed at), `shell/glance.rs` (when it shows, what it reads, the card) |
| splitting, merging and drawing a note | `views/editor/extract.rs`, `shell/joining.rs`; the merge itself: `store/relink/merge.rs` |
| what the vault's `.obsidian` settings change | `logic/obsidian.rs` (what they mean), `logic/moment.rs` (date formats), `platform/obsidian.rs` (the reading), `shell/habits.rs` and `views/editor/linking.rs` (what follows them) |
| the note a missing link creates | `shell/missing.rs`; its folder: `wiki::birthplace` |
| the vaults Stacks knows, and what each had on screen | `logic/vaults.rs` (formats), `platform/config.rs` (`File::Vaults`, `File::Session`: the `vaults` and `session-{id}` files), `shell/vaults.rs` |
| the list views (`.base`): which notes, the columns, the order | `crates/query` (`view.rs` runs a view, `columns.rs` what an id stands for); expressions in `logic/base/` |
| the list views: the table, its keys, its selection | `views/base/` (`load.rs` reads off the UI thread, `select.rs`, `typing.rs`, `cells.rs`, `render.rs`); opening them and writing the cells: `shell/bases.rs` |
| the CSV/TSV grid | `views/sheet/` (`disk.rs` loading and saving, `edit.rs`, `clipboard.rs`, `mouse.rs`, `render.rs`) |
| a shortcut | `shell/command_table.rs`, or a file of `shell/command_table/` for one subject (`library.rs`, `sync.rs`, `upkeep.rs`, `menu_bar.rs`) (one `CommandSpec`: action, label, icon, group, help, editable, keys, handler), `shell/keymap.rs` (`help_sections` layout), `ui/keys.rs` (how keys are read and shown; `keys::context`: the key-context names) |
| Stacks Sync | the engine in `crates/sync`, this computer's side in `crates/replica` (the command line `apps/sync` uses it too); the window only shows it: `shell/sync_*.rs`, `views/sync/`. What sync writes reaches open notes as any change made elsewhere (`take_outside`) |
| a key typed in a field (dots, no copy, wiped) | `Field::secret` in `views/field.rs`, `Line::secret` in `ui/line.rs` |
| a QR code | `ui/qr.rs` |
| the test of a feature | `shell/tests/` (`end_to_end/` is one session, one file per chapter) |
| the user guide | `book/src/` (an mdBook); `shortcuts.md` is written from `help_sections` by the test `shortcuts_page_is_current` |
| the MCP server (`stacks mcp`) | `crates/mcp/src/` (`lib.rs` the protocol, `notes.rs`, `draw.rs`, `guide.rs`, `tools/library.rs` for the library, through `crates/host`); `main` routes `mcp` before the window. A session over pipes is `tests/mcp.rs` |

## How the main parts work

- **Editor**: a custom text element drawn directly with GPUI's text system. Each line is classified
  (heading, list item, quote, code…) and shaped with its own size and style runs; the text itself is
  never transformed. The layout is redone only when the text, the width, the theme or the cursor
  change, and then only for the lines an edit touched (the others are kept and shifted). A table of
  more than 1,500 rows is laid out light, with cells shaped only near the screen. A test compares
  every reused layout with a full one on thousands of random edits.
- **Typing rules** (`logic/markdown/lists.rs`): pure functions decide what Enter and Tab do on a
  line and renumber the list around the cursor, unit-tested without any UI.
- **CSV and TSV** (`logic/table.rs`, `views/sheet/`): the file is decoded once and kept as text with
  one small index entry per row, so a million rows cost about 12 MB; fields are read on demand, and
  a row that was not edited is written back as it was. The grid builds only the cells on screen.
  Encoding and delimiter detection, parsing, writing and the copy and export formats are pure
  functions with unit tests.
- **Vault** (`store/index/`, `shell/indexing.rs`): an SQLite index of the vault, one database for each
  vault, in the cache folder of the system (`platform::config::cache_dir`); deleted, it is made again.
  At launch the lists show what it knew, then what changed since the last time is read. After that, only the files
  the system reports as changed are read (`store::watch`); the whole vault is also looked at on a slow timer,
  which becomes the only mechanism when watching is not possible. The window keeps the light lists in memory
  (`Note` without its text: name, tags, links, aliases, date). The text of the notes is read when a search,
  a replacement or the health page needs it, off the UI thread.
- **Connections**: the writer is locked for each refresh or rename, in the background; the reader answers the
  panels meanwhile. The library and the other copies of the app write in the same index: the lists are read
  again when its state is not the one they were made from (`Listed`), whoever wrote. Neither lock is held across an `await`, nor taken on the UI thread but to end a title's rename when
  a tab closes. A save waits only while a rename moves files (`VaultIndex::hold`; never ask
  for `write` with it in hand). A rename also waits for one of another process (`Index::renaming_alone`).
- **Saves**: a note is written only over the text it was read with (`vault::save`, `vault::rewrite`): the new file
  and the old one change places, and the old one is looked at (`store::fs::replace_if`, as `Vault::write_expecting`
  does). If another program saved in between, its text goes back, is merged, and the save starts again.
- **Palette**: name matches first (substring, ranked by position, then subsequence; ties keep the
  most recently opened note first), then notes whose text holds a word that begins with each
  word typed, from the index, off the UI thread (`Palette::set_found`).
- **Navigation** (`views/nav.rs`, `shell/sidebar.rs`): the tree is rebuilt from the paths of the
  indexed notes, and only the visible rows are drawn.
- **Graph** (`logic/graph.rs`, `views/graph.rs`): a force-directed layout computed off the UI thread when the links
  change, then drawn as plain lines and discs. Links to notes that do not exist yet are left out.
- **Diagrams** (`logic/diagram/`, `views/canvas/`, `logic/import.rs`): shapes and arrows are plain
  data; `Diagram::scene` lists what is drawn (paths with ink, dash and fill; text lines) and both the canvas and the SVG file paint that list; the file's `<metadata>`
  holds one line of source per element (escaped by `logic/xml.rs`).
- **Figures and SVG** (`ui/svg.rs`, `views/viewer.rs`): Mermaid diagrams and SVG files are laid out
  and rasterized off the UI thread, at most one at a time per figure, and the previous version stays
  on screen until the new one is ready; a figure never exceeds 8,192 pixels a side or 16 million
  pixels. The viewer draws tiles of 512 pixels and keeps the last 64; a picture (`Source::Raster`)
  is not tiled, the graphics card draws it whole.
- **Updates** (`platform/update.rs`, `platform/update/`): the latest release comes from the GitHub API
  through `curl`, at most once a day, off the UI thread, and so does the download. `update::prepare`
  checks the signed statement (`logic/release.rs`) and the sum, then copies the new `Stacks.app` beside
  the installed one; `Ready::install` exchanges the two in one step, when the app quits. A kill at any
  point leaves one whole app in place. Swapping from a disk image is tested on a real macOS by CI.
  `STACKS_RELEASES_API` points the check at a local `file://` release description, to try an update
  without publishing one: its files must be signed with a key of `packaging/update-keys.txt`.
- **Startup**: the last note is read before the first frame, so the window appears with its content.
  Icons are embedded in the binary. `stacks mcp` never reaches that: `main` runs `mcp::run(&args)` and
  leaves before the window, one JSON-RPC message at a time, stdout reserved for the protocol.
- **Agents**: the server keeps the vault's index and rereads it when the watcher signals a change.
  It writes with the same rules as the app (atomic save, trash, a taken name refused, links
  rewritten on rename). A diagram file is produced by `Diagram::to_svg` only.
- **Window**: on Linux Stacks draws its own title bar, shadow and resize edges (client-side
  decorations); on macOS and Windows the system does.

## Rules

- **Nothing is destroyed or overwritten on disk**: atomic writes (`vault::write`), a `.trash`
  folder, and a taken name is refused.
- **Interface text** always goes through `tr("English", "Français")`. The app and its tests run in English.
- **Pure first**: logic that can be a pure function lives in `logic/` and is unit-tested there;
  every user journey is tested end to end with simulated keystrokes (GPUI's test platform).
- **No new dependency** without asking: `Cargo.lock` descends from GPUI's own: add one at a time, never a global update.
- **A diagram file never loses what it says**: its source starts with `version N` (`diagram::VERSION`).
  A line this version cannot read is kept and written back; a file of a higher (or unreadable)
  version is not a diagram for this build (`Diagram::from_svg` is `None`, `Diagram::newer` is true)
  and opens read-only in the viewer. New data of an element goes on a **line of its own, keyed by
  the element's id**, never in a new column: the text is last on `shape` and `link` lines, so an
  older reader would take a new column for text. Bump `VERSION` whenever the meaning of a line changes.
  A file is written with the **lowest** version that can say what it holds (`Diagram::needed`), so a
  diagram that uses nothing new still opens in the builds before. What changes how an existing text
  reads (styled text, `rich`) is a line of its own that a diagram made before does not have: its
  texts keep their stars until the user asks.
