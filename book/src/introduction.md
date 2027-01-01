# Stacks

Stacks is a fast, minimal note-taking app. Your notes are plain Markdown files in a folder you choose, styled as you type. It is written in Rust with [GPUI](https://www.gpui.rs), a GPU-accelerated UI framework.

New here? [Install Stacks](install.md), then read [First steps](first-steps.md).

## What it does

| | |
|---|---|
| **Fast** | The window opens without waiting for the vault to be read. A keystroke costs a few milliseconds, even in a note of 5,000 lines. See [Performance](performance.md). |
| **Plain files** | One `.md` file per note, in a folder called the *vault*. An existing folder of Markdown notes works as is, front matter included. See [Files on disk](vault.md). |
| **Styled as you type** | Headings grow, bold and italics render, markers stay visible but dimmed. The file stays plain Markdown. See [Writing notes](writing.md). |
| **Tables** | Cells wrap, `Tab` moves between them, pasting from a spreadsheet works, and a cell that starts with `=` computes. See [Tables and formulas](tables.md). |
| **Linked notes** | `[[links]]`, backlinks, tags, embedded sections and a graph. See [Links, embeds and files](links.md). |
| **Comments** | Annotate a passage without changing it, in a format other apps can read. See [Comments](comments.md). |
| **Daily notes** | One key for today's note, a calendar, templates, and a one-line capture window. See [Daily notes, templates and capture](daily-notes.md). |
| **Tabs and panes** | As many tabs and split panes as the window holds. See [Tabs, panes and docks](tabs-and-panes.md). |
| **Kanban boards and list pages** | A note shown as a board, a folder shown as a table of its notes. See [Kanban boards and list pages](boards.md). |
| **Diagrams** | Shapes, arrows and UML drawn by hand, saved as SVG. See [Diagrams](diagrams.md). |
| **CSV and TSV** | Edited in place, in a grid, up to a million rows. See [CSV and TSV files](csv.md). |
| **Sync** | Your devices stay the same all the time, encrypted through storage of your own. Or one key commits, merges and pushes a vault kept in git. See [Syncing a vault](sync.md). |
| **Keyboard first** | One palette for notes and commands. Every shortcut is listed in the app and can be changed. See [Keyboard shortcuts](shortcuts.md). |
| **Yours to dress** | A dozen themes, fonts built in, any installed font, light and dark. See [Settings and appearance](settings.md). |

Stacks speaks English and French, following the language of your system.

## Conventions in this guide

- Keys are written for Linux and Windows. On a Mac, some differ: see [below](#on-a-mac).
- The keys shown are the defaults. The help panel (`F1`) always shows the ones in effect, and lets you [change them](settings.md#changing-a-shortcut).
- **Bold** names a button, a menu entry or a palette command, as written in the app.

### On a Mac

Read `Cmd` (⌘) for `Ctrl`, and `Option` (⌥) for `Alt`, and for `Ctrl` when moving or deleting by word. The menus and the help panel of the app write the keys with the signs of macOS: `⇧⌘P` is `Ctrl + Shift + P`. These do not follow the rule:

| In this guide | On a Mac |
|---|---|
| `Ctrl + Tab`, `Ctrl + Shift + Tab`, `Ctrl + Shift + Page Up` and `Page Down` | the same, with `Control` |
| `Ctrl + Space`, in a table file | `Control + Shift + Space`: macOS keeps `Control + Space` to change keyboard |
| `Ctrl + M`, the panel on the whole window | `Control + Cmd + B`: `Cmd + M` puts the window in the Dock |
| `Alt + Left` and `Alt + Right`, back and forward | `Cmd + [` and `Cmd + ]` |
| `Alt + Shift + arrows`, from pane to pane | `Cmd + Option + arrows` |
| `Delete`, on a file of the panel | `Cmd + Delete`, as in the Finder |
| `Ctrl + Delete`, in a table file | `Cmd + Delete`, on the selected rows or columns |
| `Delete`, on a card or a property | the `Delete` key, above `Return` |
| `Shift + Delete`, in a list of the palette | `Shift` with that same key |
| `F3` and `Shift + F3` | `Cmd + G` and `Cmd + Shift + G` too, while the search bar has the keys |
| `Home` and `End` | `Cmd + Left` and `Cmd + Right` too; `Cmd + Delete` erases back to the start of the line |

The menu bar holds the main commands, with the keys in effect. **Stacks Guide**, in its Help menu and in the command palette, opens this guide.
