# The library format

This is the contract between two programs that work on the same vault: the Stacks plugin for Obsidian and this app. It says what a library looks like on disk, and which program may write what. A vault moves between the two without conversion.

Everything here comes from the plugin's code. Where the plugin's planning notes and its code disagree, the code is right and the difference is listed under [Older names](#older-names).

## In short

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

## What makes a note a reference

A reference is an `.md` file in the references folder (`References`) or in any folder under it. The setting is never empty or `/`: every note of the vault would then be a reference that the program may rename and move.

## Properties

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

### Rules for writing properties

1. A property is written only when there is a value for it. A book never gets an empty `volume`.
2. Only an empty property is filled. A value the user typed is never replaced.
3. The exceptions to rule 2 are asked for, or replace a value a program wrote:
   - "Refresh metadata" shows each change first and writes the ones chosen. It never proposes the citekey, the status, the files or the date added.
   - In a note from a web clipper, the looked-up value replaces the clipped one if the user has not changed it since. The URL and the status are kept.
   - An import told that the file's values win replaces bibliographic properties, never the status or the other workflow ones.
   - Extraction keeps `highlights` and `last_highlighted` right.
   - Merging two duplicates fills what the kept note lacks and joins the lists.
4. Capture never makes a second note for a source: before writing, it looks for a reference with the same DOI, ISBN (its two forms count as one) or URL (without its final `/`). Two computers that file one source at the same moment can still make two notes; the check for duplicates finds them.

### Types

`book`, `chapter`, `article`, `paper`, `report`, `thesis`, `document`, `reference`, `webpage`, `video`, `audio`, `software`, `presentation`, `image`. A note with another type is still a reference; it is cited as a document.

### Names

People are written as they are read, as links to their notes when the setting `authorsAsLinks` is on (it is by default): `[[Jane Doe]]`, or `Jane Doe` when it is off. The last word is the family name; particles such as "van" and suffixes such as "Jr." are understood.

A name that this rule would split wrongly also carries its sorted form, written as BibTeX does:

| Written | Means |
|---|---|
| `[[Gabriel García Márquez\|García Márquez, Gabriel]]` | A link, with the split as its alias |
| `García Márquez, Gabriel` | The same, as plain text |
| `[[World Health Organization\|{World Health Organization}]]`, `{World Health Organization}` | Used whole |

An alias with neither a comma nor braces is only display text.

## Statuses

The setting `statuses` is an ordered list, from first to last in the reading workflow: `queued`, `reading`, `reviewing`, `processed`, `shelved`. The names are free. What the program does with a status depends on the role a setting gives it:

| Role | Setting | Default | Effect |
|---|---|---|---|
| New source | `defaultStatus` | `queued` | Given to a source that is added, completed or filed from a file, if it has no status |
| Web clip | `clipStatus` | `shelved` | The same, for a note from a web clipper |
| Send | `sendStatus` | `reading` | Changing a note to it copies its PDF to the tablet folder, when one is set |
| Returned | `returnStatus` | `reviewing` | Set when the PDF comes back from the tablet changed. Empty: the status stays |
| Extracted | `statusAfterExtraction` | none | Set after annotations are written, only if it is later in the list than the note's own status |

`healthStaleStatuses` (`queued`, `reading`, `reviewing`) lists those in which a note is reported when it has not changed for `healthStaleDays` (365).

## Names of files

- The note is named by `filenameFormat`, its files by `attachmentFilenameFormat`. Both are `{{citekey}}`; `{{title}}`, `{{year}}` and `{{author}}` (the first family name) are also understood.
- The citekey follows `citekeyPattern`, `auth.lower + shorttitle(3, 3) + year`: a part of Better BibTeX's language. A key in use, whatever its case, gets a letter: `smith2020a`, `smith2020b`. A key also counts as in use when a reference note has it as its file name.
- Characters some systems refuse, and those that break a link (`\ / : * ? " < > | # ^ [ ]`), become spaces. Spaces are joined, dots at the start and end are removed, and the name is cut at 200 bytes of UTF-8, never inside a character. A name Windows reserves, such as `con`, gets a `_`.
- **Filing never overwrites.** A name in use gets a number: `smith2020 1.pdf`. The first free one is taken. One operation does replace a file: a PDF that comes back from the tablet, or that the pre-extraction command changed, takes the place of the same PDF. If both copies changed, the user chooses and the other is kept beside it.
- A note in a subfolder of the references folder stays in that subfolder when it is renamed.
- Files go to `attachmentsFolder` (`References/attachments`).

## Attachments

`attachments` lists every file of the source as links: `"[[smith2020.pdf]]"`. A link holds the shortest path that leads to the file.

- **The main file** is the one in the first format of `preferredFormats` (`pdf`, `epub`) that the list holds. Of two files in that format, the first listed. If none has a preferred format, the first file of the list. A link that leads nowhere is skipped, and names play no part.
- **The PDF** that extraction and the tablet round trip use is the first PDF of the list, whatever the preferred formats.
- A file the program files goes first when the source has no file in its format yet, last otherwise. The main file of a format is so never replaced by accident.
- A file identical to one the source already has is not filed again.

## The body of the note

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

### The annotations section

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

## The library's base

The setting `libraryBase` names the `.base` file that shows the library. A new one is `Stacks.base`, or `Stacks 1.base` when that name is taken. Both programs read three things from it when the user chooses it:

- the folder it requires (`file.inFolder("…")` in its own filters), which becomes the references folder;
- the note properties it uses;
- the display names it gives them. A base Stacks wrote names each field by its label, so the property names are recovered exactly.

Its views belong to the user. Neither program changes a base after writing it.

The app shows the rows of a base itself. It reads a part of Obsidian's expression language, listed at the top of `crates/logic/src/base/expr.rs`. An expression it does not know is named to the user and filters nothing, so the app may show more rows than Obsidian, and says so.

## Settings

| File | Written by | Read by |
|---|---|---|
| `.obsidian/plugins/stacks/data.json` | the plugin | the plugin; the app, once |
| `.stacks/library.json` | the app | the app |

Both hold one JSON object with the same keys. They are listed with their defaults in the plugin's `src/settings.ts` (`LibrarySettings`), and this document names the ones that shape the vault. `library.json` has one more key, `app`, for what only the app does: `"app": { "automations": false }`. `automations` says whether the app files the inbox, watches the tablet folder and completes notes by itself.

- On its first run in a vault the app copies `data.json` to `library.json` if there is one. It never writes `data.json`, nor anything else under `.obsidian/`.
- After that copy the two files live apart. **A folder, property name or status changed in one program must be changed in the other**, or they will file the same source in two ways.
- A missing key has its default. So has a key whose value is unusable, such as an empty references folder. A file that stops being a JSON object while the program runs, half written by a sync for example, is ignored and the settings in use are kept.
- The file in the vault may be synced between computers. `tabletFolder` is an absolute path, right on one computer only. `tabletSent` records what was sent to it, and the records of the computer at hand win over those that arrive by sync.
- No secret is ever in these files.
- Before an import changes a note, the app saves its original in `.stacks/backups/`, and the setting `lastImportBackup` names that file. Undoing the import needs it.

Both programs may work on one vault, but only one may do the automatic work, or a source is filed twice. So `automations` starts as false in a vault that has the plugin, and true elsewhere. The plugin's own automatic processing must be off before it is switched on.

## Older names

- **`pdf`.** Earlier versions linked the PDF in this property. It is still read, as the first attachment, and no longer written. "Repair attachment links" moves it into `attachments`. The setting `legacyPdfProperty` holds its name in the vault; settings saved before it existed have it as `propertyNames.pdf`.
- **`owned`** is in the plugin's planning notes but is no field of either program. An import can set it through a tag rule, as it can any property.
- **`Library.base`** was the name of the library's base.
