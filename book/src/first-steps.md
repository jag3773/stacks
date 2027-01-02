# First steps

## Choose a vault

On first launch, Stacks asks for a **vault**: the folder that holds your notes.

- **Start in ~/Documents/Notes** creates it there, or in your home folder if you have no `Documents`. A folder already there is opened as it is.
- **Open another folder…** picks an existing one. Dropping a folder on the welcome screen does the same.
- **Clone a vault from a git address…** fetches a vault kept in git. See [Syncing a vault](sync.md).

If one of these cannot be done, a message at the bottom of the screen says why. A clone under way is said there too.

That is the only setup. Stacks remembers the vault and the last note you had open. `Ctrl + O` changes the vault at any time, and lists the [vaults you opened before](vault.md#several-vaults).

On Linux, you can put Stacks one key away: bind the command `stacks` in your desktop settings (GNOME: Settings → Keyboard → Custom Shortcuts).

## Write

Start typing. The first line is the title of the note, and the name of its file. There is no save button: notes are written to disk as you type. See [Files on disk](vault.md) for how files are named and saved.

`Ctrl + N` creates a new note. `Ctrl + J` opens today's note, or creates it.

The status line, under the note, says whether everything is saved (`Saving…` while you type, `Not saved` after a write that failed). At its right it counts the words and characters of the note, or those of the selection. Characters are counted as written, Markdown markers included, line ends excluded.

## The blank page

An empty note shows, under the line you write on:

- today's date (a click opens the note of the day);
- the keys that matter;
- what to read again: the daily notes of a week, a month and a year ago, and one note you have not touched for a month or more, a different one each day.

A click opens any of them. The first key you type clears the page.

## Find anything: the palette

`Ctrl + P` opens the palette. Type to search, `Enter` opens the selected note.

- Notes whose name matches come first. CSV tables, pictures and diagrams are found by their file name too (`contacts.csv`).
- Then come the notes whose text contains every word you typed (from two letters), with the line where the first word appears.
- Each row shows the note's folder and, on the right, how long ago it was written. A line of keys under the list reminds the main gestures.
- Commands and settings are found too, by the words of their name or by another name they have: `add reference` finds **Add source**. They come after the notes named by what you typed.
- If no note has that name, **Create** makes it. A command that has every word you typed comes before it, so `Enter` runs the command rather than making a note.
- `#` lists the notes carrying a tag.
- `>` switches to the command palette: `>bold`, `>delete row`.

With nothing typed, on a CSV table or in a table of a note, the palette offers their gestures under the recent notes.

## Every command: the command palette

`F10` (or `Ctrl + Shift + P`, or the logo at the top of the panel or of the rail) opens the command palette. It lists every command the current view can do, with an icon, a short name and its keys. Commands are grouped, and those of what you are on (a block, a table, a diagram) come first. The settings (`font`, `page width`…), the templates and the update check are there too. The list scrolls with the wheel, and follows the arrows.

Type to find a command by what it does, then `Enter` runs it where you were. Any word of its name works, accents ignored. Names that start with what you typed come first, then those with a word that does:

- `folder` offers **New folder**;
- `table` offers the settings of the CSV table on display (delimiter, encoding, header row, copy as, export);
- `diagram`, `theme`, `font` and `update` offer theirs too.

## Every shortcut: the help panel

`F1` (or `Ctrl + /`) opens the list of shortcuts, on the keys of what is on display: a CSV table, a diagram, a table of the note.

- A link per section sits at the top.
- Type to search, by key or by effect (`ctrl+p`, `graph`). `Esc` empties the search, then closes.
- Click the keys of a row to [change them](settings.md#changing-a-shortcut).
- At its foot: the version of Stacks, and links to its source and to its Ko-fi page.

The full list is also in [Keyboard shortcuts](shortcuts.md).

## Menus

A right click in a note opens a menu: open the link under the pointer or copy its address, cut, copy, paste, bold, italic, underline, strikethrough, highlight, code, make or edit a link, comment (or resolve the comment under the pointer), and turn the lines into a bulleted, numbered or task list, or plain text.

`Shift + F10` (or the `Menu` key) opens the same menu at the cursor. In the panel, it opens the menu of the selected line. Arrows, `Home` and `End` walk it, `Enter` runs, `Esc` closes and gives the keys back.

The menus show, beside each action, the shortcut that does the same. Pointing at an icon of the rail or of a bar names it, with its shortcut.

## Quit

`Ctrl + Q` quits. Stacks reopens with the panel, tabs and panes as you left them.
