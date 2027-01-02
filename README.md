<p align="center">
  <a href="https://thinkwithstacks.com">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/thinkwithstacks/brand/main/logos/stacks-logo-horizontal-dark.svg">
      <img src="https://raw.githubusercontent.com/thinkwithstacks/brand/main/logos/stacks-logo-horizontal-light.svg" alt="Stacks" width="320">
    </picture>
  </a>
</p>

<h3 align="center">Think with Stacks.</h3>

<p align="center">Your sources. Your ideas. One home.</p>

<p align="center">
  <a href="https://thinkwithstacks.com"><strong>Website</strong></a> ·
  <a href="https://thinkwithstacks.com/docs/getting-started/"><strong>Getting started</strong></a> ·
  <a href="https://thinkwithstacks.com/features/">Features</a> ·
  <a href="https://thinkwithstacks.com/docs/">Documentation</a> ·
  <a href="https://thinkwithstacks.com/obsidian/">Obsidian plugin</a>
</p>

# Stacks: an open-source research library and Markdown notes app

Stacks is a desktop app for Mac and Linux that keeps your research sources and your notes in one place. Every source is a Markdown note, and its PDFs and ebooks sit in ordinary folders on your computer. You own the files, and other programs can open them.

It opens an existing Obsidian vault without converting it. It is written in Rust on [GPUI](https://www.gpui.rs/), and it is free under the MIT license.

> **Stacks is in development, and there is no release to download yet.** You can [build it from source](#build-it). It has not been used by hand on a real vault yet, so open a copy of your notes. To use Stacks for your work today, install [Stacks for Obsidian](https://thinkwithstacks.com/obsidian/).

## What it does

- **Keeps a research library.** Add a source by ISBN, DOI or URL, file its PDF or ebook, and turn highlights into notes.
- **Cites as you write.** Insert citations and bibliographies, and export CSL-JSON, BibLaTeX or BibTeX.
- **Brings your library with you.** Import from Zotero (through its Better BibTeX extension), or from a CSL-JSON, BibTeX, BibLaTeX or RIS file, with a preview first.
- **Edits Markdown notes.** Text is styled as you type, with wikilinks, backlinks, tags, a graph, tabs and panes.
- **Searches inside documents.** Find a phrase in a PDF, an ebook or an Office file in your vault.
- **Syncs through storage you choose.** Stacks Sync encrypts your vault before it leaves the computer and keeps it in your own S3-compatible bucket. [How sync works](https://thinkwithstacks.com/docs/sync/).
- **Protects your files.** Each save replaces a file in one step, and opening a note never changes it. When you rename a note, Stacks updates the links to it in your other notes.

See [all the features](https://thinkwithstacks.com/features/), or how Stacks compares with [Zotero](https://thinkwithstacks.com/compare/zotero/) and [Obsidian](https://thinkwithstacks.com/compare/obsidian/).

## The app and the Obsidian plugin

| | Stacks desktop app | [Stacks for Obsidian](https://github.com/jag3773/obsidian-stacks) |
|---|---|---|
| What it is | An app of its own for notes and references | A plugin that adds a research library to Obsidian |
| State | In development, no release yet | Available in Obsidian's community plugins |
| Runs on | Mac (macOS 13 or later, Apple silicon) and Linux, built from source | Obsidian on computers, phones and tablets (a few features need a computer) |

Both keep one note for each source in the same format, so you can move between them. If you change a folder, a property name or a status in one, change it in the other too.

## Build it

You need [rustup](https://rustup.rs/), which installs the right Rust by itself. A Mac also needs the full Xcode app. Debian and Ubuntu need `build-essential pkg-config clang libfontconfig-dev libwayland-dev libx11-xcb-dev libxkbcommon-x11-dev` and a working Vulkan driver.

```sh
git clone https://github.com/thinkwithstacks/stacks.git
cd stacks
make run
```

| Command | Does |
|---|---|
| `make run` | fetches PDFium, which reads PDFs, and Parabloom, which expands highlights, then builds and opens the app |
| `make check` | checks formatting, lints, comments and licenses, and that the pure crates compile for the web (needs `cargo-deny`) |
| `make test` | the tests (needs `cargo-nextest`, and `cargo xtask pdfium` and `cargo xtask parabloom` once) |

Each run of the [release workflow](https://github.com/thinkwithstacks/stacks/actions/workflows/release.yml) also keeps a disk image for Apple silicon Macs for two weeks. You need to be signed in to GitHub to download it.

## Read next

| Document | For |
|---|---|
| [User guide](book/src/SUMMARY.md) | Every view and setting |
| [docs/design.md](docs/design.md) | What Stacks is and how it behaves |
| [AGENTS.md](AGENTS.md) | The rules for working in this repository |
| [docs/decisions.md](docs/decisions.md) | What was chosen, and why |
| [docs/exceptions.md](docs/exceptions.md) | Recorded exceptions to the rules |

Found a problem, or have an idea? [Open an issue](https://github.com/thinkwithstacks/stacks/issues) or write to [hello@thinkwithstacks.com](mailto:hello@thinkwithstacks.com).

## Credits and license

The editor is forked from [Bref](https://github.com/alarboulletmarin/bref), and the library is ported from [Stacks for Obsidian](https://github.com/jag3773/obsidian-stacks). Stacks is under the MIT license, see [LICENSE](LICENSE). The parts it includes keep their own licenses, see [NOTICE.md](NOTICE.md).
