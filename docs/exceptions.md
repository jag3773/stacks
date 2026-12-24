# Exceptions

Every exception to rules 1 to 4 of [AGENTS.md](../AGENTS.md) is recorded here before the code that needs it, in the same commit. An exception without an entry is a defect.

| Date | Rule | File | Why the rule cannot hold here |
|---|---|---|---|
| 2026-12-24 | 2, the crate graph | `crates/store/Cargo.toml` | `store` uses `platform`, a crate of its own tier, for one thing: the atomic write in `platform::atomic` and the signal and scratch helpers beside it. The app's settings and the vault then share one tested way of writing a file. `platform` never uses `store`; `xtask/tests/graph.rs` holds both directions. |
| 2026-12-24 | Section 2, what a crate is for | `crates/platform/src/{figure,fonts,svg}.rs` | The agent server draws diagrams without a window and may not depend on the app, so the renderer Bref kept in `ui` lives below both. It uses no GPUI. |
| 2026-12-24 | 2, the licence list | `deny.toml` | CC0-1.0 for `notify` and `tiny-keccak` only. It is a public-domain dedication, so it asks for nothing MIT does not allow. `notify` watches the vault; GPUI brings the other. |
| 2026-12-24 | 2, `unsafe` | `crates/store/src/fs.rs` | The one module of `store` with `unsafe` does not map files. It asks the system for a rename that refuses to replace a file, which Rust's standard library does not offer, and checks whether a process still runs. No other module of `store` has any. |
