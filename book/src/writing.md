# Writing notes

What you type is what is saved. Stacks only changes how it looks: markers stay visible but dimmed, and the file on disk is always plain Markdown.

## Markdown

| Type | You get |
|---|---|
| `# `, `## `, `### `… up to `###### ` | headings, six levels |
| `- `, `* `, `+ ` | a bullet list |
| `1. ` or `1) ` | a numbered list, renumbered as you add, remove or indent items |
| `[] ` or `- [ ] ` | a task: click the box or press `Ctrl + Enter` to check it. `- [x] ` is a ticked one, and `*` or `+` work in place of `-`. |
| `[ ]` or `[x]` | a box on its own, in a sentence or in a table cell: click it, or press `Ctrl + Enter` next to it |
| `> ` | a quote |
| `> [!NOTE]` | a colored panel: that line and the quote lines after it |
| `\| a \| b \|` | a table, see [Tables and formulas](tables.md) |
| `` ``` `` then `Enter` | a code block, closed for you |
| `---`, `***` or `___` | a divider |
| `[[Note name]]` | a link to another note, see [Links](links.md) |
| `#tag` | a tag, usable as a filter in the palette |
| `https://…`, `http://`, `mailto:`, `file://` | a link, opened in your browser or the application of your system |
| `![](picture.png)` or `![[picture.png]]` | the picture, under its line, see [Pictures](links.md#pictures) |
| `` ```mermaid `` | a [Mermaid](https://mermaid.js.org) diagram |
| `$x^2$`, `$$…$$`, or lines between two `$$` lines | a LaTeX formula |
| `->`, `<-`, `<->`, `=>`, `<=>`, `!=`, `<=`, `>=` | →, ←, ↔, ⇒, ⇔, ≠, ≤, ≥ |

Some details:

- **Panels**: `NOTE`, `TIP`, `IMPORTANT`, `WARNING` and `CAUTION` each have their color, as on GitHub.
- **Code blocks**: name the language (`` ```rust ``) to get it colored. The copy icon on the first line copies the content of the block.
- **Mermaid**: the diagram is drawn under its block once the cursor has left it. The magnifier next to the copy button shows it full size, to zoom and move around.
- **Formulas**: a formula is drawn under its line, not within the text. Only the first one of a line is drawn.
- **Arrows**: the symbols are shown everywhere except on the line you are editing and inside code.
- **Not rendered**: footnotes and pictures given as a web address are kept as you typed them.

## Properties

The YAML block at the top of a note (its *front matter*) shows as a card under the title: where the note is, then one line for each property, its name and its value. Lists show as chips, `true` and `false` as a box to check, links open with a click.

| Key | You get |
|---|---|
| `Ctrl + ;` | a new property. The names your other notes use are offered as you type. |
| `Up` and `Down` | into the card from the text, along its lines, and out of it again |
| `Left`, `Right`, `Tab` | from the name to the value, and to the next property |
| `Enter`, or a click | rewrite the name or the value. `Enter` or `Tab` keeps it, `Esc` gives up. On a box, checks it (`Space` too). |
| `Ctrl + Enter` | open the link of the value |
| `Delete` | remove the property |
| `Esc` | back to the text |

- A list is typed with commas: `mind, "Clark, Andy"`. Quotes keep a comma inside an item.
- Only that property changes in the file. The others, their order and your comments stay as you wrote them, and `Ctrl + Z` takes a change back.
- **To see the YAML**, use the `<>` button of the card, or "Properties: show the YAML, or the card" in the palette. `Ctrl + Home` pressed twice puts the cursor in it. A value over several lines, or with keys inside it, is edited there.
- YAML that cannot be read is never shown as a card: the note says what is wrong, and shows the text to correct.

## Inline styles

| Type | Key | You get |
|---|---|---|
| `**bold**` | `Ctrl + B` | bold |
| `*italic*` | `Ctrl + I` | italic |
| `<u>underlined</u>` | `Ctrl + U` | underline (Markdown has none, so Stacks uses the HTML tag) |
| `~~struck~~` | `Ctrl + Shift + X` | strikethrough |
| `==highlighted==` | `Ctrl + Shift + H` | highlight |
| `<mark class="green">colored</mark>` | | a colored highlight: `yellow`, `green`, `blue`, `pink` or `purple` |
| `` `code` `` | `Ctrl + Shift + K` | inline code |

- With a selection, the key wraps it in the signs. The same key takes the style off again.
- Without a selection, the signs are inserted and the cursor waits between them.
- Over several lines, each line gets its own signs. Bullets, blanks and code blocks stay as they are.
- `==` does not highlight inside a word, so the `abc==` of an address stays as it is.
- `<mark>` is plain HTML, so other apps still show the text highlighted.
- In a table, a selection over several cells, or a row, column or table taken by its grip, styles the text of each cell (`| **Léa** | **31** |`), never a `|`. Empty cells are skipped. One `Ctrl + Z` undoes the whole gesture.

## The formatting bar

