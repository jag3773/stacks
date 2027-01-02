# Notices

Stacks builds on the work below.

| Component | Use | Licence |
|---|---|---|
| [Bref](https://github.com/alarboulletmarin/bref) by Andréa | The note app Stacks is forked from, at tag `v0.4.9` | MIT, copyright (c) 2026 Andrea Larboullet Marin; the text is the same as that of Stacks |
| [obsidian-stacks](https://github.com/jag3773/obsidian-stacks) | The library's behaviour, tests and fixtures, ported to Rust; the logo | MIT |
| [GPUI](https://www.gpui.rs/) by Zed Industries | The window, text and drawing | Apache-2.0 |
| [Inter](https://github.com/rsms/inter) | The font of the text and the interface | SIL Open Font License 1.1, text in `crates/platform/fonts/OFL-Inter.txt` |
| [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) | The font of code and paths | SIL Open Font License 1.1, text in `crates/platform/fonts/OFL-JetBrainsMono.txt` |
| [Space Grotesk](https://github.com/floriankarsten/space-grotesk) | The font of titles | SIL Open Font License 1.1, text in `crates/platform/fonts/OFL-SpaceGrotesk.txt` |
| [PDFium](https://pdfium.googlesource.com/pdfium/) by Google and Foxit | Reading PDFs, as a separate library | BSD-3-Clause and Apache-2.0; its own licence and those of the parts it holds are in the archive below, in `LICENSE` and `licenses/`, and go with every package that ships the library |
| [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) by Benoît Blanchon | The build of PDFium, release `chromium/8179` | MIT |
| [Parabloom](https://github.com/jag3773/parabloom) 0.3.0, with [MuPDF](https://mupdf.com/) by Artifex Software | Expanding highlights to whole paragraphs, as a separate program that Stacks runs, unmodified | Its own code is MIT. MuPDF is [AGPL 3.0](https://www.gnu.org/licenses/agpl-3.0.html), so the program as a whole is too. The texts are in [`packaging/parabloom/licences.txt`](packaging/parabloom/licences.txt) and go with every package. [Its whole source, MuPDF's included](https://github.com/jag3773/parabloom/releases/download/v0.3.0/parabloom-v0.3.0-source.tar.gz), is also beside each [release of Stacks](https://github.com/thinkwithstacks/stacks/releases) that has it |
| [citeproc-js](https://github.com/Juris-M/citeproc-js) 2.4.63, copyright (c) 2009-2019 Frank Bennett | Citations and bibliographies in a CSL style, as obsidian-stacks uses it: the unmodified file of the npm package [`citeproc`](https://www.npmjs.com/package/citeproc/v/2.4.63), in `crates/library/src/csl/citeproc/citeproc.js`, built into the app | [CPAL 1.0](https://opensource.org/license/cpal_1-0), for that file alone. Its author also offers the AGPL; Stacks uses it under the CPAL. The text is beside the file, in `CPAL-1.0.txt`. The source is this repository and the npm package |
| [AWS-LC](https://github.com/aws/aws-lc) by Amazon, through [aws-lc-rs](https://github.com/aws/aws-lc-rs) | The encrypted connections of sync, with a post-quantum key exchange | ISC, Apache-2.0, MIT and BSD-3-Clause, by part; the text goes with every package, among those of the crates |
| [QuickJS](https://github.com/quickjs-ng/quickjs), through [rquickjs](https://github.com/DelSkayn/rquickjs) | Runs citeproc-js | MIT |
| [Chicago author-date style](https://github.com/citation-style-language/styles) by the Citation Style Language project and the authors named in the file | The citation style used until the user picks one, as obsidian-stacks bundles it, in `crates/library/src/csl/chicago-author-date.csl` | [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/), for that file alone |
| [US English locale](https://github.com/citation-style-language/locales) by the Citation Style Language project and the authors named in the file | The words and dates of citations, as obsidian-stacks bundles it, in `crates/library/src/csl/locales-en-US.xml` | [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/), for that file alone |

The Rust crates are named in `Cargo.lock`; `cargo deny check` refuses any licence outside the list in `deny.toml`.
