# Stacks First Build Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship `v0.1.0` of Stacks for macOS: Bref's note app restructured into a workspace with a persistent index and vim mode, plus the whole feature set of the obsidian-stacks plugin in Rust.

**Architecture:** A hard fork of Bref at `v0.4.9`, split into a Cargo workspace whose crate graph enforces the layering. Vault files stay the source of truth; a disposable SQLite index makes launch and queries fast. The library is a port of the plugin's TypeScript, module by module, with its unit tests.

**Tech Stack:** Rust (stable, pinned), GPUI, SQLite (`rusqlite`, bundled), PDFium (`pdfium-render`), a CSL processor (`hayagriva`, pending task 3), `cargo-nextest`, `cargo-deny`.

**Spec:** [docs/design.md](../design.md). Read it and [AGENTS.md](../../AGENTS.md) before task 1. Where this plan and AGENTS.md disagree, AGENTS.md wins; say so and open a proposal.

## Global Constraints

- All code is MIT. No GPL, LGPL or AGPL dependency. MuPDF is ruled out.
- Fork point: Bref tag `v0.4.9`, commit `747655a9f4dedddec7aba1e1686d266f08556909`.
- Nothing writes under `.obsidian/`. A note the user did not edit keeps every byte.
- Every vault write goes through `crates/store`, atomically.
- The index lives in the OS cache folder (`~/Library/Caches/stacks/<vault-id>/` on macOS), never in the vault.
- `crates/logic` and `crates/library` pass `cargo check --target wasm32-unknown-unknown --no-default-features`.
- Tests make zero real network calls and need no display.
- Interface text goes through `tr("English", "Français")`.
- No personal data in the repository. Fixtures use invented or public-domain content.
- Speed budgets (design section 5), on an Apple-silicon Mac with the synthetic vault from task 6: launch to first frame 150 ms; keystroke in a 5,000-line note 2 ms at the 99th percentile; quick switcher 16 ms; vault search first results 50 ms; launch-time scan 1 s; library view scroll frame 8 ms over 3,000 references.
- Annotation markers, exact: `<!-- stacks:annotations:start -->` and `<!-- stacks:annotations:end -->`.
- The app fills empty properties and never overwrites a value the user typed.
- macOS ships first. CI also builds and tests on Linux.

## Review Focus

Five conditions the design implies and a person will hit. Each has a test in the task named.

1. **A note changes on disk while open with unsaved edits** (Obsidian, Obsidian Sync or git wrote it). Expected: a three-way merge; when the same lines changed, both versions survive, one as a conflict copy. Test in task 7.
2. **Odd front matter**: CRLF line endings, tabs, comments, duplicate keys, a BOM, no closing `---`. Expected: reading never fails the note; editing one key leaves every other byte alone; an unparseable block is left untouched and reported. Test in task 9.
3. **A lookup service is down, slow, or answers with HTML or broken JSON.** Expected: no hang past the timeout; the source is still filed with what is known; the failure is shown. Test in task 13.
4. **Name collisions on a case-insensitive disk**: a citekey rename to a name that differs only by case or Unicode normalization from an existing file. Expected: refused, nothing overwritten, a suffixed citekey chosen. Test in task 14.
5. **A corrupt, encrypted or enormous PDF in the inbox.** Expected: that file is skipped with a message and the rest of the inbox is filed. Test in task 15.

---

## Phase 0: Spike (1 week)

Work on a branch named `spike`. Nothing from it merges except the two documents in task 4.

### Task 1: Build and measure Bref

**Files:**
- Create: `docs/spike-report.md` (on the `spike` branch, merged in task 4)

- [ ] **Step 1: Build.** Clone `https://github.com/alarboulletmarin/bref`, check out `v0.4.9`, run `cargo build --release --locked` and `cargo test --locked` on macOS. Record toolchain version, build time, and test count. Expected: all tests pass.
- [ ] **Step 2: Run Bref's benchmarks.** `cargo test --release --locked -- --ignored --nocapture` with a vault of 21,000 notes (each benchmark's doc comment names its environment variables). Record the figures.
- [ ] **Step 3: Measure the six budgets** in Global Constraints by hand or with a small harness, against a generated folder of 21,000 notes that includes one 5,000-line note. Record each number beside its budget.
- [ ] **Step 4: Open an Obsidian vault.** Use a public sample vault or a generated one with `.obsidian/`, wikilinks, embeds, tags and YAML front matter. Record anything that renders wrong, and run `git status` after a session to confirm Bref wrote nothing unasked.

### Task 2: GPUI 0.3 trial

- [ ] **Step 1:** On the spike branch, change `gpui = "0.2.2"` to the current 0.3 release, add `gpui_platform`, and fix compile errors for at most two working days.
- [ ] **Step 2:** Record the outcome in `docs/spike-report.md`: the version reached, the number of files changed, test results, and a recommendation. Decision rule: if the suite passes inside two days, phase 1 starts on 0.3; otherwise phase 1 stays on 0.2.2 and the upgrade becomes a later proposal.

### Task 3: PDFium and CSL checks

**Files:**
- Create: `spike/pdf-check/` and `spike/csl-check/` (throwaway crates on the spike branch)
- Create: `crates/pdf/tests/fixtures/*.pdf` and `*.expected.md` (kept; merged in task 4)

