# Lists of notes (`.base` files)

A `.base` file is a list of notes: which ones, in what order, with which properties as columns. It is the format of Obsidian's bases, and the same file works in both. Stacks shows it as a table, one row per note, and never changes it.

**To make one**, run `New base` from the palette, or right click a folder and pick **New base here**. The list holds the notes of the folder, with the four properties your vault uses most. To choose other notes or columns, change the file in a text editor or in Obsidian: the table follows.

## Move and open

| Key | Action |
|---|---|
| Arrows, `Page Up`, `Page Down`, `Home`, `End` | move by row, by cell, by screen, to the ends |
| `Enter` | open the note; `Shift + Enter` opens it to the side |
| `F2` | rewrite the cell, or check its box |
| `Alt + Page Down`, `Alt + Page Up` | next, previous view of the base |

A click on the name opens the note, and a click on a link in a cell follows it; with `Ctrl + Shift` they open to the side. When you come back with `Alt + Left`, the list is as you left it.

In a narrow pane, the filter and the buttons go under the title, so that the title can be read whole.

## Filter and sort

- **Type** to filter: the rows that hold the text in any cell stay. `status: read` looks in one column, by its title. `Down` or `Enter` goes back to the rows, `Esc` clears the filter.
- **Click a column title** to sort up, again to sort down, once more for the order of the base. `Alt + Up` and `Alt + Down` sort by the column you are in. The sort belongs to the window: the file is not changed.
- The line at the bottom says how many notes are shown, and of how many.

## Rewrite a property

Click a cell, or press `F2`: `Enter` keeps what you typed, `Esc` gives up. Only that property changes in the note. Its comments, the order of its properties and its text stay as they were. A list is typed with commas between its items.

In a column of yes and no, a click checks the box or clears it. A note without the property shows a paler box, and a click on it writes `true`. A column where no row says yes or no yet is typed in, like any other: type `true` or `false` in one cell, and the others have their boxes.

A note that is open in a tab changes there, and you can undo it there. A note that is not open is written at once, and there is no undo. A value of several lines, or front matter that cannot be read, is not rewritten, and Stacks says why. The same goes for a value that another program changed while you typed, and for a property the note writes with other capitals (`Status` for `status`). The name of the note and what is about its file (folder, size, date) are not rewritten from here.

## Select several notes

`Space` selects a note, `Shift` with the arrows or a click, on a name too, selects a range, `Ctrl + A` takes every row shown. The boxes at the left do the same; the one above them takes every row shown, and once they are all taken lets them go. A bar under the rows then offers what can be done with the selected notes: **Copy links** (`Ctrl + C`). A note that shares its name with another gets a link with its path. When they are sources of your [library](library.md#change-many-sources-at-once), it also offers to edit them, to merge them (two or more), to copy their citations or their bibliography, and to extract their highlights. Notes that the filter hides stay selected, and the bar counts them.

## What Stacks understands

- **Filters**: `file.inFolder("…")`, `file.hasTag("…")`, `file.hasProperty("…")`, `file.ext`, a property compared with a value (`==`, `!=`, `<`, `>`, `<=`, `>=`), `.contains(…)`, `.isEmpty()`, with `and`, `or` and `not`.
- **Columns**: the properties of the note, and `file.name`, `file.path`, `file.folder`, `file.ext`, `file.size`, `file.mtime`, `file.tags`.
- **Formulas**: `file.asLink(…)` and a property alone.
- **Views**: their filters, columns, sort, groups and limit.

Anything else is named above the table. A filter that Stacks does not know keeps every note, and a column it cannot compute stays empty. Cards and other layouts show as a table.

Only notes are listed: not pictures or other files, and not the notes of the templates folder.
