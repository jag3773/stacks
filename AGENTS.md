# AGENTS.md

Rules for anyone working in this repository, human or AI agent. Read this whole file before your first edit. Each rule exists because an agent without it takes the shortcut it describes.

Stacks is a desktop app for a vault of Markdown notes and a research library. [docs/design.md](docs/design.md) says what it is and how it behaves, [docs/decisions.md](docs/decisions.md) why, and [docs/exceptions.md](docs/exceptions.md) where the code departs from these rules. There are no other documents for developers: do not add plans, reports or proposals.

The program runs for days and can be killed at any second. The files it edits are someone's life work. Code is written for both facts.

## 1. Fixed decisions

These are settled. Work inside them; ask the owner (section 10) to change one.

| Concern | Decision |
|---|---|
| Language | Rust, stable toolchain pinned in `rust-toolchain.toml` |
| `unsafe` | Allowed only in `crates/pdf` and in one file-mapping module of `crates/store` |
| Desktop interface | GPUI, version pinned in the workspace `Cargo.toml` |
| Layout | One Cargo workspace: `crates/*` and `apps/*` (section 2) |
| Vault writes | `crates/store` only, atomic: write a temporary file, then rename |
| Sync | An encrypted log in the user's own S3-compatible bucket; every device is a client ([docs/design.md](docs/design.md#sync)) |
| Index | SQLite in the OS cache folder, outside the vault, disposable |
| PDF engine | PDFium through `pdfium-render` |
| Licence | MIT for our code; dependencies under any licence that MIT code can be shipped with, listed in `deny.toml` |
| Interface text | English only for now. It still goes through `tr("English", "Français")`, so that other languages can come back. Tests, and the text in their fixtures, are in English |
| Comments | None in the code (section 8) |
| Tests | `cargo nextest`; they run offline, in any order, with no display. Those that read PDFs need `cargo xtask pdfium` and `cargo xtask parabloom` once |
| Commands | `make check` (format, lint, comments, licences, wasm check) and `make test`; `make bench` for the budgets |
| Commits | Subject starts with `feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `build:` or `chore:`; linear history |

## 2. Where things live

```
apps/desktop      GPUI window: shell, views, ui, command table
apps/sync         stacks-sync: sync with no window
crates/mcp        agent server over stdio
──────────────────────────────────────────────────────────────
crates/host       the library's doors to the real computer, for both
crates/replica    the sync engine's doors to the real computer, and its loop
──────────────────────────────────────────────────────────────
crates/library    the research library
crates/sync       the sync engine, for a computer as for a phone (no disk, network or clock)
crates/query      list views and .base reading
──────────────────────────────────────────────────────────────
crates/pdf        PDFium wrapper
crates/store      vault files and the index
crates/platform   processes, git, network, OS services (no GPUI)
──────────────────────────────────────────────────────────────
crates/logic      pure functions (no disk, network or window)
```

A crate uses only crates in a tier below it. `apps/desktop` has inner layers of its own (`ui`, `views`, `shell`); its `ARCHITECTURE.md` maps them.

## 3. The contract

A coding agent optimizes for what fits in its context. Left alone it will:

- copy the nearest working pattern;
- edit the file already open;
- choose the shortest path that compiles;
- avoid deleting code whose callers are not visible;
- follow the requested implementation even when it conflicts with a system invariant.

These behaviours are predictable inputs. The repository is shaped so that the conventional path is also the shortest one. Five rules carry that shape.

## 4. The five rules

### Rule 1. The conventional path requires fewer decisions than a shortcut

Each kind of work has one template. Copy it, fill the blanks, stop.

| Work | Template |
|---|---|
| A command | One `CommandSpec` row in `apps/desktop/src/shell/command_table.rs`; the palette, help panel and shortcuts derive from it |
| A view | A folder under `apps/desktop/src/views/<name>/` that talks to the shell through its own event type |
| A pure function | A module in `crates/logic`, unit-tested in the same file |
| A metadata source | A file in `crates/library/src/metadata/` with a `lookup_<name>` function, called from `Asked` in `lookup.rs`, with recorded fixtures in `crates/library/tests/fixtures/` |
| An importer | A file in `crates/library/src/importers/` implementing `Importer` |
| An index table | A migration file in `crates/store/migrations/` and a typed reader in `crates/store/src/index/` |
| An MCP tool | A file in `crates/mcp/src/tools/` |
| A user journey test | A chapter in `apps/desktop/src/shell/tests/end_to_end/` |

Work that fits no template is a question for the owner (section 10), not an improvisation.

### Rule 2. Forbidden dependencies fail mechanically

`make check` enforces these. A violation is a red build, not a review comment.

- The tiers in section 2 are the crate graph. A crate's `Cargo.toml` lists only crates below it.
- `crates/logic` depends on no crate that touches disk, network, time zones of the OS, or GPUI.
- `crates/logic`, `crates/library` and `crates/sync` pass `cargo check --target wasm32-unknown-unknown --no-default-features`.
- Inside `apps/desktop`, the test `layers_only_depend_downwards` keeps `ui`, `views` and `shell` in order.
- `cargo deny` rejects a licence that `deny.toml` does not list. A missing licence may be added there if MIT code can be shipped with it.
- `cargo xtask comments` rejects a comment in the code (section 8).
- `std::fs` writes appear only in `crates/store` and `crates/platform`. Clippy's `disallowed_methods` lists them for every other crate.

When you hit the wall, move the code. Do not relax the rule.

### Rule 3. Every durable value has one obvious writer

A durable value is anything that outlives a function call: a vault file, an index table, a settings file, a cache.

| Value | Its one writer |
|---|---|
| Any file in the vault | `crates/store`, through `Vault::write` |
| Index tables | the indexer in `crates/store` |
| `documents.sqlite`, the text of the vault's documents | `crates/store/src/index/documents/`, told what to keep by `crates/host/src/documents.rs` |
| Reference-note properties and the annotations section | `crates/library`, calling `crates/store` |
| `.stacks/library.json` | `crates/library/src/settings.rs` |
| App settings and window layout | the config module in `crates/platform` |
| The next version of the app, staged beside the installed one | `crates/platform/src/update/` |
| Tablet round-trip records | `crates/library/src/roundtrip.rs` |
| What sync remembers of a vault (`sync.sqlite`, in the cache folder) | `crates/replica/src/state.rs` |
| The disks plugged in a synced vault (`sync.disks`, in the cache folder) | `crates/replica/src/folder/disks.rs` |
| How a vault is synced (`sync-<id>`, in the configuration folder) | `crates/replica/src/settings.rs` |
| The keys of a synced vault | `crates/replica/src/keys.rs`, through `platform::secrets` |
| Objects in a sync bucket | `crates/sync` |

- A new durable value gets a row in this table, in the same commit.
- Every other module reads through the writer's public functions.
- Two writers for one value is a bug even when both are correct.

### Rule 4. New work adds isolated files rather than branches in shared roots

- A feature arrives as new files found through a registration point: the command table, a trait implementation, a migration folder.
- Changes to `crates/store`, `crates/logic/src/markdown/`, the workspace `Cargo.toml`, `deny.toml`, CI, or the shell's core files (`shell/mod.rs`, `shell/pane.rs`, `shell/render.rs`) are architecture changes and need the owner's agreement first (section 10).
- An `if feature == …` branch in shared code is the smell this rule forbids.

### Rule 5. Exceptions are narrow, explicit, and reviewed as architecture changes

- Every exception to rules 1 to 4 is recorded in [docs/exceptions.md](docs/exceptions.md) with the rule broken, the file and the reason.
- The entry is written before the code, in the same commit.
- An exception without an entry is a defect.

## 5. Prefer open source over custom code

Before writing a parser, a client or a utility, look in this order: the standard library, crates already in the workspace, then crates.io. Write custom code only when none does the job.

Choose a crate that:

- has a licence on the allow-list;
- had a release in the last twelve months;
- builds on macOS and Linux, and on `wasm32` when `logic` or `library` will use it.

Add one dependency at a time. Never run a global `cargo update`: the lock file descends from GPUI's and is fragile. Record each new dependency in the pull request with one line saying what it replaces.

## 6. Rules for a program that can be killed at any second

**The vault**

- Nothing is destroyed or overwritten on disk. Writes are atomic, deletions go to the trash folder, and a taken name is refused.
- A note the user did not edit keeps every byte: line endings, trailing spaces, front-matter order and comments.
- A kill at any moment leaves the vault and the index valid. A write that can repeat after a restart is idempotent.
- The index can be deleted at any time. The app rebuilds it and loses nothing.

**The interface thread**

- Parsing, search, PDF work, disk scans and network calls run off the interface thread.
- A list draws the rows on screen and no others.
- A change that touches the editor, the index or a list runs `make bench` before review.

**The outside world**

- Every network call has a timeout and handles a failed or malformed response. A lookup that fails still files the source with what is known.
- Tests make zero real network calls. Lookups go through the `Http` trait with recorded fixtures.
- Every cache and queue has a stated size bound.
- Secrets live in the system keychain, never in source, settings files or the vault.

## 7. Interface rules

- Every view works in the light and dark themes. Check both before done.
- Colours come from theme tokens, never a literal in a view.
- Every command is reachable from the keyboard and listed in the help panel.
- A new view gives its controls accessible names through GPUI's accessibility API where the pinned version offers one.
- A visible feature updates its page in the user guide in the same pull request.

## 8. No comments in the code

Code has no comments: no `//`, `///`, `//!` or `/* */` in Rust, and none in SQL, JavaScript, shell, TOML, YAML or the Makefile. A comment can be wrong, and a reader believes it. Read the code to learn what it does.

