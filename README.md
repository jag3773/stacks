# Stacks

Your sources. Your ideas. One home.

Stacks is a fast desktop app for a vault of Markdown notes and a research library, in plain files you own. It is written in Rust on [GPUI](https://www.gpui.rs/) and opens an existing Obsidian vault without conversion.

> **Status: first build under way.** The app edits a vault, and keeps its library: adding, filing, citing, importing. It has not been used by hand on a Mac or on a real vault yet, so try it [on a copy](docs/acceptance.md). There is no release to download; until then, [build it](#build-it) or take the Mac disk image that the [release workflow](https://github.com/jag3773/stacks/actions/workflows/release.yml) keeps for two weeks.

## What the first build covers

- **A note app** forked from [Bref](https://github.com/alarboulletmarin/bref): Markdown styled as you type, wikilinks, backlinks, tags, a graph, tabs and panes, a command palette.
- **A research library** ported from the [Stacks plugin for Obsidian](https://github.com/jag3773/obsidian-stacks): add a source by ISBN, DOI or URL, file PDFs and ebooks, turn highlights into notes, cite as you write.
- **Search inside documents**: a phrase in a PDF, an ebook or an Office file of the vault, with its page.
- **Fast on a large vault**: a persistent index, nothing heavy on the interface thread, lists that draw only what shows.
- **Safe with your files**: files stay the source of truth, writes are atomic, and a note you did not edit keeps every byte.

It syncs a vault between devices through a bucket of your own, encrypted before it leaves the computer; `stacks-sync` does the same on a machine with no window. Later phases add a PDF viewer and a light phone app.

## Build it

You need [rustup](https://rustup.rs/), which installs the right Rust by itself, and on Debian or Ubuntu `clang libfontconfig-dev libwayland-dev libx11-xcb-dev libxkbcommon-x11-dev`.

| Command | Does |
|---|---|
| `make run` | fetches PDFium, which reads PDFs, and Parabloom, which expands highlights, then builds and opens the app |
| `make check` | format, lints, licences, the web build of the pure crates (needs `cargo-deny`) |
| `make test` | the tests (needs `cargo-nextest`, and `cargo xtask pdfium` and `cargo xtask parabloom` once) |

## Read next

| Document | For |
|---|---|
| [docs/design.md](docs/design.md) | What Stacks is, what the first build covers, and why |
| [AGENTS.md](AGENTS.md) | The rules for working in this repository |
| [docs/plans/2026-12-24-first-build.md](docs/plans/2026-12-24-first-build.md) | The first build, task by task |
| [docs/spike-report.md](docs/spike-report.md) | What was tried before building, and what was decided |
| [docs/parity.md](docs/parity.md) | What the forked app lacks beside Obsidian, and the ways it could lose a note |
| [docs/acceptance.md](docs/acceptance.md) | The checks to make on a real vault before the first release |
| [docs/exceptions.md](docs/exceptions.md) | Recorded exceptions to the rules |
| [docs/proposals/](docs/proposals/) | Proposed changes to shared parts of the code |

## Licence

MIT, see [LICENSE](LICENSE).
