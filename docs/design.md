# Stacks: design

Stacks is a desktop app for a personal knowledge vault: Markdown notes plus a research library, in plain files. It grows out of three existing projects by the same author and one borrowed base:

- [obsidian-stacks](https://github.com/jag3773/obsidian-stacks): a research library as an Obsidian plugin. Stacks the app ports its whole feature set.
- [obsidian-rga-search](https://github.com/jag3773/obsidian-rga-search): search inside PDFs and other documents.
- [parabloom](https://github.com/jag3773/parabloom): expands PDF highlights to whole paragraphs.
- [Bref](https://github.com/alarboulletmarin/bref): an MIT-licensed note app in Rust on GPUI. Stacks starts as a fork of it.

Status on 2026-12-24: design approved by the owner; nothing is built. The build plan for the first build is [plans/2026-12-24-first-build.md](plans/2026-12-24-first-build.md).

Each claim that matters carries a label: **verified** (read or measured on 2026-12-24), **inferred** (reasoned from stated evidence) or **unverified** (the spike in phase 0 settles it).

## 1. Intent

The owner runs a large vault in Obsidian with a set of plugins, three of them his own. He wants one app in their place that:

- opens the vault as it is and keeps files as the only source of truth;
- stays fast with tens of thousands of notes and thousands of PDFs, which is the reason for Rust and GPUI;
- carries the Stacks library natively;
- later syncs across devices and offers a light phone app for lookup and adding.

Forking Bref gives the project a working GPUI note app on day one.

## 2. Scope

### First build (this hand-off)

1. **The base app.** Bref's note app, restructured into a workspace, with a persistent index, the safety tests in section 9, and the Obsidian core features in section 6.
2. **The library.** Every feature of the Stacks plugin, in Rust.

### Later phases (each gets its own plan)

| Phase | Work |
|---|---|
| Documents | Built-in PDF viewer, in-app highlighting. Search inside documents with page numbers and a Parabloom command are [built](proposals/2027-01-01-document-search.md) |
| Plugin parity | Weekly, quarterly and yearly notes; calendar week rows; task queries; Obsidian Kanban format; Excalidraw and canvas viewing |
| Sync | An encrypted log in a bucket of the owner's, the desktop client and `stacks-sync` (started 2027-01-01, [proposal](proposals/2027-01-01-sync.md)) |
| Mobile | A light app: search, read, capture, add a source, tasks |
| Cutover | The owner retires Obsidian |

Bref's own calendar (daily notes) and kanban ship in the first build as Bref has them. Their extensions to match Obsidian plugins come in the plugin-parity phase.

### Goals

1. Open an existing Obsidian vault with no conversion.
2. Run beside Obsidian. Either app can open the vault on any day until cutover.
3. Meet the speed budgets in section 5.
4. Pass the Stacks plugin's unit tests, ported to Rust.
5. Keep AI agents productive in the codebase through [AGENTS.md](../AGENTS.md).

### Non-goals

- A plugin system or theme marketplace.
- Windows and Linux releases in the first build. The code stays portable and CI builds on Linux; macOS ships first.
- A built-in PDF viewer in the first build. PDFs open in the system viewer, as in Bref.
- Editing Excalidraw drawings or Obsidian canvases, in any phase. A later phase shows them.

### Anti-goals

- A database that owns the notes. Delete every index and the vault is still complete.
- A change to any file Obsidian reads or writes under `.obsidian/`.
- A changed byte in a note the user did not edit.
- Two owners for one automation. On a vault where the Stacks plugin is active, the app's inbox filing, tablet watcher and extract-on-return stay off until the owner switches them on.
- Two real-time syncs writing one vault copy. Git beside sync, for history and backup, is supported.
- Copyleft code linked into the binary. All code here is MIT.

## 3. Constraints

The reference vault, measured on 2026-12-24 (verified):

| Fact | Value |
|---|---|
| Notes | 21,269 Markdown files |
| PDFs | 3,405 |
| Size | 40 GB, of which notes are about 320 MB |
| Reference notes | one per source, named by citekey, with the PDF beside it in a separate attachments folder |
| `.base` files | 2, one of them the library view |
| Vim mode | on, with two `nmap` lines and one `set` in `.obsidian.vimrc` |
| Sync today | Obsidian Sync, plus a git backup of the notes |
| Tablet reading | a reading app that syncs a folder; the plugin's round trip sends PDFs out and brings highlights back |

The builder does not get this vault. Benchmarks and tests run on a synthetic vault of the same shape (plan, task 6). The owner runs acceptance on the real one.

**Bref** (verified in its repository): MIT, one crate, about 3.6 MB of Rust in 216 files, layered as `logic`, `platform`, `ui`, `views`, `shell`, `mcp`, with a test that fails when a layer imports upward. Its `logic` and `platform` layers carry no GPUI dependency, by its own architecture doc. It pins GPUI 0.2.2. The fork point is tag `v0.4.9`, commit `747655a9f4dedddec7aba1e1686d266f08556909`.

**GPUI** (verified in `zed-industries/gpui`, version 0.3.0 of 2026-12-09, Apache-2.0): runs on macOS, Windows, Linux and FreeBSD, and in the browser through WebAssembly. iOS is experimental. It has no Android backend.

## 4. Approaches

| | A. GPUI desktop, light mobile later (chosen) | B. One Tauri codebase | C. Flutter |
|---|---|---|---|
| Desktop speed | Bref's: about 1 ms a keystroke by its own figures (unverified here) | A web view, about Obsidian's speed | Fast drawing, weak text editor |
| Head start | A working note app | The plugin's TypeScript reused | None |
| Library | Ported to Rust | Reused nearly as is | Rewritten |
| Mobile | A second, small interface | The same interface | The same interface |

The owner chose A: he asked for GPUI and the fastest Rust setup, and cut the phone app down to lookup and adding. That cut removed B's main advantage, one interface for a full mobile app. A costs a port of the plugin's 14,400 lines of TypeScript. C reuses nothing and has no editor comparable to Bref's.

## 5. Speed

The index is a cache; files are the truth. Four rules produce the speed:

1. **Persistent index.** The `store` crate keeps links, tags, properties, tasks and file fingerprints in SQLite, in the operating system's cache folder, outside the vault. Launch reads the index and compares fingerprints. It does not reparse every note.
2. **Incremental updates.** A file watcher feeds changed paths to the indexer. A slow timer catches what the watcher misses, as Bref does today.
3. **Nothing heavy on the interface thread.** Parsing, search, PDF work and network calls run on background threads.
4. **Draw only what shows.** Lists and the library view build the rows on screen.

**Budgets** on an Apple-silicon Mac with a 21,000-note vault. These are targets, not measurements; phase 0 records real numbers. CI does not hold them: its shared runners are too uneven for budgets of a few milliseconds, and the benchmarks need long release builds. `make bench` is run by hand before review ([AGENTS.md](../AGENTS.md), section 6); it prints the times, to compare with this table.

| Action | Budget |
|---|---|
| Launch to first frame with the last note shown | 150 ms |
| Keystroke in a 5,000-line note, 99th percentile | 2 ms |
| Quick switcher results over 21,000 notes | 16 ms |
| Vault text search, first results | 50 ms |
| Launch-time change scan of the vault | 1 s |
| Library view over 3,000 references, one scroll frame | 8 ms |

**Build setup.** Release profile with fat LTO and one codegen unit, as Bref has. Small crates so a change recompiles little. The allocator and thread-pool library are the builder's choice.

## 6. The base app

The first build covers the Obsidian core features the owner has switched on. Phase 0 audits each against Bref at the fork point and records the result in `docs/parity.md`; phase 2 closes the gaps.

| Feature | Expected in first build | Source |
|---|---|---|
| Editor with live styling, tabs, panes, command palette | Yes | Bref |
| File tree, quick switcher, vault search and replace | Yes | Bref |
| Wikilinks, backlinks, outgoing links, embeds, tags, outline, graph | Yes | Bref; audit outgoing links |
| Hover preview of a link | Yes | Audit |
| Properties (YAML front matter): read, edit, never reformat untouched keys | Yes | Bref reads; editing is new |
| Templates | Yes, Bref's placeholders | Bref |
| Vim mode | Yes | New |
| List view of a `.base` file | Yes, for the shape the plugin's `bases.ts` reads | New, on Bref's list pages |
| Trash and recovery of a deleted note | Yes | Bref |
| Word count, random note | Yes | Audit |
| Split and merge notes (Obsidian's note composer) | Yes | Audit |
| Saved window layouts | Yes | Bref saves one layout; audit |
| Agents (MCP server) | Yes, with library tools added | Bref, extended |
| Daily-note calendar, kanban | As Bref ships them | Bref |
| Git backup on demand | As Bref ships it | Bref |

**Vim mode** is a modal layer over the editor: normal, insert and visual modes; counts; the common motions, operators and text objects; `.` repeat; registers including the system clipboard; `/` search; and `nmap` plus `set clipboard` read from `.obsidian.vimrc`. The plan lists the exact keys.

## 7. The library

**Contract.** The plugin's data model becomes a written format, `docs/library-format.md`: one note per reference, metadata in properties, files beside it. The Rust `library` crate and the plugin both honour it, so a vault moves between the two freely.

Rules carried over from the plugin without change:

- The app fills empty properties and never overwrites a value the user typed.
- The note body belongs to the user. The app rewrites only the text between `<!-- stacks:annotations:start -->` and `<!-- stacks:annotations:end -->`.
- Folders, property names, statuses and the citekey pattern are settings. This vault's values are not hard coded.

**Settings.** The app keeps its own file, `.stacks/library.json`, with the same schema as the plugin's `data.json`. On first run it copies the plugin's values when they exist. It never writes the plugin's file.

**Acceptance.** The plugin's unit tests (7,900 lines in 32 files) are ported with the code, module by module. Its end-to-end scenarios, which drive Obsidian, are rewritten as journeys in the app's own end-to-end suite.

**Extraction parity.** On the same PDF the app writes the annotations section the plugin writes, block IDs included, so links into highlights survive and the two tools never rewrite each other's output.

**PDF engine.** PDFium (BSD-style licence) through the `pdfium-render` crate (unverified: phase 0 checks that it reads highlights, their colours, notes and quad points). The first build uses it to read identifiers from a PDF's first pages and to extract annotations. MuPDF is ruled out because it is AGPL.

**Parabloom** comes with the app, as a separate program. The app runs it on the PDF of a source with **Expand highlights to whole paragraphs**, or as the optional pre-extraction command, the way the plugin does. Parabloom links MuPDF, so it is not linked into Stacks ([exception](exceptions.md)).

**Citations.** citeproc-js, the plugin's own CSL processor, runs in QuickJS, so both write the same text. Phase 0 tried `hayagriva`, whose output differs.

## 8. Architecture

One Cargo workspace. A crate cannot import what its `Cargo.toml` does not grant, so the compiler enforces the layering.

```
apps/desktop      GPUI window: shell, views, ui, command table   (from Bref shell/, views/, ui/)
crates/mcp        agent server over stdio                         (from Bref mcp/)
──────────────────────────────────────────────────────────────────
crates/host       the library's doors to the real computer: vault, index, network, PDFium, tablet folder
──────────────────────────────────────────────────────────────────
crates/library    the Stacks library: lookup, citekeys, inbox, importers, citations, health
crates/query      list views and .base reading
──────────────────────────────────────────────────────────────────
crates/pdf        PDFium: text of first pages, annotations        (desktop only)
crates/store      the only writer of vault files and of the index
crates/platform   processes, git, network, OS services, no GPUI   (from Bref platform/)
──────────────────────────────────────────────────────────────────
crates/logic      pure functions: Markdown, wikilinks, front matter, dates, merge, vim
                                                                   (from Bref logic/)
```

A crate uses only crates in a tier below it. `logic` touches no disk, network or window.

**Kept open for mobile.** `logic` and `library` compile for `wasm32-unknown-unknown` with default features off; CI checks this from phase 1. `library` reaches the outside world through three traits: `Vault` (notes and files), `Http` (lookups) and `Host` (folders outside the vault, external commands). It reaches `pdf` behind a Cargo feature. `crates/sync` follows the same pattern, with `crates/replica` for a computer's side of it: a phone will have doors of its own and the same engine. Later phases add `crates/search` and `apps/mobile`.

**One host for two programs.** `crates/host` implements those traits on a real computer, and its `Shelf` opens a vault folder and gives the library ready to use. The app and the agent server both use it, so neither has its own way of writing a note or of asking a server. It has no GPUI. The index of an open vault, `host::VaultIndex`, is made to be shared: the app's lists and the library ask the same one, and each write of the library is in it when the call returns.

**The fork.** Bref's history is imported at `v0.4.9` so blame and cherry-picks work. Upstream is not merged after that; a later Bref fix arrives as a hand-picked commit. `NOTICE.md` credits Bref and carries its licence.

## 9. Safety

Four tests guard the vault from the first week:

| Test | Asserts |
|---|---|
| Round trip | Open and save every note of a fixture vault with no edits; no file changes by a byte |
| Kill during save | A process killed mid-write leaves the old text or the new text, never a mix |
| Index rebuild | Delete the index, rebuild it, and every query returns the same rows |
| Hands off `.obsidian` | A full session writes nothing under `.obsidian/` |

Every write to the vault goes through `store`, which writes a temporary file and renames it. A file changed on disk while open with unsaved edits is merged three ways; when the same lines changed, both versions are kept, the other one beside the note as a conflict copy. Bref already works this way.

## 10. Later phases in brief

These are decisions already made, recorded so the first build does not block them.

- **Document search.** At index time the app extracts each PDF's text by page into a full-text index keyed by content hash. RGA Search's tests define the behaviour: phrases across line breaks, words hyphenated at a line end, straight quotes matching curly ones.
- **Sync.** A bucket of the user's own (Cloudflare R2, or any S3-compatible service) holding an ordered change log and the files' contents; there is no service of ours. Clients encrypt contents and paths before upload, against a quantum computer too. Desktops hold everything; a phone holds notes and fetches attachments on demand. Desktops upload each document's extracted text as its own item so a phone can search inside PDFs it does not hold. Conflicts follow the rule in section 9. The old sync stays the only writer of the live vault until cutover.
- **Mobile.** Five screens: search, read with light edits, capture, add a source, tasks. GPUI has no Android backend, so a spike tests GPUI's browser build on a phone; if it fails, mobile is a small app in another toolkit over the same `logic` and `library` crates.

## 11. Phases of the first build

| Phase | Work | Done when | Estimate |
|---|---|---|---|
| 0. Spike | Build Bref; measure section 5 on a synthetic vault; try GPUI 0.3; check PDFium and the CSL processor; audit section 6 | A written go or no-go with numbers | 1 week |
| 1. Foundation | Import the fork, split into crates, harness and CI, persistent index, the four safety tests, benchmarks | The app opens a vault read-write and the safety tests pass | 2 weeks |
| 2. Base app | Close the parity gaps; vim mode; `.base` list view; property editing | The owner works a day in it on a copy of his vault | 2 weeks |
| 3. Library | The plugin's modules and tests, ported; desktop commands and views; MCP tools | The ported suite passes and extraction matches the plugin | 3 to 4 weeks |
| 4. Acceptance | The owner's checklist on his vault; fixes; user guide; release `v0.1.0` | The owner files a week of sources with the plugin's automations off | 1 week |

**First build: 9 to 10 weeks.** Later phases add about 11 to 12. Both figures are inferred from the pace of the plugin's development (19 days and 153 commits for 14,400 lines plus tests, one person working with an AI agent). A different builder will move at a different pace.

**If the spike fails.** GPUI 0.3 breaking Bref beyond a week's repair means staying on 0.2.2. Keystrokes above budget on the synthetic vault, or PDFium unable to read highlights, goes back to the owner with the numbers before phase 1 starts.

## 12. Risks

| Risk | Handling |
|---|---|
| Bref is young and has one author | Fork at a tag; the safety tests guard the vault; no upstream merges |
| A new editor damages notes | Phases 0 to 3 run on copies; the owner's git backup stays on |
| GPUI's API changes between releases | Pin the version; upgrade one release at a time, on purpose |
| Vim mode grows without limit | The plan fixes the key list; anything else is a later proposal |
| PDFium reads annotations differently from PDF.js | Parity fixtures in phase 0; differences recorded before the port starts |
| CSL output differs from citeproc-js | Phase 0 comparison; fall back to running citeproc-js in an embedded JavaScript engine |
| Lookup services change or fail | Recorded fixtures in tests; every call has a timeout; a failed lookup still files the source |

## 13. Assumptions the owner has not confirmed

1. The phone and tablet are Android.
2. The plugin stays maintained beside the app, sharing the format contract and nothing else.
3. The owner's other Obsidian plugins (maps, charts, slides, text to speech, mind map, timeline) are not carried over.
4. All his computers are Macs.
5. Sync encrypts on the client. Confirmed on 2027-01-01.

## 14. Left to the builder

The SQLite schema, the allocator, the thread-pool library, internal module names inside a crate, and the order of modules within phase 3 where the plan does not fix it.
