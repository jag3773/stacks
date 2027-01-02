# Files on disk

A vault is an ordinary folder of plain files. Stacks adds nothing to your notes that another Markdown app could not read.

## Notes

- One `.md` file per note. Notes in subfolders are found too. Hidden folders (`.git`…) are ignored.
- When the vault is your home folder, or a folder that holds it, some folders are left out wherever they are, because programs fill them: `node_modules`, `target`, `vendor`, `venv`, `__pycache__`, `dist`, `build`, `Library`, `Applications` and `AppData`. Other disks mounted in it are left out too. The notes in them are not listed, searched or linked. To work on them, open that folder as [a vault of its own](#several-vaults).
- New notes are created at the top of the vault, or in the selected folder when the tree is on display. In a vault with [Obsidian settings](#settings-of-obsidian), they go where those say.
- A note is saved shortly after you stop typing, and when you switch note or quit. Saving is atomic: a crash never leaves a half-written file.
- A note opens with the cursor at the start of its body, under its title and its front matter. What you type first goes into the text; it does not rename the note.

## Names and renaming

- A new note is named after its first line: `# Groceries` becomes `Groceries.md`. The file follows that line until you leave the note.
- A new note left empty leaves no file behind.
- After that, a file keeps its name when you change the title of the note. To have it follow, turn on **Rename the file when its title changes**, in the settings (Editor). Only a file that already had its title for a name is renamed, once you have left the line of the title.
- Renaming a note from the tree also rewrites its first line, when that line is its name.
- When a note is renamed, from the tree or by its title, the links to its old name are rewritten in every note, those of the front matter included. They keep their `|alias` and `#heading`. If Stacks is stopped in the middle, it finishes at the next start.
- If another note still carries the old name, the links are left alone: they may be meant for it.
- Nothing is ever overwritten. A name already taken is refused.

## Splitting and merging notes

Three commands of the palette (`F10`, then a few letters of the name):

- **Split the note here…** moves the selected text to a new note of the same folder, and leaves a link in its place. With nothing selected, it takes all that follows the cursor. Stacks proposes the first line of that text as the name. A name that a note already has is refused, wherever that note is.
- **Merge the note into another…** adds the text of the open note at the end of the one you choose. Its properties are not added. The links that led to it lead to the other note, and it goes to the trash.
- **Random note** opens one drawn from the whole vault, never a template nor an empty note.

`Ctrl + Z` takes back the text you split; the new note stays. To take back a merge, click **Undo** in its message, or choose **Undo the last merge of notes** in the palette: the note leaves the trash and every link is as before. A note you wrote in since is left as it is, and named.

A link to a heading of the part you split still names the first note.

## Front matter

A YAML front matter is a block that starts on the first line with `---` and ends with `---` or `...`.

- It is shown as a card, whose lines you rewrite in place, or as its text: see [Properties](writing.md#properties). Stacks rewrites nothing in it on its own, except a link to a note you rename (`"[[Groceries]]"`).
- The title of the note is the first line after it.
- Two keys are read:
  - `tags` (`tags: [a, b]`, `tags: a, b`, or a dashed list) count like `#tags` in the text;
  - each name in `aliases` is another name for the note, suggested after `[[` and followed by links, backlinks and the graph.
- Other keys show in the card, and are used by [list pages](boards.md#list-pages) and [kanban boards](boards.md#kanban-boards) (`kanban: true`).

`/meta` inserts a front matter. See [Slash commands](writing.md#slash-commands).

## Pictures, CSV and other files

- **Pictures** are part of the vault. The tree lists them under the notes of their folder, and the graph shows them as squares, linked to the notes that display them. Selecting one shows it in place of the note. It can be renamed (the notes that display it follow), moved or trashed like a note.
- **`.base`** files are listed with the notes of their folder and open as a [list of notes](bases.md).
- **CSV and TSV** files are listed with the notes of their folder and open in a [grid](csv.md).
- **Pictures** shown and listed: `png`, `jpg`, `jpeg`, `gif`, `webp`, `svg`, `bmp`, `tif`, `tiff`, `avif`.
- **Attachments** are listed, found in the palette, linked with `[[name.pdf]]`, and open in the application of your system: `pdf`; video and audio (`mp4`, `m4v`, `mov`, `mkv`, `webm`, `avi`, `mp3`, `m4a`, `wav`, `ogg`, `opus`, `flac`); archives (`zip`, `7z`, `tar`, `gz`, `rar`); documents (`doc`, `docx`, `xls`, `xlsx`, `ppt`, `pptx`, `odt`, `ods`, `odp`, `epub`, `rtf`); text (`txt`, `json`, `xml`, `html`, `log`). See [Dropping files](links.md#dropping-files).
- **Other files** stay in the folder, but Stacks does not list them.

## Changes from other programs

What other programs change in the vault (a sync tool, a script, another editor) is picked up in about half a second, without restarting. Stacks asks the system to report changes (inotify, FSEvents, ReadDirectoryChangesW).

- Notes and folders added, renamed or removed elsewhere show up in the tree, the palette and the graph.
- The note on display is read again when its file changes. If you were typing in that note at that moment, both changes are merged. When both touch the same line, yours stays in the note and the other version goes to a copy beside it, named `(conflict …)`.
- If the file can no longer be read as text at that moment, Stacks does not save over it. It says so, and keeps what you typed in the window until the file is back or moved away.
- A note that cannot be read, or is not UTF-8 text, is marked **unreadable** in the panel, with the reason. Stacks never writes to it.
- Stacks also looks at the vault every 30 seconds, in case an event got lost. When the system cannot watch the folder, it looks every two seconds. See [Troubleshooting](troubleshooting.md#changes-made-elsewhere-show-up-late).

## Backup

Open the settings, **Sync & backup**, or type `back up` in the palette, and choose a folder. Stacks writes there one archive of the whole vault, trash included, named after the vault and the date: `Notes 2026-10-09.tar.gz`. It is numbered if that name is taken. A vault opened through a symbolic link is saved whole; a link inside the vault is saved as a link, without what it leads to.

A folder inside the vault is refused. So is a backup when the vault is your home folder or holds it: your private keys and passwords would go with it.

## Terminal

Type `terminal` in the palette to open the terminal of your system in the folder of the vault:

- Windows: Windows Terminal, or the console;
- macOS: Terminal;
- Linux: the one named in `$TERMINAL`, else the one of the desktop.

Stacks has no terminal of its own.

## Messages

- **Status**: the outcome of an operation (a backup saved, a note restored, a failure) shows at the bottom right, with a spinner while it runs. A message goes away after four seconds (a long one stays a little longer), or as soon as you click it. One with a button, **Undo** for instance, stays twelve seconds or more. While the pointer is over the messages, none of them leaves or moves; the time left runs again when the pointer goes away.
- **Failures** stay twelve seconds, until you click them or press `Esc`. One that happens again keeps its place among the messages, and its twelve seconds start again. They name the file and say why in words (`permission denied`, `not found`, `the disk is full`), never the raw system error.
- **Unreadable things say so**: a Mermaid diagram or a `$$` formula that cannot be drawn, and a picture that cannot be read (a corrupt file, one of 0 bytes), show « Unreadable figure », « Unreadable formula » or « Unreadable image » under their source. A picture opened alone says « Loading… » while a big one is read.
- **A missing or unreadable vault**: a vault that is no longer where the config left it is reported on the welcome page. A vault that cannot be read (no permission) says so in the panel, with the reason and the folder, instead of looking empty, and offers another vault. A folder inside it that cannot be read is marked « unreadable: » with the reason; the rest of the vault opens.
- **Empty lists say so**: an empty tree, tag list or recent list, a note nothing links to, a palette search with no result (or with one letter, too little for the text search), a list page with no row, and a board with no column each show one soft line instead of a blank page.

## Several vaults

Work and personal notes, a shared vault and a private one, one vault per client: Stacks remembers every vault it opens.

- `Ctrl + O` lists them in the palette. The open one is marked with `●` and selected.
- Each row shows how many notes the vault had and when you last used it. Type to filter.
- `Enter` switches. The last row, **Open another folder…**, adds a vault with the folder dialog.
- Each vault gets back what it had on screen: its tabs and panes, its panel, its recent notes, and back and forward.
- Unsaved work stops the switch, as it stops closing the window. A git sync in progress must end first. So must library work that cannot be stopped halfway, such as expanding highlights, so that you can still undo it.

In the list:

- `Alt + Up` and `Alt + Down` move the selected vault.
- `Shift + Delete` takes it off the list. Its folder is never touched; open it again to put it back.
- A vault whose folder is gone (a drive not plugged in, a folder renamed) stays listed, faded. Press `Enter` on it and show Stacks the folder: the vault keeps its name, colour, tabs and recent notes.

In the palette, **Name this vault…** gives it a short name for the list, and **Colour of this vault…** gives it one of five colours. The colour shows as a thin band at the top of the panel or of the rail, so you always know which vault you are writing in. Click the band to switch.

If the vault of last time cannot be found when Stacks starts, the welcome page offers the other vaults it knows.

Two vaults side by side in one window, and searching across vaults, are not possible.

## Settings of Obsidian

Stacks reads a few settings that Obsidian keeps in the `.obsidian` folder of a vault, so that both apps file things in the same place. It has no setting of its own for these. It reads them when the vault opens, and never writes in that folder.

| Setting in Obsidian | In Stacks |
|---|---|
| Default location for new notes | where `Ctrl + N` and a link to a missing note create it. **New note here**, on a folder of the tree, still uses that folder |
| Default location for new attachments | where pasted pictures and files dropped on a note go |
| New link format, Use Markdown links | how Stacks writes a link when you pick a note, a picture or a day, drop a file, or split a note |
| Excluded files | notes left out of the search and the replacement in the vault, the graph, the random note and the notes to read again. They stay in the tree, and links to them work |
| Daily notes: folder, date format, template | [the daily note](daily-notes.md) |
| Templates: folder | one more folder of [templates](daily-notes.md#templates) |

What was changed in Obsidian while the vault was open counts the next time it opens. The settings page shows, under **Files & links**, where new notes and daily notes go.

## Configuration files

Stacks keeps its own state in a configuration folder, outside the vault:

| System | Folder |
|---|---|
| Linux | `~/.config/stacks/` |
| macOS | `~/Library/Application Support/stacks/` |
| Windows | `%APPDATA%\stacks\` |

| File | Holds |
|---|---|
| `config` | the vault, and the notes you opened, most recent first |
| `vaults` | the [vaults you opened](#several-vaults), their names and colours, in your order |
| `session-1`, `session-2`… | what each vault had on screen when you left it: its panel, recent notes, panes and tabs |
| `layouts-1`, `layouts-2`… | the [layouts](tabs-and-panes.md#layouts) you named, for each vault |
| `sync-…` | how each vault is [synced](sync.md): where its bucket is, and your rules. No key |
| `secrets/` | the keys of `stacks-sync`, on a computer where you chose `--key-file` |
| `layout` | the navigation panel and its docks, and the size of the window |
| `commands` | the commands of your vaults' settings that you allowed on this computer |
| `panes` | the panes and their tabs |
| `settings` | the [appearance and other choices](settings.md#the-settings-file) |
| `tables` | the delimiter, encoding and header row you chose for a [CSV file](csv.md#detection) |
| `keys` | the [shortcuts you changed](settings.md#changing-a-shortcut) |
| `update` | the time of the last [update check](updates.md) |
| `crash` | the last crash, with the version of Stacks, to attach to a bug report |

In the vault itself, beside your notes and the files you ask for (a `.base` list, a bibliography you export, a report such as "Stacks health check"), Stacks writes `.stacks-icons` (the [icons](navigation.md#icons) you gave), the `.trash` folder (where `.origins` keeps the place each item had), and, for a vault it [connects to git](sync.md#a-vault-not-in-git-yet), a `.gitignore` that leaves the trash out. [The library](library.md) adds `.stacks/library.json`, its settings, and `.stacks/backups`, a copy of the notes an import of Zotero data changes.