A small bar at the bottom of the note, centered, applies styles with a click: bold, italic, underline, strikethrough, highlight (with a choice of five colors), code, link, then bulleted, numbered and task lists, and a table.

- A button lights up when the selection already has the style. A second click removes it.
- Inside a table, the table button gives way to row and column buttons: add, delete.
- With two panes, only the one you write in shows the bar.
- When the word count needs room, the bar slides left. When the note is too narrow for both, it folds into one button (a letter with an underline) that opens it above the text. In a very narrow window its buttons wrap onto several lines. `Esc` or a click in the text closes it.

**Formatting bar** in the palette shows or hides it. See [Settings](settings.md).

## Lists

- `- `, `1. ` and `[] ` start a list. `Enter` continues it. On an empty item, `Enter` leaves the list.
- Numbering stays in order as you add, remove or indent items.
- `Tab` and `Shift + Tab` indent and outdent the selected lines, or the current list item.
- `Ctrl + Enter` checks or unchecks a task or a `[ ]` box, and turns a bullet into a task. In a table cell, it adds a box.

`Ctrl + Shift + B` turns the selected lines (or the line of the cursor) into a list, then into the next kind each time: bullets, numbered, tasks, plain text.

- The right-click menu and the palette (`bulleted`, `numbered`, `task`, `plain text`) go straight to the kind you want. The same kind again gives back plain text.
- Indentation is kept. A numbered list restarts at 1 on each level. A ticked box stays ticked from one task list to another.
- Headings, tables, quotes and code are left alone.
- One `Ctrl + Z` undoes it. Each kind can get its own key in the help panel.

## Slash commands

Type `/` at the start of a line or of a word: a list offers what can be inserted there.

- Keep typing to filter it by name (`/h2`, `/todo`, `/table`) or by label (`/panel` lists the five panels).
- `Up` and `Down` choose, `Enter` or `Tab` inserts, `Esc` dismisses.

What lands in the note is plain Markdown.

| Command | Inserts |
|---|---|
| `/h1`, `/h2`, `/h3` | a heading |
| `/list`, `/num`, `/todo` | a bullet list, a numbered list, a task |
| `/note`, `/tip`, `/important`, `/warning`, `/caution` | a colored panel |
| `/quote`, `/rule` | a quote, a divider |
| `/code`, `/mermaid`, `/math` | a code block, a Mermaid diagram, a formula, with the cursor inside |
| `/table` | a table, after you chose its size on a grid |
| `/link`, `/image` | `[[` or `![[`, and their suggestions |
| `/date` | today's date (`2026-10-09`), in place |
| `/meta` (also `/tags`, `/alias`) | a YAML front matter at the top of the note, wherever you are, with the cursor between the brackets of `tags: []`. If the note has one, the cursor goes there. |

## Blocks

Pointing at a line shows a grip on its left (`⋮⋮`). A block is a heading, a line of text, a list item with what is indented under it, a quote or a panel, a code block, or a table.

- **Drag the grip** to move the block. A line shows where it lands.
- **Click the grip** to select the block and open its menu: turn it into text, a heading, a list, a quote or a code block; duplicate it; move it up or down; copy, cut, comment or delete it. The comment goes on the first line of the block that has text, after its `#`, `-` or `>`.
- **The `+`** left of the grip adds a line under the block and opens the `/` list.
- `Alt + Up` and `Alt + Down` move the block of the cursor. In a table, they move its row.

Blank lines between blocks travel with them. The first line, the title of the note, stays first.

## Links in the text

- `[text](address)` is a link to an address with a protocol (`https://`, `mailto:`…). A file of the vault is linked with `[[name]]` instead.
- `Ctrl + K` makes the selection a link, `[text](address)`; the `#` or `-` of its line stays outside. On a link, it selects the address, or the note of a `[[link]]`, to change it.
- A link holds on a single line. Over several lines, or in a code block, Stacks says why it makes none. It does not work over several cells of a table.
- `Ctrl + V` over a selection: a pasted address makes it a link.
- `Ctrl + click` opens a `[[link]]`, a `#tag`, a URL or a `[text](address)` link.

