# Search inside documents, and a Parabloom command

Status: asked for by the owner on 2027-01-01 ("build these features and validate they are working before opening a new PR"). Applied on that instruction; the changes to shared roots below are to be looked at with the pull request.

## Problem

Two of the three projects Stacks grows out of ([design](../design.md), section 1) are not in the app yet.

1. **RGA Search.** The vault search reads the notes. A sentence that is in a PDF of the vault is not found, and nothing says that PDFs were left out.
2. **Parabloom.** The setting "Command to run on a PDF first" can run it, for who knows its command line. Nothing names Parabloom, and on macOS the setting fails for an app opened from the Dock: the `PATH` it gets has neither Homebrew's folder nor Cargo's.

## Change

**Search inside documents**, as section 10 of the design decided: the text of each document is read once, page by page, into an index keyed by the hash of its content. RGA Search's tests say what is found.

- `crates/logic/src/documents.rs`: what a search finds in pages of text. Pure.
- `crates/pdf/src/reading.rs`: the text of a PDF's pages, some pages at a time, so that whoever else needs PDFium waits for a few pages and not for a book.
- `crates/library/src/formats/reading.rs`: the text of EPUB, Word, OpenDocument, PowerPoint and Excel files, over the archive reader the inbox has.
- `crates/store/src/index/documents/` and `crates/store/migrations/documents.sql`: **a second database**, `documents.sqlite`, beside `index.sqlite`. The vault's index is thrown away when its version moves, and is made again in seconds. Reading a thousand PDFs again takes minutes, so they do not share a file or a version.
- `crates/host/src/documents.rs`: compares the index's files with that database, reads what is new, and answers a search.
- `apps/desktop/src/shell/documents.rs`: does it in the background, and puts the documents found under the notes in the vault search. `shell/mod.rs` gains the module's name.

**Parabloom** comes with the app, at the owner's word ("it's my app, bundle it in"). It stays a program of its own, because it links MuPDF, which is AGPL ([exceptions](../exceptions.md)).

- `cargo xtask parabloom` fetches its release, pinned by SHA-256, as `cargo xtask pdfium` does for PDFium. `make install` puts it in `lib/stacks/`, the macOS bundle in `Contents/Helpers/`. Each release of Stacks carries its source archive.
- `crates/platform/src/companion.rs`: finds the program in the package. Another Parabloom on the computer is not looked for.
- `crates/host/src/parabloom.rs`: runs it on the PDF of a source through the path the setting's command already takes.
- A command, **Expand highlights to whole paragraphs**.
- `crates/platform/src/shell.rs`: commands of the user's look first in the folder of the Parabloom that comes with the app, so that the setting and the command run the same one, then in those of `PATH`, then in the usual folders of Homebrew, Cargo and `~/.local/bin`.

## Alternatives

- Run `rga`, as the plugin does. Three programs to install, an hour for the first pass over a large library, and nothing for the phone to search later. The design chose an index.
- Tables in `index.sqlite`. Each change to the parser of notes would read every PDF again.
- A crate `crates/search`, as section 8 of the design foresaw. It would hold one database with the same rules, place and recovery as the index, which `store` already has.
- Words in the full-text table, as for notes. `view` would not be found in `interview`, which `rga` finds. Groups of three letters do find it.
- Write Parabloom's layout code again over PDFium. Its results were checked against 381 books with MuPDF's blocks of text, and PDFium cuts a page differently: it would be another program, which writes in the user's PDFs, with none of that checking.
- Leave Parabloom for the user to install. It was so at first; the owner refused it.
- Link Parabloom as a crate. The whole app would then be under the AGPL.

## Rules affected

Rule 4 (shared roots): `crates/store` (a module, a migration, and a parameter in `index/schema.rs`: which tables a database holds) and `apps/desktop/src/shell/mod.rs` (a module). Rule 3 gains a row: `documents.sqlite` is written by `crates/store/src/index/documents/`, and only `crates/host/src/documents.rs` asks it to. The CI and release workflows fetch Parabloom. Rule 2 has an exception: an AGPL program is shipped beside the app. No crate is added.

## Known limits

- The Parabloom for Linux needs glibc 2.35 or later (Ubuntu 22.04, Debian 12). On an older system the command fails and says so; the rest of the app is not touched.
- The system's reader opens the document at its start: it cannot be told the page. The built-in viewer of the later phase can.
- A file that iCloud or another sync keeps in the cloud only is downloaded when it is read. Not tested.
- Stopping the app five times during the same part of a document marks it damaged, as a crash would. What was read before that part is still searched.
- Keynote and Pages files are not read, nor is a scan without text.
- The MCP server does not search documents yet.
