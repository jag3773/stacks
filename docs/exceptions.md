# Exceptions

Every exception to rules 1 to 4 of [AGENTS.md](../AGENTS.md) is recorded here before the code that needs it, in the same commit. An exception without an entry is a defect.

| Date | Rule | File | Why the rule cannot hold here |
|---|---|---|---|
| 2026-12-24 | 2, the crate graph | `crates/store/Cargo.toml` | `store` uses `platform`, a crate of its own tier, for one thing: the atomic write in `platform::atomic` and the signal and scratch helpers beside it. The app's settings and the vault then share one tested way of writing a file. `platform` never uses `store`; `xtask/tests/graph.rs` holds both directions. |
| 2026-12-24 | Section 2, what a crate is for | `crates/platform/src/{figure,fonts,svg}.rs` | The agent server draws diagrams without a window and may not depend on the app, so the renderer Bref kept in `ui` lives below both. It uses no GPUI. |
| 2026-12-24 | 2, the licence list | `deny.toml` | CC0-1.0 for `notify` and `tiny-keccak` only. It is a public-domain dedication, so it asks for nothing MIT does not allow. `notify` watches the vault; GPUI brings the other. |
| 2026-12-24 | 2, `unsafe` | `crates/store/src/fs.rs` | The one module of `store` with `unsafe` does not map files. It asks the system for a rename that refuses to replace a file, which Rust's standard library does not offer, and checks whether a process still runs. No other module of `store` has any. |
| 2026-12-24 | 2, the licence list | `crates/library/src/csl/citeproc/citeproc.js` | citeproc-js, under the CPAL 1.0, for that file only. It is the processor the plugin uses, so citations are the same in both. The CPAL covers its own files and lets an app under another licence include them (section 3.7), if the file keeps its notice, the licence goes with it and the app says where the source is: `NOTICE.md` does. The file is never edited; `bridge.js` beside it is ours. The owner approved its use on 2026-12-24. |
| 2026-12-24 | 2, the web build | `crates/library/Cargo.toml` | Formatting citations needs QuickJS, written in C, so it is behind the feature `citeproc`, on by default and off in the web check. Everything else in the crate passes without it. A web build has a JavaScript engine of its own to run the same script. |
| 2026-12-24 | `make check`, the advisories | `deny.toml` | RUSTSEC-2026-0192 is ignored: `ttf-parser` is no longer maintained. It has no known fault, forbids `unsafe`, and has no safe upgrade. GPUI, `fontdb` and `usvg` read fonts with it, so leaving it ourselves would not take it out of the app. To look at again when GPUI moves to `skrifa`. |
