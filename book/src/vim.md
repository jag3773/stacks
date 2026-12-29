# Vim keys

If your fingers know Vim, the notes can answer to its keys. This is off until you ask for it: turn on **Vim keys** in the settings (Editor), or run `vim keys` in the palette. The same command turns it off.

The mode shows at the start of the status line, under the note: **Normal**, **Insert**, **Visual** or **Visual line**. Beside it are the line you type after `/`, `?` or `:`, and what the last command had to say. The keys of a command not finished yet show on the right.

Only the text of a note is in Vim mode. The properties card, the palette, the search bar, tables of CSV files and every other field take letters as they always do.

## What it knows

| Group | Keys |
|---|---|
| Modes | `i` `a` `I` `A` `o` `O`, `v` `V`, `Esc` |
| Moving | `h` `j` `k` `l`, `w` `b` `e`, `0` `^` `$`, `gg` `G`, `{` `}`, `%`, and a count before any of them |
| Finding in the line | `f` `F` `t` `T`, then `;` and `,` |
| By displayed line | `gj` and `gk`: a long line that wraps counts as several |
| Changing | `d` `c` `y` `>` `<` with a motion or an object, `dd` `cc` `yy`, `x` `D` `C` `r` `J` `~` |
| Objects | `iw` `aw`, `ip` `ap`, and `i` or `a` with `"` `'` `(` `[` `{` |
| Put, undo, again | `p` `P`, `u`, `Ctrl + r`, `.` |
| In a selection | the motions, `o` to move the other end, then a command |
| Search | `/` `?` `n` `N` `*`: the matches stay lit until `:noh` |
| Clipboard | `"+` or `"*` before `y`, `d` or `p` uses the clipboard of the system |
| Commands | `:w` saves, `:q` closes the tab, `:wq` does both, `:noh` puts out the matches of a search |

There are no macros, marks, named registers, `:s` or block selection. Keys Stacks does not know do nothing, and the status line says when it does not know a command typed after `:`.

Good to know:

- **Undo**: a command is one step, and so is everything typed between entering insert mode and leaving it.
- **Shortcuts of Stacks** keep working in every mode. The one exception is `Ctrl + r` in normal mode on Linux and Windows, which redoes. To replace in a note, use the palette, or press it in insert mode.
- **Pointer**: text selected with the mouse is a visual selection.
- **`Esc`** in insert mode first closes the list of names, if one is open, or the search bar. Press it again for normal mode.
- **Accents and other scripts**: dead keys and input methods work in insert mode, and in the line after `/` or `:`.
- **Properties**: while the front matter shows as a card, commands do not reach it: `gg` goes to the title, and `dG` leaves the properties alone.
- **`:q`** on the last tab leaves an empty note. It does not close the window.
- **`:w`** is never needed: a note is saved shortly after you stop typing.

## Your mappings

Stacks reads the file `.obsidian.vimrc` at the top of the vault when the vault opens. It is the file the Vimrc plugin of Obsidian uses. Stacks never writes it. A change to it counts the next time the vault opens, or Stacks starts.

```vim
" move by displayed line
nmap j gj
nmap k gk
imap jk <Esc>
set clipboard=unnamed
```

- It understands `nmap`, `imap`, `vmap`, `noremap`, `nnoremap`, `unmap` and `set clipboard=unnamed`, which sends all you yank, delete or change to the clipboard of the system.
- Any other line is left out, with a message that gives the first five such lines and why. The rest of the file still counts.
- A key that may start a longer mapping (the `j` of `jk`) waits one second for the next one, then counts as itself.