- [ ] **Step 1: Make three fixture PDFs** from public-domain text: one highlighted in macOS Preview, one in an Android reading app, one with notes, several colours, and a highlight that spans a page break.
- [ ] **Step 2: Produce the expected output.** Run the obsidian-stacks plugin on each fixture in a scratch Obsidian vault and save the annotations section it writes as `<name>.expected.md`.
- [ ] **Step 3: Read them with `pdfium-render`.** Print each highlight's page, quad points, colour, note text and the text under the quads. Record every difference from what the plugin's `src/annotations.ts` receives from PDF.js.
- [ ] **Step 4: CSL.** With `hayagriva`, render the references used in the plugin's `test/citation.test.ts` and `test/bibliography.test.ts` in Chicago author-date, using the plugin's bundled `src/csl/chicago-author-date.csl`. Record how many outputs match the tests' expected strings exactly.
- [ ] **Step 5: Decide.** Decision rules, written into the report: PDFium passes if it yields quads, colour, note and page for every highlight. CSL passes if every expected string matches; otherwise list the mismatches and choose between fixing them upstream of `hayagriva` and embedding citeproc-js through a JavaScript engine crate with an allowed licence.

### Task 4: Parity audit and go or no-go

**Files:**
- Create: `docs/parity.md`
- Create: `docs/spike-report.md` (final)

- [ ] **Step 1: Audit.** For each row of the table in design section 6, test Bref `v0.4.9` and write one line in `docs/parity.md`: the feature, `has`, `partial` or `missing`, and what is missing. Add rows for anything an Obsidian user would hit in the first hour that the table lacks.
- [ ] **Step 2: Write the verdict** at the top of `docs/spike-report.md`: go or no-go, the six measured numbers, the GPUI version, the PDF and CSL decisions.
- [ ] **Step 3: Stop for the owner.** The design names three failures that return the decision to him: keystroke latency above budget, PDFium unable to read highlights, GPUI 0.3 needing more than a week. Phase 1 starts after he reads the report.
- [ ] **Step 4: Commit** the two documents and the PDF fixtures to `main`. Delete nothing on the spike branch.

---

## Phase 1: Foundation (2 weeks)

### Task 5: Import the fork and stand up the harness

**Files:**
- Create: `Makefile`, `rust-toolchain.toml`, `deny.toml`, `clippy.toml`, `.github/workflows/ci.yml`
- Modify: `NOTICE.md`, `README.md`, `Cargo.toml` (package name, binary name)

- [ ] **Step 1: Import Bref with its history.** `git remote add bref https://github.com/alarboulletmarin/bref`, fetch the tag, and merge commit `747655a9…` with `--allow-unrelated-histories`. Keep this repository's `README.md`, `AGENTS.md`, `CLAUDE.md`, `LICENSE` and `docs/`; move Bref's `README.md` to `docs/bref/README.md` and its `LICENSE` to `LICENSE-BREF`.
- [ ] **Step 2: Rename.** Package and binary `stacks`; app name "Stacks"; config folder `stacks`; bundle identifier of the builder's choice. `bref mcp` becomes `stacks mcp`. Remove Bref's packaging for Arch, its updater's release URL and its website from the build. Expected: `cargo test --locked` passes as before.
- [ ] **Step 3: `Makefile`.** Targets, exact: `check` runs `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo deny check`, and the wasm check from Global Constraints (once task 6 creates the crates); `test` runs `cargo nextest run --workspace --locked`; `bench` runs the ignored benchmarks in release mode.
- [ ] **Step 4: Lint baseline.** Code inherited from Bref that fails `clippy -D warnings` gets one `#![allow(...)]` list at the top of `apps/desktop/src/main.rs`, recorded as the first entry in `docs/exceptions.md`. New crates carry no allows.
- [ ] **Step 5: `deny.toml`.** Allow MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0, MPL-2.0. Deny everything else. Run `cargo deny check`; resolve or record what it reports.
- [ ] **Step 6: CI.** One workflow, two jobs (macOS, Linux), each running `make check` and `make test`. Expected: green on `main`.
- [ ] **Step 7: Commit.** `build: import Bref v0.4.9 and add the harness`.

### Task 6: Split into the workspace

**Files:**
- Create: `crates/logic/`, `crates/platform/`, `crates/store/`, `crates/mcp/`, `apps/desktop/`, `xtask/`
- Modify: workspace `Cargo.toml`; every moved file's `use` paths
- Move: `src/logic/` → `crates/logic/src/`; `src/platform/vault.rs` → `crates/store/src/vault.rs`; the rest of `src/platform/` → `crates/platform/src/`; `src/mcp/` → `crates/mcp/src/`; `src/ui/`, `src/views/`, `src/shell/`, `src/main.rs`, `src/lang.rs`, `src/actions.rs` → `apps/desktop/src/`

**Interfaces:**
- Produces: `store::Vault` (below), `store::VaultPath`, and the crate graph of design section 8.

