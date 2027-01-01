# Decisions

What was chosen, and why. Each can be changed by the owner. [design.md](design.md) says how the app behaves as a result.

## Foundations

| Decision | Why | Turned down |
|---|---|---|
| A desktop app on GPUI, with a light phone app possible later | The fastest desktop, and Bref is a working note app to start from | One Tauri codebase: a web view is about as fast as Obsidian. Flutter: no editor to start from |
| A hard fork of Bref at `v0.4.9` | A tag to start from and no upstream merges: a later fix of Bref arrives as a hand-picked commit | Following upstream |
| GPUI 0.3 and Rust 1.101 | The renderer and text code of 0.2.2 were replaced upstream, and every screen built on it would make the move harder. `gpui-macros` 0.3.0 needs Rust 1.100 | Staying on 0.2.2 |
| English only for now, with `tr` kept | One language to get right until the app is stable; the texts stay ready for others | Following the system's language; taking `tr` out |
| No comments in the code | A comment goes stale and is believed. The code is read instead, and reasons live in this document | |
| Any licence that MIT code can be shipped with | MIT, BSD, Apache and the like, Creative Commons (BY, BY-SA, CC0), OFL, and MPL for unmodified files. GPL, LGPL and AGPL would change the licence of the app; the NC and ND licences of Creative Commons forbid uses that MIT allows | A short list with exceptions for each crate |

## The vault and the index

| Decision | Why | Turned down |
|---|---|---|
| SQLite in the cache folder, compiled in | Disposable: the vault stays complete without it | A database in the vault |
| A file's key has NFC accents, and the index keeps the disk's spelling | The same note has one path on macOS and Linux, and can still be opened on both | The disk's own spelling as the key |
| A note is saved by exchanging two files, then looking at the one that came out | A plain rename lost about one save in a hundred of an editor that saved without a pause | Check, then rename |
| Renaming the file when its title changes is a setting, off by default | Obsidian does not tie the two together, and a `README.md` would be renamed | Always on |
| A hand-written reader of links and tags | No CommonMark library knows wikilinks, `%%` and `#tags`, and the editor needs one line at a time | A CommonMark library |
| A YAML library (`saphyr`) to read properties, and a line-level edit to write one | Obsidian accepts YAML that a hand-written reader misses. Writing the whole block again would change what the user did not touch | Parse and write back |
| Documents in a database of their own | Each change to the parser of notes would otherwise read every PDF again | Tables in `index.sqlite`; running `rga`, which needs three programs |
| Groups of three letters for the text of documents | `view` is found in `interview`, as `rga` does | Whole words |

## The library

| Decision | Why | Turned down |
|---|---|---|
| citeproc-js in QuickJS for citations | It is the plugin's own processor, so both write the same text | `hayagriva`: 226 of 800 test references came out different |
| PDFium through raw bindings, with the rules of PDF.js ported | BSD licence, and the same annotations as the plugin. The `stroke_color` and `fill_color` of `pdfium-render` crash: never call them | MuPDF, which is AGPL |
| Parabloom shipped as a separate program | It links MuPDF, so linking it would put the whole app under the AGPL | Linking it; asking the user to install it; writing it again over PDFium |
| The library reaches the computer through traits, and `crates/host` is their one real implementation | The app and the agent server share one way to write and to ask, and the library still compiles for the web | One implementation in each program |
| Only one program does the automatic work on a vault | Two would file the same source twice | |

## Versions held back

`Cargo.lock` descends from GPUI's own. Many versions are the ones GPUI already brings, which keeps the program small.

| Crate | Held at | Why |
|---|---|---|
| `notify` | 7 | 8 needs a `bitflags` that would move GPUI's lock |
| `ureq` | 3.3 | Later versions encrypt with aws-lc, which is more C to build, in place of ring |
| `rustls` | `ring` feature only | The same choice as `ureq` |
| `pdfium-render` | =0.9.8, `pdfium_8179` | The build that `cargo xtask pdfium` downloads |

## Build

| Decision | Why |
|---|---|
| Fat LTO, one codegen unit | 6% smaller than thin LTO, and no slower |
| `opt-level = "s"` for diagrams, formulas, PDF export and D-Bus | Another 6% off, and no gesture is slower. The editor, GPUI, text shaping and search keep full speed: everything at `s` would cost 15% on each keystroke |
| Dependencies optimised in development builds | Text shaping and layout run in most tests |
| `GIT_DEFAULT_HASH: sha256` in the workflows | This repository names its commits by SHA-256, and the checkout action assumes the older names |
| The macOS image is signed ad hoc | There is no Apple Developer account, so it is not notarized |
