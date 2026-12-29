# The window says what happens, and remembers its size

Status: approved by the owner on 2026-12-29, all four points.

## Problem

A pass over the app as an ordinary user found three faults whose cause is in the shell's core files, and one line that keeps the project from building with a compiler it says it supports.

1. **The welcome screen shows no message.** With no vault open, `shell/render.rs` draws the welcome page and leaves the messages out. A clone that fails, a clone under way and a folder that cannot be made say nothing: the person presses the button and sees no answer.
2. **The window's title is wrong.** It says "New note" while the settings, the graph, a list or a health page shows, and "Stacks" for the library, whose tab says "Library". The title is what the Window menu, Mission Control and the task bar show.
3. **The window forgets its size.** `run()` in `shell/mod.rs` opens at 860 by 720 each time, whatever the size was at the last launch.
4. **`crates/store/src/clean.rs` does not compile with Rust 1.100** (E0282: the type of a closure's parameter is not known), though `Cargo.toml` says `rust-version = "1.100"`. The pinned toolchain, 1.101, accepts it.

## Change

1. `shell/render.rs`: the messages are drawn over the welcome page as they are over the panes, by the same code moved out of the branch that has a vault. Nothing new is drawn elsewhere.
2. `shell/render.rs`: with a vault open, the title is `tab_name(active)`, the text the tab already has. It stays "Stacks" on the welcome page. A new note that is not saved yet then shows its first line, as its tab does.
3. `shell/mod.rs`: `run()` reads the size from the layout file, keeps it between the minimum (360 by 240) and the size of the screen, and centres the window as today. The size is a word `window=WxH` in that file: `logic::dock::parse` already passes over words it does not know, so an older version still reads the file. It is written with the rest of the layout, when the size changes. The position is not kept, and neither is full screen.
4. `crates/store/src/clean.rs`: the parameter gets its type, `|other_device: bool|`. What the code does is unchanged.

Each of the first three gets a test: a clone that fails on the welcome page, the title of each kind of page, and a size that is written, read again and kept inside the screen.

## Alternatives

- For 1, a message area of its own on the welcome page. It would be a second way to show the same messages.
- For 3, resize the window just after it opens, from a file outside the core. The window would be seen jumping at each launch.
- For 4, raise `rust-version` to 1.101. It is as good, and it touches the workspace `Cargo.toml`, also a shared root.
- Leave all four. The app works; the first is the one a new user meets.

## Rules affected

Rule 4 (shared roots): `apps/desktop/src/shell/{mod,render}.rs` and `crates/store/src/clean.rs`. No rule is relaxed.