```rust
// crates/store/src/vault.rs
pub struct VaultPath(String); // vault-relative, '/' separators, NFC-normalized
impl VaultPath { pub fn new(s: &str) -> Result<VaultPath, StoreError>; pub fn as_str(&self) -> &str; }

pub struct Vault { /* root */ }
impl Vault {
    pub fn open(root: &std::path::Path) -> Result<Vault, StoreError>;
    pub fn read(&self, p: &VaultPath) -> Result<Vec<u8>, StoreError>;
    pub fn write(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), StoreError>;   // atomic replace
    pub fn create(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), StoreError>;  // Err(NameTaken) if it exists
    pub fn rename(&self, from: &VaultPath, to: &VaultPath) -> Result<(), StoreError>; // Err(NameTaken)
    pub fn trash(&self, p: &VaultPath) -> Result<(), StoreError>;
    pub fn list(&self, folder: &VaultPath) -> Result<Vec<VaultPath>, StoreError>;
}
```

- [ ] **Step 1: Write the failing graph test** in `xtask/tests/graph.rs`: parse `cargo metadata` and assert `logic` has no dependency on `gpui`, `store`, `platform` or `rusqlite`; `store` and `platform` have none on `gpui`; nothing under `crates/` depends on `apps/desktop`.
- [ ] **Step 2: Move the files** as listed, one crate per commit, fixing imports. `Vault` wraps the functions Bref's `platform/vault.rs` already has (`vault::write` is its atomic write); do not rewrite them.
- [ ] **Step 3: Keep Bref's layer test.** `layers_only_depend_downwards` now covers `ui`, `views` and `shell` inside `apps/desktop`. Update its paths; do not weaken it.
- [ ] **Step 4: Add the `disallowed_methods` list** to `clippy.toml` for `std::fs::write`, `std::fs::rename`, `std::fs::remove_file`, `std::fs::remove_dir_all` and `File::create`, with `crates/store` and `crates/platform` exempt through crate-level allows.
- [ ] **Step 5: Add the wasm check** for `logic` to `make check`. A `logic` module that cannot build for `wasm32` (one that asks the OS for the local date, say) moves to `crates/platform`; list each move in the commit message.
- [ ] **Step 6: `xtask make-vault`.** `cargo xtask make-vault --notes 21000 --refs 3000 --seed 1 <dir>` writes a deterministic vault: invented text, about eight wikilinks a note, tags, YAML front matter, one 5,000-line note, 3,000 reference notes in the shape of `docs/library-format.md` (task 11 defines it; until then use the property list in the plugin's `PLAN.md` section 3), one `.base` file, 20 notes with CRLF endings, and an `.obsidian/` folder.
- [ ] **Step 7: Run** `make check && make test`. Expected: green, with Bref's suite still passing.
- [ ] **Step 8: Commit** per crate, then `refactor: split into the workspace`.

### Task 7: The four safety tests

**Files:**
- Create: `crates/store/tests/roundtrip.rs`, `crates/store/tests/kill.rs`, `apps/desktop/src/shell/tests/safety.rs`
- Create: `crates/store/tests/fixtures/vault/` (hand-made, about 40 notes)

- [ ] **Step 1: Build the fixture vault.** Include: LF and CRLF notes, a BOM, trailing spaces, tabs, a note with no final newline, front matter with comments and odd key order, an empty note, file names with spaces, accents in NFC and NFD, and a 2 MB note.
- [ ] **Step 2: `roundtrip_changes_no_byte`.** For each fixture note: load it through the editor's load path, save it through `Vault::write` with no edit, and assert the bytes equal the original.
- [ ] **Step 3: `kill_during_write_leaves_old_or_new`.** Spawn a child process that writes a 2 MB note in a loop through `Vault::write`; kill it at 200 random moments; after each kill assert the file equals the old content or the new content.
- [ ] **Step 4: `session_writes_nothing_under_dot_obsidian`.** In the end-to-end suite, run a session (open, edit, rename, search, close) on a copy of the fixture vault and assert `.obsidian/` is byte-identical afterwards.
- [ ] **Step 5 (Review Focus 1): `outside_change_merges_or_keeps_both`.** With a note open and edited, rewrite the file on disk. Case A, different lines: assert the buffer holds both changes. Case B, same line: assert the note keeps the local version and a file named `<note> (conflict <date> <host>).md` holds the other.
- [ ] **Step 6: Run and fix.** Any failure here is a defect in inherited code; fix it in `store` or the editor's load path before going on.
- [ ] **Step 7: Commit.** `test: guard the vault with round-trip, kill, merge and hands-off tests`.

### Task 8: The persistent index

**Files:**
- Create: `crates/store/src/index/mod.rs`, `crates/store/src/index/scan.rs`, `crates/store/src/index/read.rs`, `crates/store/migrations/0001_init.sql`
- Test: `crates/store/tests/index.rs`
- Modify: the launch path in `apps/desktop/src/shell/library.rs`

**Interfaces:**
- Consumes: `store::Vault`, `logic::markdown` (links, tags, front matter).
- Produces, in `crates/logic/src/markdown/front.rs` (task 9 adds the editing functions):

```rust
pub enum PropertyValue { Text(String), Number(f64), Bool(bool), List(Vec<String>), Null }
pub fn get_property(note: &str, key: &str) -> Option<PropertyValue>;
pub fn properties(note: &str) -> Vec<(String, PropertyValue)>;
```

- Produces, in `crates/store`:

```rust
pub struct Index { /* sqlite connection */ }
pub struct RefreshStats { pub scanned: u64, pub reparsed: u64, pub removed: u64 }
impl Index {
    pub fn open(vault: &Vault, cache_dir: &std::path::Path) -> Result<Index, StoreError>;
    pub fn refresh(&mut self) -> Result<RefreshStats, StoreError>;  // fingerprint compare, reparse changes
    pub fn rebuild(&mut self) -> Result<RefreshStats, StoreError>;  // drop everything, reparse all
    pub fn apply(&mut self, changed: &[VaultPath]) -> Result<(), StoreError>; // from the watcher
    pub fn note(&self, p: &VaultPath) -> Option<NoteRow>;
    pub fn backlinks(&self, p: &VaultPath) -> Vec<LinkRow>;
    pub fn outgoing(&self, p: &VaultPath) -> Vec<LinkRow>;
    pub fn with_property(&self, key: &str) -> Vec<(VaultPath, logic::front::PropertyValue)>;
    pub fn in_folder(&self, folder: &VaultPath) -> Vec<VaultPath>;
    pub fn dump(&self) -> String; // every table, sorted, as text
}
```

A fingerprint is file size plus modification time in nanoseconds. When either differs, the indexer hashes the content and reparses only if the hash changed.

- [ ] **Step 1: Failing tests.** `rebuild_equals_refresh`: index the fixture vault, take `dump()`, call `rebuild()`, assert `dump()` is identical. `refresh_reparses_only_changed`: touch 3 of 40 notes, assert `reparsed == 3`. `deleted_index_rebuilds`: delete the cache folder, `open` again, assert `dump()` matches. `corrupt_index_rebuilds`: overwrite the database file with random bytes, assert `open` succeeds and `dump()` matches.
- [ ] **Step 2: Implement** `open`, `rebuild`, `refresh`, `apply` and the readers. Parsing reuses `logic::markdown`; the index adds no parser of its own.
- [ ] **Step 3: Wire launch.** The shell loads note list, links and tags from `Index` after `refresh()`, on a background thread, in place of parsing every file. The watcher calls `apply`.
- [ ] **Step 4: Benchmark.** Add `launch_scan_21k`, `launch_first_frame`, `quick_switcher_21k` and `vault_search_first_results` to the ignored benchmarks, run on the task 6 vault. Expected: scan under 1 s warm, first frame under 150 ms, switcher under 16 ms, search under 50 ms. In CI the same benchmarks fail only above twice the budget, since hosted runners are slower than the target Mac.
- [ ] **Step 5: Commit.** `feat(store): persistent index with fingerprint refresh`.

---

## Phase 2: Base app (2 weeks)

### Task 9: Property editing

**Files:**
- Modify: `crates/logic/src/markdown/front.rs`
- Test: same file

**Interfaces:**
- Consumes: `PropertyValue` and `get_property` from task 8.
- Produces:

```rust
pub fn set_property(note: &str, key: &str, value: &PropertyValue) -> String;
pub fn remove_property(note: &str, key: &str) -> String;
pub fn front_matter_problem(note: &str) -> Option<String>; // Some(reason) when the block cannot be edited safely
```

- [ ] **Step 1: Failing tests.** `set_changes_only_its_key`: on a note with comments, odd order and CRLF, set one key and assert every other byte is unchanged. `set_adds_block_when_absent`. `set_appends_new_key_at_end`. `list_keeps_block_style` and `list_keeps_flow_style`.
- [ ] **Step 2 (Review Focus 2): Failing tests** `duplicate_keys_reported_not_edited`, `unclosed_block_reported_not_edited`, `bom_and_tabs_survive`: `front_matter_problem` returns a reason and `set_property` returns the note unchanged.
- [ ] **Step 3: Implement** as a line-level edit of the YAML block. Do not parse and re-serialize the whole block.
- [ ] **Step 4: Editor surface.** A properties panel for the open note with one row a key, editing through these functions. Template: a view (AGENTS.md rule 1).
- [ ] **Step 5: Run** `make check && make test`; commit `feat(logic): minimal-diff property editing`.

### Task 10: Vim mode

**Files:**
- Create: `crates/logic/src/vim/mod.rs`, `state.rs`, `motions.rs`, `operators.rs`, `objects.rs`, `vimrc.rs`
- Modify: `apps/desktop/src/views/editor/input.rs` (route keys when vim is on); settings (a `vim` switch, off by default)
- Test: unit tests in each `logic/vim` file; a chapter `vim.rs` in the end-to-end suite

**Interfaces:**
- Produces:

```rust
pub enum Mode { Normal, Insert, Visual, VisualLine }
pub struct VimState { /* mode, pending count and operator, registers, last change, last search */ }
pub trait TextRead { fn len(&self) -> usize; fn slice(&self, r: std::ops::Range<usize>) -> String; fn cursor(&self) -> usize; }
pub enum EditOp {
    MoveCursor(usize), Select(std::ops::Range<usize>),
    Replace { range: std::ops::Range<usize>, with: String },
    SetMode(Mode), Undo, Redo, Yank { text: String, linewise: bool },
    Search { pattern: String, forward: bool }, Command(String),
}
pub fn feed(state: &mut VimState, key: &Key, text: &dyn TextRead) -> Vec<EditOp>;
pub fn parse_vimrc(src: &str) -> (Vec<Mapping>, Vec<String> /* warnings */);
```

The key list is fixed. Anything outside it is a later proposal.

| Group | Keys |
|---|---|
| Modes | `i a I A o O`, `v V`, `Esc` |
| Motions | `h j k l`, `w b e`, `0 ^ $`, `gg G`, `f F t T ; ,`, `%`, `{ }`, counts |
| Operators | `d c y > <` with any motion or object; `dd cc yy`; `x`, `D`, `C`, `r`, `J`, `~` |
| Text objects | `iw aw`, `i" a"`, `i' a'`, `i( a(`, `i[ a[`, `i{ a{`, `ip ap` |
| Put, undo, repeat | `p P`, `u`, `Ctrl+r`, `.` |
| Search | `/`, `?`, `n`, `N`, `*` |
| Registers | unnamed; `"+` and `"*` as the system clipboard |
| Ex | `:w`, `:q`, `:wq`, `:noh` |
| `.obsidian.vimrc` | `nmap`, `imap`, `vmap`, `noremap`, `nnoremap`, `unmap`, `set clipboard=unnamed`; any other line yields a warning and is skipped |

- [ ] **Step 1: Failing unit tests**, one a row of the table, each as (text, cursor, keys) → (text, cursor, mode). Include: `dw` on the last word of a line, `ciw` on a one-letter word, `3dd` with two lines left, `.` after `cw`, `yy` then `p` on the last line, `dap` at end of file, counts with `f`, and motions over multi-byte characters and emoji.
- [ ] **Step 2: Implement** `feed` as a pure state machine. It reads text through `TextRead` and returns operations; it edits nothing.
- [ ] **Step 3: Apply in the editor.** With vim on, keys go to `feed` and its operations run through the editor's existing edit and undo paths. Each `Replace` from one command forms one undo step. Insert mode leaves typing to the editor.
- [ ] **Step 4: Read `.obsidian.vimrc`** from the vault root when present; show its warnings once.
- [ ] **Step 5: End-to-end chapter** with simulated keystrokes: edit a note in normal mode, save with `:w`, and assert the file.
- [ ] **Step 6: Benchmark.** Keystroke latency in a 5,000-line note with vim on stays under 2 ms.
- [ ] **Step 7: Commit.** `feat: vim mode`.

### Task 11: The library format and `.base` list views

**Files:**
- Create: `docs/library-format.md`
- Create: `crates/logic/src/base.rs` (parsing, pure)
- Create: `crates/query/src/lib.rs`, `rows.rs`
- Create: `apps/desktop/src/views/base/`
- Test: unit tests in `crates/logic/src/base.rs`; `crates/query/tests/rows.rs`

**Interfaces:**
- Consumes: `store::Index`.
- Produces, in `crates/logic/src/base.rs` (task 13 reads `BaseConfig` to map fields):

```rust
pub struct BaseConfig { /* filters, properties, formulas, views: the shape in the plugin's src/bases.ts */ }
pub enum BaseFilter { Expr(String), And(Vec<BaseFilter>), Or(Vec<BaseFilter>), Not(Vec<BaseFilter>) }
pub fn parse_base(yaml: &str) -> Result<BaseConfig, BaseError>;
```

- Produces, in `crates/query`:

```rust
pub struct Row { pub path: store::VaultPath, pub cells: Vec<logic::front::PropertyValue> }
pub struct RowSet { pub columns: Vec<String>, pub rows: Vec<Row>, pub unsupported: Vec<String> }
pub fn rows(base: &BaseConfig, view_name: &str, index: &store::Index) -> RowSet;
```

- [ ] **Step 1: Write `docs/library-format.md`** from the plugin's `PLAN.md` section 3: every logical property, its default name, type and writer, the status roles, the file-naming rules, and the two annotation markers. This document is the contract the plugin and the app share.
- [ ] **Step 2: Failing tests**, ported from the parsing and validation cases of the plugin's `test/bases.test.ts` (its `matchProperties` cases belong to task 13), plus: `in_folder_filter_limits_rows`, `property_equals_filter`, `sort_by_property`, and `unknown_expression_is_listed_not_guessed` (an expression the evaluator does not know lands in `RowSet::unsupported` and filters nothing).
- [ ] **Step 3: Implement.** Supported expressions: `file.inFolder("…")`, `file.hasTag("…")`, `<property> == <literal>`, `<property> != <literal>`, with `and`, `or` and `not`. Formulas are parsed and shown as empty columns.
- [ ] **Step 4: The view.** A table over `RowSet`, drawing visible rows only, with column sort and a click that opens the note. A banner names each unsupported expression. Opening a `.base` file shows this view.
- [ ] **Step 5: Benchmark.** One scroll frame over 3,000 rows stays under 8 ms.
- [ ] **Step 6: Commit.** `feat: list views from .base files`.

### Task 12: Close the parity gaps

**Files:** as each gap needs, one pull request a gap, each from a template in AGENTS.md rule 1.

- [ ] **Step 1:** For every row of `docs/parity.md` marked `partial` or `missing` that design section 6 expects in the first build, write an end-to-end chapter that fails, then implement until it passes.
- [ ] **Step 2:** Rows the audit expects by design, each with its acceptance line: outgoing links listed for the open note; hover preview of a wikilink shows the target's first lines within 100 ms; word count in the status area; random note command; split the selection into a new note with a link left behind; merge another note into this one with its backlinks rewritten; save and restore a named window layout.
- [ ] **Step 3:** Update `docs/parity.md` so every first-build row reads `has`. Commit a gap at a time.

---

## Phase 3: Library (3 to 4 weeks)

Source: `https://github.com/jag3773/obsidian-stacks`, `src/` and `test/`. **Porting rule for every task in this phase:** each TypeScript `test("…")` becomes a Rust `#[test]` with the same name in snake case, the same inputs and the same expected values. Port the tests of a module first, watch them fail, then port the module. Copy fixtures to `crates/library/tests/fixtures/`. A behaviour the tests do not cover is read from the TypeScript, not guessed.

### Task 13: Library foundations and metadata lookup

**Files:**
- Create: `crates/library/src/lib.rs`, `traits.rs`, `settings.rs`, `field_map.rs`, `identifiers.rs`, `names.rs`, `citekey.rs`, `text.rs`, `formats.rs`, `links.rs`, `properties.rs`, `template.rs`, `network.rs`, `fulltext.rs`, `metadata/{mod,types,dates,found,http,crossref,openlibrary,googlebooks,arxiv,pubmed,github,html,jsonld,coins,sites,webpage,fulltext,lookup}.rs`
- Test: `crates/library/tests/{settings,field_map,identifiers,names,citekey,text,formats,links,metadata,scholarly,web,network,fulltext}.rs`

**Interfaces:**
- Produces:

```rust
// traits.rs: the library's only doors to the outside
pub trait VaultAccess {
    fn read(&self, p: &VaultPath) -> Result<String, LibraryError>;
    fn read_bytes(&self, p: &VaultPath) -> Result<Vec<u8>, LibraryError>;
    fn write(&self, p: &VaultPath, text: &str) -> Result<(), LibraryError>;
    fn write_bytes(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), LibraryError>;
    fn create(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), LibraryError>; // NameTaken
    fn rename(&self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError>; // NameTaken
    fn list(&self, folder: &VaultPath) -> Result<Vec<VaultPath>, LibraryError>;
}
pub trait Http { fn send(&self, req: Request) -> BoxFuture<'_, Result<Response, HttpError>>; }
pub trait Clock { fn today(&self) -> Date; fn now_ms(&self) -> u64; }
pub struct Request { pub url: String, pub headers: Vec<(String, String)>, pub timeout_ms: u64 }
pub struct Response { pub status: u16, pub body: Vec<u8>, pub content_type: Option<String> }

// metadata/lookup.rs
pub async fn lookup(id: &Identifier, http: &dyn Http, s: &Settings) -> LookupResult;
pub trait Source { fn name(&self) -> &'static str; /* one metadata service */ }
```

`VaultPath` here is a re-export of a type defined in `crates/logic` so `library` needs no `store` dependency; move the definition there in this task and re-export it from `store`. The library is async and carries no runtime: it depends on `futures` traits only. `TS → Rust`: `sync.ts` becomes `network.rs` (its `NetworkTracker` keeps inbox processing safe offline); every other file keeps its name.

- [ ] **Step 1: Settings.** Port `settings.ts` defaults and `withDefaults` and `test/settings.test.ts`. The file is `.stacks/library.json`, same schema as the plugin's `data.json`, plus one app-only object: `"app": { "automations": false }`. First run copies `.obsidian/plugins/stacks/data.json` when it exists and never writes it.
- [ ] **Step 2: Pure modules.** Port tests then code for `identifiers`, `names`, `citekey`, `text`, `formats`, `links`, `properties`, `template`. Port `matchProperties` from `bases.ts`, with its cases from `test/bases.test.ts`, as `field_map.rs`: it takes a `logic::base::BaseConfig` and returns the logical-to-real property names.
- [ ] **Step 3: Metadata.** Port `test/metadata.test.ts`, `scholarly.test.ts`, `web.test.ts`, `sync.test.ts` and `fulltext.test.ts` with their recorded responses as fixtures served by a fake `Http`; then the sources, `lookup`, and the open-access PDF finder (`fulltext.ts` and `metadata/fulltext.ts`).
- [ ] **Step 4 (Review Focus 3): Failing tests** `lookup_times_out_and_reports`, `lookup_survives_html_for_json`, `lookup_survives_truncated_json`, `lookup_survives_http_500`: each returns a `LookupResult` naming the failed source, with fields from any source that did answer, inside the timeout.
- [ ] **Step 5: Desktop `Http`.** Implement the trait in `crates/platform` with an HTTP client crate, a default timeout of 15 s, and the contact e-mail setting passed as the plugin passes it.
- [ ] **Step 6:** `make check && make test` (the wasm check now includes `library`); commit `feat(library): settings, identifiers and metadata lookup`.

### Task 14: Library operations

**Files:**
- Create: `crates/library/src/{library,attachments,manual,duplicates,merge,maintenance,health,batch,batch_actions}.rs`
- Test: `crates/library/tests/{vault,attachments,manual,duplicates,merge,maintenance,health,batch}.rs`

**Interfaces:**
- Consumes: task 13's traits and `lookup`; `logic::front::{get_property, set_property}`.
- Produces: `Library::new(vault, http, clock, settings)` with `add_by_identifier`, `complete_note`, `rename_to_citekey`, `find_duplicates`, `merge`, `health_report`, `repair`, mirroring the exported functions of `library.ts`, `duplicates.ts`, `health.ts`, `maintenance.ts` and `batch.ts`.

- [ ] **Step 1:** Port `test/vault.test.ts` (724 lines) against an in-memory `VaultAccess`, then `library.ts`, `attachments.ts`, `manual.ts`.
- [ ] **Step 2:** Port tests then code for duplicates and merge (`test/duplicates.test.ts`, the logic half of `mergeModal.test.ts`), health, maintenance and batch.
- [ ] **Step 3 (Review Focus 4): Failing tests** `rename_refuses_case_only_collision` (target `Smith2020.md` exists, new citekey `smith2020`), `rename_refuses_nfc_nfd_collision`, `add_picks_suffixed_citekey_when_taken`: nothing is overwritten and the result carries the plugin's suffix rule.
- [ ] **Step 4: Fills, never overwrites.** Test `complete_note_keeps_typed_values`: a note with `title` typed by the user keeps it after a lookup returns a different title.
- [ ] **Step 5:** Commit `feat(library): add, complete, merge, health and batch`.

### Task 15: Inbox, formats and PDF reading

**Files:**
- Create: `crates/pdf/src/{lib,front,annotations}.rs`; `crates/library/src/{inbox,file_import,pdf_front,kindle,zip}.rs`
- Test: `crates/pdf/tests/read.rs`; `crates/library/tests/{inbox_formats,pdffront,kindle}.rs`

**Interfaces:**
- Produces:

```rust
// crates/pdf
pub struct RawAnnotation { pub page: u32, pub quads: Vec<[f32; 8]>, pub color: [f32; 3],
                           pub note: Option<String>, pub author: Option<String>, pub modified: Option<String>, pub name: Option<String> }
pub fn first_pages_text(pdf: &[u8], pages: u32) -> Result<Vec<String>, PdfError>;
pub fn raw_annotations(pdf: &[u8]) -> Result<Vec<RawAnnotation>, PdfError>;
pub fn text_under(pdf: &[u8], page: u32, quads: &[[f32; 8]]) -> Result<String, PdfError>;
pub fn info(pdf: &[u8]) -> Result<PdfInfo, PdfError>; // title, author, page count, encrypted
```

- [ ] **Step 1: `crates/pdf`.** Implement over `pdfium-render`. Test against the task 3 fixtures: counts, pages, colours and notes match what task 3 recorded.
- [ ] **Step 2 (Review Focus 5): Failing tests** `corrupt_pdf_is_an_error_not_a_panic` (random bytes with a `%PDF` header), `encrypted_pdf_reports_encrypted`, `huge_pdf_reads_first_pages_only` (a generated 3,000-page file: `first_pages_text(.., 3)` returns in under 500 ms).
- [ ] **Step 3: Inbox.** Port `test/inbox-formats.test.ts`, `pdffront.test.ts`, `kindle.test.ts`, then `inbox.ts`, `fileImport.ts`, `pdfFront.ts`, `kindle.ts`, and the EPUB, Kobo, Word and OpenDocument readers of `formats.ts`. Use a zip crate in place of `zip.ts`.
- [ ] **Step 4 (Review Focus 5): Failing test** `inbox_skips_bad_file_and_files_the_rest`: three inbox items, the second corrupt; the first and third are filed and the report names the second.
- [ ] **Step 5:** Commit `feat: inbox filing and PDF reading`.

### Task 16: Annotations and the tablet round trip

**Files:**
- Create: `crates/library/src/{annotations,extract,roundtrip}.rs`
- Test: `crates/library/tests/{annotations,roundtrip,parity}.rs`

**Interfaces:**
- Consumes: `pdf::{raw_annotations, text_under}`.
- Produces: `render_annotations(list: &[Annotation], o: &RenderOptions) -> String`; `START_MARKER`, `END_MARKER`; `replace_annotations_section(note: &str, rendered: &str) -> String`; a `Host` trait with the methods of `roundtrip.ts`'s `Host` interface (`read_file`, `write_file`, `stat`, `is_directory`, `list`, `watch`, `temp_dir`, `remove_dir`, `run`, `quote`).

- [ ] **Step 1:** Port `test/annotations.test.ts` then `annotations.ts` (grouping, colour names, joining hyphenated lines, block IDs) and `extract.ts`.
- [ ] **Step 2: Parity test** `extraction_matches_the_plugin`: for each task 3 fixture, the section the app renders equals `<name>.expected.md` byte for byte, block IDs included.
- [ ] **Step 3: Body safety test** `only_the_marked_section_changes`: text before and after the markers is byte-identical after a re-extraction.
- [ ] **Step 4:** Port `test/roundtrip.test.ts` (503 lines) against a fake `Host`, then `roundtrip.ts`: send on status, fingerprints, return detection, the both-changed conflict, and the optional pre-extraction command. Parabloom runs through `Host::run`; it is never linked.
- [ ] **Step 5:** Desktop `Host` in `crates/platform`. Commit `feat(library): annotations and tablet round trip`.

### Task 17: Citations, bibliography and importers

**Files:**
- Create: `crates/library/src/{csl,citation,citations,cite,bibliography,export}.rs`, `importers/{mod,detect,record,plan,bibtex,ris,csljson}.rs`, `zotero.rs`, `zotero_import.rs`
- Test: `crates/library/tests/{csl,citation,cite,bibliography,importers,zotero}.rs`

**Interfaces:**
- Produces, in `importers/mod.rs`:

```rust
pub trait Importer {
    fn name(&self) -> &'static str;
    fn detects(&self, bytes: &[u8], file_name: &str) -> bool;
    fn parse(&self, bytes: &[u8]) -> Result<Vec<Record>, ImportError>; // Record: the shape of importers/record.ts
}
```

- [ ] **Step 1:** Port `test/csl.test.ts`, `citation.test.ts`, `cite.test.ts`, `bibliography.test.ts`, then the modules, on the CSL engine task 3 chose. Bundle the plugin's `chicago-author-date.csl` and `locales-en-US.xml` with their licence notices in `NOTICE.md`.
- [ ] **Step 2:** Port `test/importers.test.ts` (574 lines) and `zotero.test.ts` (501 lines), then the importers and the Zotero import with its preview and undo.
- [ ] **Step 3:** Export to CSL-JSON, BibLaTeX and BibTeX, as `export.ts` does. Commit `feat(library): citations and importers`.

### Task 18: Desktop surface for the library

**Files:**
- Modify: `apps/desktop/src/shell/command_table.rs` (rows only)
- Create: `apps/desktop/src/views/library/{add,new_reference,import,batch,merge,conflict,find_pdf,refresh,repair,report,cite_suggest,settings}.rs`
- Create: `apps/desktop/src/shell/library_jobs.rs` (inbox watcher, tablet watcher, complete-on-edit)
- Create: `crates/mcp/src/tools/library.rs`
- Test: chapters in `apps/desktop/src/shell/tests/end_to_end/library_*.rs`; `tests/mcp.rs`

- [ ] **Step 1: Commands.** Every command the plugin registers in `src/main.ts`, `batchCommands.ts` and `maintenanceCommands.ts` gets a `CommandSpec` row with the same English name and a French one.
- [ ] **Step 2: Views.** One view for each plugin modal in `src/ui/`, as listed in Files. The library itself is the `.base` list view from task 11, with the batch actions of `BatchBaseView.ts` on its selection.
- [ ] **Step 3: Cite as you write.** In the editor, the trigger the plugin's `CitationSuggest.ts` uses opens a suggestion list from the index; choosing one inserts the citation in the configured format.
- [ ] **Step 4: Automations.** `library_jobs.rs` runs the inbox watcher, the tablet-folder watcher and complete-on-property-edit only when `app.automations` is true. The default is false when `.obsidian/plugins/stacks/` exists and true otherwise. A settings row switches it and says, when the plugin folder exists, that the plugin's own automatic processing must be off first.
- [ ] **Step 5: Journeys.** Rewrite these plugin end-to-end specs as chapters with simulated keystrokes: `capture`, `cite`, `inbox-formats`, `health`, `external-settings` (the settings file changes on disk and the app picks it up), `batch`, `citations`, `import`, `roundtrip`, `duplicates`, `library-base`. Add `automations_stay_off_beside_the_plugin`.
- [ ] **Step 6: MCP tools.** `library_add` (identifier → reference note), `library_find` (query → citekeys and titles), `library_cite` (citekeys → formatted citation), following the server's existing write rules. Test over pipes in `tests/mcp.rs`.
- [ ] **Step 7:** Both themes checked for each view; user-guide pages added under `book/src/`. Commit a view at a time.

---

## Phase 4: Acceptance (1 week)

### Task 19: Release `v0.1.0`

**Files:**
- Create: `docs/acceptance.md`, `.github/workflows/release.yml`
- Modify: `README.md`, `book/src/` pages

- [ ] **Step 1: Write `docs/acceptance.md`**, the owner's checklist: open his vault copy; a day of note work with vim on; add a source by ISBN, by DOI and by URL; drop a PDF, an EPUB and a web clip into the inbox; extract highlights from a returned PDF and compare with the plugin's output on the same file; cite in a note and export a bibliography; run the health report; confirm `git status` shows only intended changes and `.obsidian/` is untouched.
- [ ] **Step 2: Run the budgets** on the owner's Mac with `make bench`; record them in `docs/acceptance.md`.
- [ ] **Step 3: Fix** what the checklist finds, each fix with its failing test first.
- [ ] **Step 4: Release build.** A macOS disk image from CI, unsigned unless the owner supplies a signing identity; the README says how to open it the first time.
- [ ] **Step 5: Hand the switch to the owner.** He turns off the plugin's automatic processing on his live vault and sets `app.automations` to true. Done when he has filed a week of sources this way.
- [ ] **Step 6:** Tag `v0.1.0`.

---

## After the first build

Each later phase in design section 2 gets its own plan, written after `v0.1.0` with what the first build taught: documents, plugin parity, sync, mobile, cutover.
