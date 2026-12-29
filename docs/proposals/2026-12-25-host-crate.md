# A crate for the library's doors to the computer

Status: applied on the instruction to build it. To review with the pull request.

## Problem

`crates/library` asks for its vault, network, clock, PDF reader and tablet folder through traits. The app and the agent server both need real ones. Written twice, they would drift, and two ways of writing a note is what rule 3 forbids. They cannot live in `library`, which compiles for the web, nor in `store` or `platform`, which may not know the library.

## Change

1. A new crate, `crates/host`, in a tier of its own: above `library`, `query`, `pdf`, `store` and `platform`, below `mcp` and the app. It never reaches GPUI; `xtask/tests/graph.rs` holds this.
2. The workspace `Cargo.toml` lists it. No new dependency; `platform` now asks for `url`, which the library brought.
3. `crates/store` answers two more questions, in `src/index/library.rs`: the properties of a note if the index read it in a given state (`Index::properties_at`), and the files with a given name (`Index::called`). Both only read. The schema does not change.
4. `crates/platform` gains `shell` (a command of the user's shell with a limit) and `temp` (a private folder). They write and remove files, which rule 2 allows there and not in `host`.
5. `host::VaultIndex` is the app's own `VaultIndex` (`apps/desktop/src/shell/indexing.rs`) made public, with the same `read`, `write` and `hold`. The app uses this one in place of its own, and gives it to `Shelf::over` (`apps/desktop/src/shell/shelf.rs`). A process opens a vault with one of them only: a rename notes what it does in a file named after the process.

6. What a killed process, two programs at once and a lost index showed (`crates/host/tests/host/{killed,two_programs,index_lost,names,hostile}.rs`) changed the shared crates:
   - `store::swap::replace_if`: a write over a file another program may be saving exchanges the two files, looks at the one that comes out, and puts it back if it is not the one expected. A plain rename lost about one save in a hundred of an editor that saved without a pause. For that moment the other program's file has a hidden name of ours, which says what may be deleted: after a kill right then, `store::clean` gives any other file back, beside the note, under its name and a number.
   - `store::relink` asks the index for the links whose key leaves or arrives with a rename, not for every link of the vault. A merge still reads the text of every note, since the library sees links the index does not, but looks for links only in those that can name the note to drop (`LinkResolver::names_of`): any `%` or `\` in a note is reason enough to read it whole.
   - `store::fs::alone`: a lock on the folder, for the moment a file takes its place, between processes of this app.
   - `store::relink::renaming_alone`: one rename at a time in a vault. It adds `rename.lock` beside `index.sqlite`. `VaultIndex::renaming` takes it, then the index: always in that order, or two threads would wait for each other. The app's own rename (`apps/desktop/src/shell/renames.rs`) goes through it too.
   - The index opens its write transactions as such, so that two processes wait for each other instead of failing. It says when it is damaged and when its file was replaced, so that a second connection follows.
   - `store::clean::clean_folder`: what a killed write left in the tablet folder.
   - `platform::http` follows redirects itself, and a page of the web may not send it to this computer or the local network (`logic::net`). The time given to a request is now kept: `ureq` never left a server that sends a byte now and then. It uses the crate `url`, which the library has already.
   - The files the inbox takes (`kepub`, `mobi`, `azw`, `azw3`, `prc`) are attachments in `logic::files`: a home folder as the vault did not see them.

7. What the app needed to use it:
   - `VaultIndex::catch_up_with` says how far the first reading is. The lock on renames is for ending a rename that was cut short, not for the reading: another copy of the app would wait for the whole vault.
   - `Index::version` in place of `Index::writes`: it also changes when another connection writes. Without it, a note the library or a second copy of the app told the index of could stay out of the lists.
   - `store::watch::watch` takes files to tell of although the scan leaves them out: `.stacks/library.json`.
   - `store::vault::{save, rewrite}` write only over the text the note was read with, by the exchange of `Vault::write_expecting`.

## Alternatives

- A trait for the index that the app's type would implement. It leaves two copies of the same forty lines for good.
- `Shelf` with an index of its own beside the app's. Each write would reach the app's lists only after the watcher saw it, and the two could rename at once.
- `Index::notes()` and `Index::files()` for the two questions of point 3. They read the whole vault for each note.

## Rules affected

Rule 4 (shared roots: the workspace `Cargo.toml` and `crates/store`). No rule is relaxed. The existing exception for `unsafe` in `crates/store/src/fs.rs` covers the exchange of two files, and says so.