Links between notes are covered in [Links, embeds and files](links.md). Type `[@` to [cite a source](library.md#cite-a-source) of your library.

## Several cursors

- `Ctrl + D` selects the word under the cursor. Pressed again, it adds a cursor on its next occurrence.
- `Alt + click` adds a cursor where you click (not in a table).

What you type, delete or move then applies to every cursor, and one undo undoes it for all. Copy and cut take every selection, each on its line. `Esc` goes back to one cursor.

## Outline

`Ctrl + Shift + O` (or **Outline of the note** in the palette) lists the headings of the note, indented by level. The section the cursor is in is selected.

- Type to filter.
- `↑` and `↓` show each heading in place as you move.
- `Enter` leaves the cursor there. `Esc` puts it back where it was.

Headings inside code blocks are not listed.

## Copy and share

- **Share / Export**, at the right of the status line or in the command palette, opens the menu for the current document. With several panes, the button is for the document above it. Its default shortcut is `Ctrl + Alt + E`. Use arrows, `Enter` and `Esc`.
- **Copy note as Markdown** copies the original Markdown, including front matter and comments.
- **Copy note as plain text** removes presentation using the rules below.
- **Save a Markdown copy…** and **Save a text copy…** ask for a destination. A file is never replaced, even after the system dialog confirms it: the copy gets a number (`Note 2.md`), and the message gives its name.
- These actions use the **whole note**, including unsaved edits. A selected passage does not change their scope. The original path, text and unsaved state stay as they were.
- Saving publishes a complete copy atomically. On a disk that cannot do so in one step, such as many USB keys, a copy stopped halfway (the app is killed, the key is pulled out) can leave an empty file with its name and a hidden one beside it, but never a part of the copy under its name.
- A message confirms a copy or saved file, or explains a failure. Cancelling the destination dialog writes nothing.
- `Ctrl + Shift + C` still copies the code block the cursor is in, otherwise the whole note as Markdown. `Ctrl + C` copies the selected passage.

### Plain-text rules

- Headings and quotes lose their leading markers. Inline bold, italic, underline, strike and highlight lose their formatting markers.
- List indentation, numbering and task boxes (`[ ]`, `[x]`) stay readable.
- Links keep their label and destination: `label (address)`. Internal links keep their target, including a section; an alias is followed by that target.
- Markdown tables become tab-separated rows, without the separator row. Values stay as written, including formulas.
- Code keeps its text and indentation. Inline backticks and matching code fences are removed. An unclosed fence keeps the remaining code. Backtick and tilde fences are supported.
- Images become `[image: label (path)]`; embeds become `[embed: target]`, with any alias. No image or embedded document is read or expanded.
- Closed front matter and HTML comments are omitted. Stacks comments keep the annotated text and omit the discussion. Code keeps comment-like text literally.
- Horizontal rules become blank lines. Unknown syntax stays literal. Line endings become LF; Unicode and paragraph breaks are preserved.

### Portability

Copies contain the document alone. Relative image paths, relative links, internal links and embeds still depend on the vault and its folder layout. Moving a copy elsewhere may break them. Sharing does not bundle attachments or rewrite references into a self-contained document.

## Save as PDF

**Save the note as PDF…** in **Share / Export** or the command palette (`F10`, then `pdf`) asks where to save the note of the active tab, and writes an A4 PDF there, ready to send. No shortcut by default: one can be given in the shortcuts page (`F1`).

- **What is printed**: the note as written now, unsaved edits included; the file of the note is not touched. The front matter is left out.
- **The look**: the light theme on white paper, whatever the theme of the window. Titles in Space Grotesk, text and code in the fonts chosen in the [settings](settings.md), 20 mm margins, the page number at the bottom.
- **The text stays text**: it can be searched, selected and copied in a PDF reader. Letters the app's fonts lack (Japanese, Korean, Hebrew…) are taken from the fonts of the system. Web links can be clicked; `[[links]]` are printed as their text.
- **Pictures and figures**: PNG, JPEG and GIF pictures, SVG files, Stacks diagrams, Mermaid diagrams and `$$` formulas are drawn in, shrunk to fit the page. An embedded section (`![[Note#Heading]]`) is printed under a bar, once (an embed inside it stays a link).
- **Pages**: a line, a picture or a table row is never cut by a page break, and a heading always goes with the line after it. A long code line or a word longer than the page goes to the next line wherever it must. A table too wide for the page shares the width between its columns, and its cells wrap.
- **The name**: the PDF never replaces a file. If the name is taken, a number is added (`Note 2.pdf`); without `.pdf`, the extension is added. The message at the bottom says the name written.
- **What is not printed is said**: a picture that is missing, damaged or in another format (WebP, BMP, TIFF, AVIF, a web address), a note embedded that cannot be found, a diagram the engine cannot read. Each is replaced on the page by *[Not printed: …]* and listed in the message.

Limits:

- **Emoji**: colour emoji cannot go in a PDF font; each one is printed as `□` and counted in the message.
- **Inline formulas** (`$x^2$`) are printed as written; only `$$` formulas are drawn.
- A table row taller than a page runs off it, and the header row is not repeated on the next page.
- Only a note is saved as PDF, not a table, a diagram or a picture shown in its place.

## Editing keys

| Key | Action |
|---|---|
| `Ctrl + Z`, `Ctrl + Shift + Z` (or `Ctrl + Y`) | undo, redo. A change made to the open note by another app, or in a list, is a step of its own. |
| `Ctrl + ←` `→`, `Ctrl + Backspace` | move, delete by word |
| `Ctrl + Home`, `Ctrl + End` | start, end of the note |
| `Cmd + Delete` (macOS) | delete to the start of the line |
| `Ctrl + A` `C` `X` `V` | select all, copy, cut, paste. While the properties show as a card, select all takes the text and leaves them. |
| Double click, triple click | select a word, a line. Keep dragging to extend by words, by lines. |
| `Ctrl + +` (or `Ctrl + =`), `Ctrl + -`, `Ctrl + 0` | bigger, smaller, default text size |
