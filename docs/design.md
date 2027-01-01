# Stacks: design

Stacks is a desktop app for a personal knowledge vault: Markdown notes and a research library, in plain files. This document says what it is and how it must behave. [decisions.md](decisions.md) says why it is built this way, and [exceptions.md](exceptions.md) lists where the code departs from the rules of [AGENTS.md](../AGENTS.md).

It grows out of three projects by the same author and one borrowed base:

- [obsidian-stacks](https://github.com/jag3773/obsidian-stacks), a research library as an Obsidian plugin;
- [obsidian-rga-search](https://github.com/jag3773/obsidian-rga-search), search inside PDFs and other documents;
- [parabloom](https://github.com/jag3773/parabloom), which expands PDF highlights to whole paragraphs;
- [Bref](https://github.com/alarboulletmarin/bref), an MIT-licensed note app in Rust on GPUI, of which Stacks is a fork.

## Goals

1. Open an existing Obsidian vault with no conversion, and run beside Obsidian on the same vault.
2. Keep files as the only source of truth.
3. Stay fast with tens of thousands of notes and thousands of PDFs: meet the [speed budgets](#speed).
4. Carry the whole Stacks library natively, in a [format](#the-library-format) the plugin also reads and writes.
5. Keep AI agents productive in the codebase, through [AGENTS.md](../AGENTS.md).

**Not goals:** a plugin system, a theme marketplace, and editing Excalidraw drawings or Obsidian canvases.

**Never:**

- a database that owns the notes: delete every index and the vault is still complete;
- a change to any file under `.obsidian/`, which belongs to Obsidian;
- a changed byte in a note the user did not edit;
- two owners for one automation: where the Stacks plugin is present, the app's inbox filing, tablet watcher and extract-on-return stay off until the user switches them on;
- two sync systems writing one copy of a vault;
- code under a strong copyleft licence (GPL, LGPL, AGPL) linked into the program.

## The base app

| Feature | Behaviour |
|---|---|
| Editor | Live styling, tabs, panes, command palette |
| Finding | File tree, quick switcher, search and replace in the vault, search inside documents |
| Links | Wikilinks, Markdown links, backlinks, outgoing links, embeds, hover preview, tags, outline, graph |
| Properties | YAML front matter shown as a card and edited one key at a time; untouched keys keep every byte |
| List views | The table layout of a `.base` file, with cells that can be edited |
| Vim mode | Off by default; reads `.obsidian.vimrc` |
| Notes | Templates, daily notes and their calendar, kanban boards, split and merge, random note, word count |
| Drawings | Diagrams saved as SVG, Mermaid, formulas |
| Safety net | Trash and restore, backup archive, git sync on demand |
| Agents | An MCP server over stdio, `stacks mcp` |

The [user guide](../book/src/introduction.md) describes each one as the user meets it.

Every view can be read and used in both the light and the dark theme.

### Language

The interface is in English only, whatever the language of the system. Every interface text still goes through `tr("English", "Français")` in `crates/logic/src/lang.rs`, so that other languages can be offered once the app is stable. Nothing calls `lang::speak` with another language, and the tests run in English.

### The side panel

- The Stacks logo stands at the same height whether the panel is open or folded to its rail.
- The button that shows and hides the panel is always in sight and is one toggle. In the open panel it ends the head row; in the rail it is right under the logo. In a short window the rest of the rail scrolls, and these two do not.

### Reading links, tags and code

One reader, `markdown::read`, gives the links, tags and footnotes of a note to the index, the backlinks, the health page, the agents and the rewriter. One rewriter, `markdown::rewrite`, changes the names and headings asked for and no other byte. Obsidian does not document every case, so these are our choices:

- A comment (`%%` or `<!--`) or a `$$` that nothing closes hides nothing. Opened at the start of a line it may run over blank lines; elsewhere it ends with its paragraph.
- A link in a comment or a formula is not in the backlinks, and a rename leaves it as it is.
- A file at the very path of the link wins, even over one in the same folder: `[[Note]]` means `Note.md` at the top of the vault when there is one.
- `[text](a/b.md)` is looked for from the top of the vault first, then from the folder of the note.
- Case and the encoding of accents do not count. The accents do: `[[Cafe]]` is not `Café`.
- `![300](p.png)` has a text and no size. `![x|300](p.png)` has a size.
- A picture may have spaces in its address without `%20`. A link may not.
- The front matter holds wikilinks, not Markdown links.
- A tag made of digits counts in the front matter, not in the text.
- `[text][label]` and `[[Note#Heading#Subheading]]` are not read. Text indented by four spaces is text.

### List views

A filter of a `.base` file is read into a tree by `crates/logic/src/base/expr.rs`. It knows `file.inFolder("…")`, `file.hasTag("…")`, `file.hasProperty("…")`, `file.ext` and note properties compared to a literal, `.contains(…)`, `.isEmpty()`, and `!`, `&&`, `||` with parentheses. Anything else is kept with its text, named to the user, and never guessed.

### Vim mode

`crates/logic/src/vim/` is a state machine that turns keys into edit operations. It edits nothing and draws nothing. The editor owns the text and calls `feed` for each key:

- Operations run in order. An offset counts in the text as the operations before it left it.
- All the operations of one call are one undo step. From `SetMode(Insert)` to the next `SetMode`, the typing and the change that opened it are one step too.
- After a `Replace`, a `MoveCursor` or a `Select` always says where the cursor goes.
- In visual mode `Select` is the range to paint, and `VimState::head` the end that moves.
- `gj` and `gk` ask the reader, `TextRead::displayed`, where the displayed lines are.
- In insert mode the editor types: `feed` answers `Pass(key)`. On Escape the state reads what was typed from the text itself.
- Logic reads no clipboard. When `wants_clipboard` says yes for a key, the editor calls `set_clipboard` before `feed`.
- What the user does without Vim is told to the state: `select` for a selection made with the pointer, `cursor_moved` and `follow` for a change during an insertion.
- A key that may start a longer mapping is held. While `waiting` is true, the editor may call `timeout` after a second.

## The library

- The app fills empty properties and never overwrites a value the user typed.
- The body of a note belongs to the user. The app rewrites only the text between the two annotation markers.
- Folders, property names, statuses and the citekey pattern are settings.
- On the same PDF the app writes the annotations section the plugin writes, block IDs included, so links into highlights survive and neither tool rewrites the other's output.
- Citations and bibliographies have the same text as the plugin's.
- No copy of a PDF that may hold work found nowhere else is replaced. When the vault's copy and the tablet's both changed, the user chooses and both are kept.
- A lookup that fails still files the source with what is known.

Parabloom comes with the app as a separate program. The app runs it on the PDF of a source with **Expand highlights to whole paragraphs**, or as the optional command before extraction.

- The note is read again before the PDF is replaced, and at each try to write the note. If its PDF is another one by then, the work stops with a message. After **Expand highlights to whole paragraphs**, what was already replaced can still be undone; the optional command offers no undo. A PDF back from the tablet is checked the same way: it comes home, and its highlights are written only if it is still the PDF of the note.
- Undo keeps the PDF (256 MB at most) and the text of the note before and after (64 MiB together). What would go over is refused before it is written, so that a replaced PDF never loses its undo.
- The vault cannot be switched while a library job that cannot be stopped runs: its undo would go with the vault.

### Search inside documents

The text of each PDF, EPUB and Office document is read once, page by page, into `documents.sqlite`, keyed by the hash of its content, so a file that is moved or copied is not read again. A search finds phrases across line breaks, words hyphenated at a line end, and straight quotes for curly ones. Joined letters such as `ﬃ` are spelled out in the text kept and in what is searched, except in a regular expression. It finds a part of a word: `view` is found in `interview`. A document that stops the app five times at the same part is marked damaged, and what was read before that part is still searched. A file that changed is not searched until its new content is read: when it cannot be, because it cannot be opened or PDFium is missing, it counts as not read yet. A search lists at most 200 passages of a document and 5,000 in all, and a passage shows no more than 500 bytes of the match and of its line on each side.

A part of an EPUB or Office document is read up to 32 MB, and 64 MB of text are kept for each document. A document with a listed slide, sheet, chapter, speaker note or shared text that is missing, damaged, encrypted or over these limits is marked as read in part (`Reading::Partly`): what was read is searched, and the vault search lists the document with those it cannot search. A part that the format lets a file leave out, such as the footnotes of a Word document, counts only when it is there and cannot be read. A document of which nothing could be read is marked damaged.

## The library format

This is the contract between two programs that work on the same vault: the Stacks plugin for Obsidian and this app. It says what a library looks like on disk, and which program may write what. A vault moves between the two without conversion. The names and folders shown are defaults; nothing is fixed unless it says so.

### In short

- One Markdown note for each source, in the references folder. Its metadata is in its properties (the YAML block at the top).
- The files that belong to a source (its PDF, its ebook) are ordinary files, linked from the note.
- The text of the note belongs to the user, except what lies between two markers.
- Folders, property names, statuses and file names are settings. Nothing below is fixed unless it says so; the names and folders shown are the defaults.

```
References/smith2020.md                 the reference note
References/attachments/smith2020.pdf    its file
Inbox/                                  what waits to be filed
Stacks.base                             the list view of the library
```

### What makes a note a reference

A reference is an `.md` file in the references folder (`References`) or in any folder under it. The setting is never empty or `/`: every note of the vault would then be a reference that the program may rename and move.

### Properties

The program knows each property by a logical name. The setting `propertyNames` gives the name it has in the notes, so a vault that writes `author` keeps `author`. Properties the program does not know stay as they are.

Who writes:

- **capture**: adding a reference, processing the inbox, completing a note, importing.
- **import**: only the import of a Zotero, BibTeX, RIS or CSL-JSON file.
- **files**: filing or linking an attachment.
- **extraction**: reading the annotations of a PDF.
- **user**: nothing writes it unless the user asks.

| Logical name | Default name | Type | Holds | Written by |
|---|---|---|---|---|
| `citekey` | `citekey` | text | The key that cites the source, unique in the library | capture; "regenerate citekeys" |
| `type` | `type` | text | One of the [types](#types) | capture |
| `title` | `title` | text | The full title, with its subtitle | capture |
| `authors` | `authors` | list of [names](#names) | The main creators | capture |
| `editors` | `editors` | list of names | | capture |
| `translators` | `translators` | list of names | | capture |
| `contributors` | `contributors` | list of names | Anyone else credited | capture |
| `year` | `year` | number | The year, four digits | capture |
| `published` | `published` | date or text | The full date: `2021-05-04`, `2021-05` or `2021` | capture |
| `publisher` | `publisher` | text | The publisher, or the institution of a thesis or report | capture |
| `place` | `place` | text | Where it was published | capture |
| `journal` | `journal` | text | What contains it: a journal, a book, a site, proceedings | capture |
| `volume` | `volume` | text | As printed | capture |
| `issue` | `issue` | text | As printed: `1/2` | capture |
| `pages` | `pages` | text | As printed: `62-77` | capture |
| `edition` | `edition` | text | | capture |
| `series` | `series` | text | | capture |
| `isbn` | `isbn` | text | | capture |
| `issn` | `issn` | text | | capture |
| `doi` | `doi` | text | | capture |
| `url` | `url` | text | | capture |
| `accessed` | `accessed` | date | The day a web source was read | capture, from a web page |
| `language` | `language` | text | A code or a name | capture |
| `abstract` | `abstract` | text | | capture |
| `collections` | `collections` | list of links | The topic notes it belongs to; they need not exist | import; user, by hand or by batch edit |
| `status` | `status` | text | One of the [statuses](#statuses) | capture sets the first one; then the user, extraction and the tablet round trip |
| `attachments` | `attachments` | list of links | [Every file of the source](#attachments) | files; import |
| `added` | `added` | date | The day the note became a reference: `2026-01-31` | capture |
| `zotero` | `zotero` | text | `zotero://select/library/items/ABCD2345` | import |
| `highlights` | `highlights` | number | How many annotations the note holds | extraction |
| `lastHighlighted` | `last_highlighted` | date | The day the annotations last changed | extraction |

The app's list of logical names is in `crates/library/src/properties.rs`, the plugin's in `src/properties.ts`. Dates the program sets itself are the local day, `YYYY-MM-DD`.

Three other properties matter:

- `tags` is Obsidian's own. Only an import adds to it. It has no logical name and cannot be renamed.
- Any property listed in the setting `urlProperties` (`url`, `source`) holds a URL the source was captured from. They are read to recognise a duplicate.
- Properties that start with `kindle-` belong to the Kindle Highlights plugin, which finds its notes by them. They are kept, and move with the highlights when a Kindle note joins a reference.

#### Rules for writing properties

1. A property is written only when there is a value for it. A book never gets an empty `volume`.
2. Only an empty property is filled. A value the user typed is never replaced.
3. The exceptions to rule 2 are asked for, or replace a value a program wrote:
   - "Refresh metadata" shows each change first and writes the ones chosen. It never proposes the citekey, the status, the files or the date added.
   - In a note from a web clipper, the looked-up value replaces the clipped one if the user has not changed it since. The URL and the status are kept.
   - An import told that the file's values win replaces bibliographic properties, never the status or the other workflow ones.
   - Extraction keeps `highlights` and `last_highlighted` right.
   - Merging two duplicates fills what the kept note lacks and joins the lists.
4. Capture never makes a second note for a source: before writing, it looks for a reference with the same DOI, ISBN (its two forms count as one) or URL (without its final `/`). Two computers that file one source at the same moment can still make two notes; the check for duplicates finds them.

#### Types

`book`, `chapter`, `article`, `paper`, `report`, `thesis`, `document`, `reference`, `webpage`, `video`, `audio`, `software`, `presentation`, `image`. A note with another type is still a reference; it is cited as a document.

#### Names

People are written as they are read, as links to their notes when the setting `authorsAsLinks` is on (it is by default): `[[Jane Doe]]`, or `Jane Doe` when it is off. The last word is the family name; particles such as "van" and suffixes such as "Jr." are understood.

A name that this rule would split wrongly also carries its sorted form, written as BibTeX does:

| Written | Means |
|---|---|
| `[[Gabriel García Márquez\|García Márquez, Gabriel]]` | A link, with the split as its alias |
| `García Márquez, Gabriel` | The same, as plain text |
| `[[World Health Organization\|{World Health Organization}]]`, `{World Health Organization}` | Used whole |

An alias with neither a comma nor braces is only display text.

### Statuses

The setting `statuses` is an ordered list, from first to last in the reading workflow: `queued`, `reading`, `reviewing`, `processed`, `shelved`. The names are free. What the program does with a status depends on the role a setting gives it:

| Role | Setting | Default | Effect |
|---|---|---|---|
| New source | `defaultStatus` | `queued` | Given to a source that is added, completed or filed from a file, if it has no status |
| Web clip | `clipStatus` | `shelved` | The same, for a note from a web clipper |
| Send | `sendStatus` | `reading` | Changing a note to it copies its PDF to the tablet folder, when one is set |
| Returned | `returnStatus` | `reviewing` | Set when the PDF comes back from the tablet changed. Empty: the status stays |
| Extracted | `statusAfterExtraction` | none | Set after annotations are written, only if it is later in the list than the note's own status |

`healthStaleStatuses` (`queued`, `reading`, `reviewing`) lists those in which a note is reported when it has not changed for `healthStaleDays` (365).

### Names of files

- The note is named by `filenameFormat`, its files by `attachmentFilenameFormat`. Both are `{{citekey}}`; `{{title}}`, `{{year}}` and `{{author}}` (the first family name) are also understood.
- The citekey follows `citekeyPattern`, `auth.lower + shorttitle(3, 3) + year`: a part of Better BibTeX's language. A key in use, whatever its case, gets a letter: `smith2020a`, `smith2020b`. A key also counts as in use when a reference note has it as its file name.
- Characters some systems refuse, and those that break a link (`\ / : * ? " < > | # ^ [ ]`), become spaces. Spaces are joined, dots at the start and end are removed, and the name is cut at 200 bytes of UTF-8, never inside a character. A name Windows reserves, such as `con`, gets a `_`.
- **Filing never overwrites.** A name in use gets a number: `smith2020 1.pdf`. The first free one is taken. One operation does replace a file: a PDF that comes back from the tablet, or that the pre-extraction command changed, takes the place of the same PDF. If both copies changed, the user chooses and the other is kept beside it.
- A note in a subfolder of the references folder stays in that subfolder when it is renamed.
- Files go to `attachmentsFolder` (`References/attachments`).

### Attachments

`attachments` lists every file of the source as links: `"[[smith2020.pdf]]"`. A link holds the shortest path that leads to the file.

- **The main file** is the one in the first format of `preferredFormats` (`pdf`, `epub`) that the list holds. Of two files in that format, the first listed. If none has a preferred format, the first file of the list. A link that leads nowhere is skipped, and names play no part.
- **The PDF** that extraction and the tablet round trip use is the first PDF of the list, whatever the preferred formats.
- A file the program files goes first when the source has no file in its format yet, last otherwise. The main file of a format is so never replaced by accident.
- A file identical to one the source already has is not filed again.

### The body of the note

A new note's body comes from the template at `templatePath`, or from this one:

```markdown
# {{title}}
{{#abstract}}
## Abstract
{{abstract}}
{{/abstract}}
## Annotations
```

`{{name}}` is a value, and `{{#name}}…{{/name}}` is kept only when there is one. Text that comes from the network is escaped, so that it cannot add links, images or code. After that the body belongs to the user. The program writes to it in three cases only: the annotations section; the highlights of a Kindle note that joins the reference; and the merge of two duplicates, which adds what only the other note had under a heading `## Merged from …`. The last two add text and remove none. Repairing a link, or renaming a file, changes the link where it stands.

#### The annotations section

Exactly these two lines mark it. They are fixed, not settings:

```markdown
<!-- stacks:annotations:start -->
<!-- stacks:annotations:end -->
```

- Each extraction replaces everything between them. What the user writes there is lost; everything outside them is kept byte for byte.
- In a note without both markers, they go under the heading `annotationsHeading` (`## Annotations`), after an empty line. Without that heading, it is added at the end of the note.
- When the PDF holds no annotation, the markers stay, with nothing between them.
- When nothing changed, nothing is written.

Between them is one heading for each page, one level below the annotations heading, then the page's annotations from top to bottom:

```markdown
<!-- stacks:annotations:start -->
### Page 12

> [!quote] Quote · [[smith2020.pdf#page=12|p. 12]]
> The highlighted passage.
>
> > [!note] Comment
> > What the reader wrote on it.

^ann-1x9k2f

<!-- stacks:annotations:end -->
```

- **Callout and label** come from the colour of the annotation, through the setting `colorMap`: lines such as `yellow: quote, Quote`. `default` is for other colours, `note` for sticky notes and text boxes.
- **Page.** The heading and the text of the link use the page's label in the PDF (`Page iv`). The target of the link is its position, counted from 1.
- **Text.** Highlights, underlines, strikeouts and squiggly lines give the text under them. Without a text layer, and for a rectangle, the page is embedded instead: `![[smith2020.pdf#page=12]]`.
- **Comments** follow in a nested callout: the annotation's own, then the replies. A sticky note is its comment.
- **Block ID.** `^ann-` and six characters from `0-9a-z`, computed from the page, the kind and the position rounded to whole points. The same annotation has the same ID at every extraction and in both programs, so a link to it (`[[smith2020#^ann-1x9k2f]]`) survives. The computation is `shortHash` in the plugin's `src/annotations.ts`: changing it breaks users' links.

On the same PDF, the two programs must write the same section. Otherwise each would rewrite the other's.

### The library's base

The setting `libraryBase` names the `.base` file that shows the library. A new one is `Stacks.base`, or `Stacks 1.base` when that name is taken. Both programs read three things from it when the user chooses it:

- the folder it requires (`file.inFolder("…")` in its own filters), which becomes the references folder;
- the note properties it uses;
- the display names it gives them. A base Stacks wrote names each field by its label, so the property names are recovered exactly.

Its views belong to the user. Neither program changes a base after writing it.

The app shows the rows of a base itself. It reads a part of Obsidian's expression language, listed under [List views](#list-views). An expression it does not know is named to the user and filters nothing, so the app may show more rows than Obsidian, and says so.

### Settings

| File | Written by | Read by |
|---|---|---|
| `.obsidian/plugins/stacks/data.json` | the plugin | the plugin; the app, once |
| `.stacks/library.json` | the app | the app |

Both hold one JSON object with the same keys. They are listed with their defaults in the plugin's `src/settings.ts` (`LibrarySettings`), and this section names the ones that shape the vault. `library.json` has one more key, `app`, for what only the app does: `"app": { "automations": false }`. `automations` says whether the app works by itself: files the inbox, completes notes, sends to and watches the tablet folder, takes the highlights of a saved PDF, and writes the bibliography again. `app.exported` names the bibliography file the app wrote, which it may replace.

- On its first run in a vault the app copies `data.json` to `library.json` if there is one. It never writes `data.json`, nor anything else under `.obsidian/`.
- After that copy the two files live apart. **A folder, property name or status changed in one program must be changed in the other**, or they will file the same source in two ways.
- A missing key has its default. So has a key whose value is unusable, such as an empty references folder. A file that stops being a JSON object while the program runs, half written by a sync for example, is ignored and the settings in use are kept.
- The file in the vault may be synced between computers. `tabletFolder` is an absolute path, right on one computer only. `tabletSent` records what was sent to it, and the records of the computer at hand win over those that arrive by sync.
- No secret is ever in these files.
- Before an import changes a note, the app saves its original in `.stacks/backups/`, and the setting `lastImportBackup` names that file. Undoing the import needs it.

Both programs may work on one vault, but only one may do the automatic work, or a source is filed twice. So `automations` starts as false in a vault that has the plugin, and true elsewhere. The plugin's own automatic processing must be off before it is switched on.

### The older `pdf` property

Earlier versions of the plugin linked the PDF in the property `pdf`. It is still read, as the first attachment, and no longer written. "Repair attachment links" moves it into `attachments`. The setting `legacyPdfProperty` holds its name in the vault; settings saved before that setting existed have it as `propertyNames.pdf`.

## Architecture

One Cargo workspace. A crate cannot import what its `Cargo.toml` does not grant, so the compiler holds the layers, and `xtask/tests/graph.rs` holds the tiers. [AGENTS.md](../AGENTS.md) lists the crates, and [ARCHITECTURE.md](../apps/desktop/ARCHITECTURE.md) maps the code.

- **Traits at the edge.** `library` reaches the outside world through traits: `VaultAccess` (notes and files), `LinkResolver` (where a link leads), `Http` (lookups), `Clock`, `PdfReader` and `TabletHost` (the tablet folder, external commands). `logic` and `library` compile for `wasm32-unknown-unknown`, which keeps a web or phone client possible.
- **One host for two programs.** `crates/host` implements those traits on a real computer. The app and the agent server both use it, so there is one way to write a note and one to ask a server.
- **One index, shared.** `host::VaultIndex` is given to the app's lists and to the library. A write of the library is in it when the call returns.

### Writing to a vault

- Every write goes through `store`, which writes a temporary file and takes the place of the old one in one step. A rename never replaces a file.
- A write says what it expects to replace. If the file changed since it was read, the write is refused and the caller merges.
- A file changed on disk while open with unsaved edits is merged three ways. When the same lines changed, both versions are kept, the other one beside the note as a conflict copy.
- One rename runs at a time in a vault, across processes. `VaultIndex::renaming` takes the rename lock, then the index, always in that order. A rename cut short is finished at the next launch.
- At launch, what a killed write left behind is cleaned up, and a file of another program is given back.

### The index

- `index.sqlite` holds links, tags, properties, words and file fingerprints, in the system's cache folder. It is thrown away and made again when its version moves. Raise `version` in `INDEX` (`crates/store/src/index/schema.rs`) when the tables or what the parser keeps change.
- `documents.sqlite` is separate, with its own version, because reading a library of PDFs again takes minutes. Raise the version in `TABLES` (`crates/store/src/index/documents/mod.rs`) when its tables or what is kept of a page change.
- A file's key is `logic::path::VaultPath`: relative, `/` separators, NFC accents. The index also keeps the name as the disk spells it, and files are opened by that name.
- What can be opened is separate from what is indexed. One pure function, `ScanPolicy::judge`, answers for the scan, the watcher and search.

### Diagram files

The source inside a diagram's SVG starts with `version N`. A line this version cannot read is kept and written back. A file of a higher version opens read-only. New data of an element goes on a line of its own, keyed by the element's id, and a file is written with the lowest version that can say what it holds.

## Speed

Files are the truth and the index is a cache. Four rules produce the speed: a persistent index, so a launch compares fingerprints and does not parse every note again; incremental updates from a file watcher, with a slow timer for what it misses; nothing heavy on the interface thread; and lists that draw only the rows on screen.

Targets on an Apple silicon Mac with a vault of 21,000 notes:

| Action | Budget |
|---|---|
| Launch to first frame with the last note shown | 150 ms |
| Keystroke in a 5,000-line note, 99th percentile | 2 ms |
| Quick switcher results over 21,000 notes | 16 ms |
| Vault text search, first results | 50 ms |
| Launch-time change scan of the vault | 1 s |
| Library view over 3,000 references, one scroll frame | 8 ms |

These are targets, and none has been measured on a Mac. CI does not hold them, because its shared runners are too uneven. `make bench` prints the times on made-up vaults. To time a copy of your own vault:

```bash
STACKS_VAULT=~/Vault-trial cargo nextest run -p stacks --release --run-ignored only --no-capture launching
```

The [performance page](../book/src/performance.md) has what was measured on Linux.

## Safety tests

| Test | Asserts |
|---|---|
| Round trip | Open and save every note of a fixture vault with no edits: no file changes by a byte |
| Kill during save | A process killed mid-write leaves the old text or the new text, never a mix |
| Index rebuild | Delete the index, rebuild it, and every query returns the same rows |
| Hands off `.obsidian` | A full session writes nothing under `.obsidian/` |

Tests use made-up vaults and never ask the network anything. They cannot tell whether the real lookup services still answer as recorded, how PDFs highlighted in Preview or on a tablet read, or how the app feels on a real Mac. Try those by hand on a copy of a vault, with its git remote removed and its tablet folder pointed elsewhere.

## Known limits

**Beside Obsidian**

- No folding of headings, no reading view, no spellcheck, no local graph, no unlinked mentions.
- Footnotes and `%%` comments are read but not drawn. HTML is not drawn, except `<u>` and `<mark>`.
- Only the first formula and the first picture of a line are drawn.
- Nested tags are listed flat. Task states other than done and not done are plain bullets.
- `.canvas` files and `.markdown` files are not opened.
- A block gets no `^id` by itself; those already there work.

**Documents**

- Right-to-left and vertical text in a PDF comes out in drawing order.
- A scan without a text layer, Keynote files and Pages files are not read.
- PDFs open in the system viewer, at their start: it cannot be told the page.
- The MCP server does not search documents.
- Parabloom on Linux needs glibc 2.35 or later.

**The rest**

- On Windows, and on disks that cannot exchange two files, another program's save between the last check and the rename is overwritten. It lasts some microseconds.
- A note over 5 MB is listed and can be opened, but its links, tags and properties are not indexed.
- A search of the vault's text reads every file again.
- Undo of a replacement in the whole vault is kept in memory and goes with the program.
- Copied tables and citations are plain text: the clipboard of the pinned GPUI holds no HTML.
- The settings of `.obsidian` are read when the vault opens; a later change counts at the next opening.
- A screen reader cannot use the window ([exceptions](exceptions.md)).
