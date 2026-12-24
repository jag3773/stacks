# Stacks

Your sources. Your ideas. One home.

Stacks is a fast desktop app for a vault of Markdown notes and a research library, in plain files you own. It is written in Rust on [GPUI](https://www.gpui.rs/) and opens an existing Obsidian vault without conversion.

> **Status: design stage.** No code has landed yet. This repository holds the design, the rules for contributors and agents, and the plan for the first build.

## What it will be

- **A note app** forked from [Bref](https://github.com/alarboulletmarin/bref): Markdown styled as you type, wikilinks, backlinks, tags, a graph, tabs and panes, a command palette.
- **A research library** ported from the [Stacks plugin for Obsidian](https://github.com/jag3773/obsidian-stacks): add a source by ISBN, DOI or URL, file PDFs and ebooks, turn highlights into notes, cite as you write.
- **Fast on a large vault**: a persistent index, nothing heavy on the interface thread, lists that draw only what shows.
- **Safe with your files**: files stay the source of truth, writes are atomic, and a note you did not edit keeps every byte.

Later phases add a PDF viewer, search inside documents, sync, and a light phone app.

## Read next

| Document | For |
|---|---|
| [docs/design.md](docs/design.md) | What Stacks is, what the first build covers, and why |
| [AGENTS.md](AGENTS.md) | The rules for working in this repository |
| [docs/plans/2026-12-24-first-build.md](docs/plans/2026-12-24-first-build.md) | The first build, task by task |
| [docs/exceptions.md](docs/exceptions.md) | Recorded exceptions to the rules |
| [docs/proposals/](docs/proposals/) | Proposed changes to shared parts of the code |

## Licence

MIT. See [LICENSE](LICENSE). Stacks builds on Bref, which is also MIT; see [NOTICE.md](NOTICE.md).