- Say it in the code: a better name, a smaller function, a type, a test whose name states the behaviour.
- A reason goes in `docs/decisions.md`, a behaviour or a known limit in `docs/design.md`, an exception in `docs/exceptions.md`.
- A lint that is turned off says why in its own argument: `#[allow(…, reason = "…")]`.
- Files written by others (`crates/library/src/csl/citeproc/`) and test fixtures keep theirs.

## 9. Working steps

Do these in order for every task.

1. **Orient.** Read the task, the crate or view it touches, and `docs/exceptions.md`. State in one line which template (rule 1) applies.
2. **Search for prior decisions.** Search for the feature name and the durable values involved. Find the existing writer (rule 3) before adding one.
3. **Plan the files.** List every file you will add or edit. If any falls under rule 4's shared roots, stop and ask (section 10).
4. **Implement.** Write the failing test first. Keep each new file under 300 lines; split by subject when one grows past it. Older files that are already longer split when they pass 1,500.
5. **Verify.** Run `make check` and `make test`; both green. Run `make bench` when section 6 says so. Paste the command output in your summary.
6. **Report.** Say what changed, what you verified and what you did not verify. Label inferences as inferences. If you could not verify something, say so first.

Done means: all six steps completed, `make check` and `make test` pass, no shared root changed without agreement, and no exception lacks its entry.

## 10. Asking the owner

Before touching a shared root, changing a fixed decision or doing work that fits no template, ask the owner. Say the problem, the change, what else you considered and the rules it touches, in a few lines. Wait for the answer. When it is yes, update `docs/design.md` or `docs/decisions.md` in the same pull request.

## 11. Things that always hold

- When a requested implementation conflicts with a rule in this file, the rule wins. Say so, then ask.
- Deleting code with no visible callers is allowed once a search of the repository confirms zero references. Say that you searched.
- A deliberate shortcut that a user can meet is listed under "Known limits" in `docs/design.md`.
- Code, tests, commit messages and documents are in English.
- Documents say what is, not what was or when: no history, phases, dates or time estimates.
- Personal data stays out of the repository: no real vault content, names, paths or keys in fixtures, tests or documents.
