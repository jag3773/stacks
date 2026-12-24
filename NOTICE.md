# Notices

Our code is MIT, see [`LICENSE`](LICENSE). It builds on the work below, used and not rewritten. Each part keeps its own licence, and every one of them is compatible with MIT.

| Component | Use | Licence |
|---|---|---|
| [Bref](https://github.com/alarboulletmarin/bref) by Andréa | The note app Stacks is forked from, at tag `v0.4.9` | MIT, text in [`LICENSE-BREF`](LICENSE-BREF) |
| [obsidian-stacks](https://github.com/jag3773/obsidian-stacks) | The library's behaviour, tests and fixtures, ported to Rust; the logo | MIT |
| [GPUI](https://www.gpui.rs/) by Zed Industries | The window, text and drawing | Apache-2.0 |
| [Inter](https://github.com/rsms/inter) | The font of the text and the interface | SIL Open Font License 1.1, text in `crates/platform/fonts/OFL-Inter.txt` |
| [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) | The font of code and paths | SIL Open Font License 1.1, text in `crates/platform/fonts/OFL-JetBrainsMono.txt` |
| [Space Grotesk](https://github.com/floriankarsten/space-grotesk) | The font of titles | SIL Open Font License 1.1, text in `crates/platform/fonts/OFL-SpaceGrotesk.txt` |

The Rust crates are named in `Cargo.lock`; `cargo deny check` refuses any licence outside the list in `deny.toml`. Entries for PDFium, the CSL processor and the bundled citation style and locale are added as each lands.
