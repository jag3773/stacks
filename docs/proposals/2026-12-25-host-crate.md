# A crate for the library's doors to the computer

Status: applied on the instruction to build it. To review with the pull request.

## Problem

`crates/library` asks for its vault, network, clock, PDF reader and tablet folder through traits. The app and the agent server both need real ones. Written twice, they would drift, and two ways of writing a note is what rule 3 forbids. They cannot live in `library`, which compiles for the web, nor in `store` or `platform`, which may not know the library.

## Change

1. A new crate, `crates/host`, in a tier of its own: above `library`, `query`, `pdf`, `store` and `platform`, below `mcp` and the app. It never reaches GPUI; `xtask/tests/graph.rs` holds this.
2. The workspace `Cargo.toml` lists it. No new dependency.
3. `crates/store` answers two more questions, in `src/index/library.rs`: the properties of a note if the index read it in a given state (`Index::properties_at`), and the files with a given name (`Index::called`). Both only read. The schema does not change.
4. `crates/platform` gains `shell` (a command of the user's shell with a limit), `temp` (a private folder) and `atomic::write_if` (a write that gives way to another program's). They write and remove files, which rule 2 allows there and not in `host`.
5. `host::VaultIndex` is the app's own `VaultIndex` (`apps/desktop/src/shell/indexing.rs`) made public, with the same `read`, `write` and `hold`. The app is to use this one in place of its own, and give it to `Shelf::over`. Until then the two are alike and a vault must be opened by one of them only: a rename notes what it does in a file named after the process.

## Alternatives

- A trait for the index that the app's type would implement. It leaves two copies of the same forty lines for good.
- `Shelf` with an index of its own beside the app's. Each write would reach the app's lists only after the watcher saw it, and the two could rename at once.
- `Index::notes()` and `Index::files()` for the two questions of point 3. They read the whole vault for each note.

## Rules affected

Rule 4 (shared roots: the workspace `Cargo.toml` and `crates/store`). No rule is relaxed, and there is no exception.
