# Foundations of the first build

Status: applied on the owner's instruction to keep building and save questions for the end. Review it with the first pull request.

## Problem

The first build touches several shared roots at once: `crates/store`, `crates/logic/src/markdown/`, the workspace `Cargo.toml`, `deny.toml` and CI. Each needs a decision that later work rests on. The owner also hopes to open a whole home folder one day, and some choices made now are costly to change then.

## Change

1. **`logic::path::VaultPath`** is the key of a file everywhere: relative, `/` separators, NFC accents. `store` re-exports it. The name as the disk spells it may use other accents, so the index keeps that spelling and `store` opens files by it.
2. **`logic::front`** is new, beside `logic::markdown`. Reading properties goes through a YAML parser (`saphyr`). Editing changes the lines of one key and nothing else.
3. **What can be opened is separate from what is indexed.** One pure function, `ScanPolicy::judge`, says for each file: index it, list it, or skip it. The scan, the watcher and search all ask it. A vault uses the `Notes` profile. A home folder or a tree of projects uses `Folders`, which skips dependency, build and system folders. Only `Notes` is tuned in this build.
4. **`Vault::write` says what it expects to replace.** If the file changed since it was read, the write is refused and the caller merges. A rename never replaces a file.
5. **The body of a note leaves memory** once the index lands. Text is read when a note is opened, embedded or searched.
6. **The library's traits** (`library::traits`) add to the plan's list: `exists`, `trash`, `modified_ms`, `properties` and `rename_and_relink`. The plugin needs each of them.
7. **New dependencies**: `saphyr` and `saphyr-parser` (YAML), `unicode-normalization` (accents), `futures` (async traits, no runtime), `scraper` (HTML), `url`, `zip`. All are MIT or Apache-2.0; `cargo deny` checks what they bring.

## Alternatives

- Keep Bref's hand-written front-matter reader. It misses lists over two lines, comments after a list and quoted commas, which Obsidian accepts.
- Make `VaultPath` the disk's own spelling. The same note would then have two paths on macOS and Linux.
- Leave the scan as it is until a home folder is wanted. The watcher, the index and the file tree would all be rewritten then.

## Rules affected

Rule 4 (shared roots). No rule is relaxed. Exceptions are in [`docs/exceptions.md`](../exceptions.md).
