# Acceptance

The checks to make before the first release, on a copy of a real vault. The automatic tests use made-up vaults and never ask the network anything. This list is for what they cannot tell: a real vault, a real Mac, the real services.

Write the date and what you saw beside each line. When one fails, note the steps. The fix starts with a test that fails the same way.

## 1. Prepare a copy

Never start on the vault you live in. In a terminal, with your own paths:

```bash
cp -R ~/Vault ~/Vault-trial
cd ~/Vault-trial
git remote remove origin
git add -A
git commit -m "before the trial"
```

If the vault is not in git, run `git init` in place of the `git remote` line.

- **Remove the remote.** Otherwise **Sync the vault** would send the trial to your real repository.
- **Mind the tablet folder.** It is outside the vault, so the copy still names the real one. In the library's settings, point **Tablet folder** at a trial folder before you test it.
- **Leave Obsidian's vault alone.** Open only the copy in Stacks. Do not turn on **File, complete and export by itself** yet, except where a line says so.

## 2. Open it

- [ ] Stacks opens the copy. The notes are listed, and the count looks right.
- [ ] Close it and open it again: the last note is back, and the list is there at once.
- [ ] Your notes look right in both themes: headings, tables, tasks, links, pictures, properties.
- [ ] `git status` shows nothing but `.stacks/`, before you edit anything.

## 3. A day of notes

- [ ] Turn on **Vim keys** and work in it. Note each key that does nothing, or does something else. [The Vim page](../book/src/vim.md) lists what is there.
- [ ] Write a note, link it with `[[`, rename it: the links to it follow.
- [ ] Open a long note and type in the middle of it. Nothing lags.
- [ ] Change properties in the card, and a cell in a `.base` list.
- [ ] Edit the same note in another program while it is open in Stacks. Neither text is lost.
- [ ] Open your own `.base` files and compare them with Obsidian: the same rows, the same order. Stacks names the columns it cannot compute.

## 4. Sources

These ask the real services, which no test does.

- [ ] Add a source by ISBN.
- [ ] Add one by DOI.
- [ ] Add one by web address.
- [ ] Add one you already have: Stacks says so, and offers the note.
- [ ] With the network off, add one: Stacks says it is offline, and keeps what you typed.
- [ ] **Find PDF for current reference** on an open-access article.

## 5. The inbox

Drop each in the inbox folder, then run **Process inbox now**.

- [ ] A PDF of an article.
- [ ] An EPUB.
- [ ] A page saved by your web clipper.
- [ ] A PDF without a DOI or an ISBN: it is filed under its title or its file name.
- [ ] A web clip without an address, and a PDF that needs a password: each stays, with the reason under its name.

## 6. Highlights and the tablet

- [ ] Send a PDF to the trial tablet folder, highlight it in your reading app in several colours, with a comment, and bring it back with **Check tablet folder for returned PDFs**.
- [ ] Do the same with a PDF highlighted in Preview.
- [ ] Extract the same two PDFs with the plugin, in another copy of the vault. Compare the two notes: the text of the highlights, their order, colours, pages and comments.

## 7. Cite and export

- [ ] Type `[@` in a note and cite two sources.
- [ ] **Insert or refresh the bibliography**, in the style you use. Compare it with the plugin's.
- [ ] **Export bibliography**, and use the file as you do now (Pandoc, Quarto or LaTeX).

## 8. Upkeep

- [ ] **Check library health**. Look at five of its lines: is each one true?
- [ ] **Review duplicate references**, and merge one pair.
- [ ] Change several sources at once from the library's list, then undo it.

## 9. What changed

- [ ] `git status` and `git diff` show only what you meant to change. Look for properties put in another order, changed quotes, and changed line endings.
- [ ] `git status --short .obsidian` prints nothing, if git follows that folder. If it does not, compare it with the real vault: `diff -r ~/Vault/.obsidian ~/Vault-trial/.obsidian`, with Obsidian closed since the copy.

## 10. Speed

The targets are for an Apple silicon Mac and a vault of 21,000 notes ([design, section 5](design.md#5-speed)). None has been measured on a Mac yet. What was measured on Linux is on [the performance page](../book/src/performance.md), and is not a substitute. On that machine, shared and with four cores:

- **Met:** what changed since the last launch is known 0.5 to 0.7 s after it.
- **Missed:** a search of the whole vault took 0.4 to 1.2 s, because it reads the files. A key in a note of 5,000 lines took 2.3 to 2.7 ms on average; the 99th percentile was not measured.
- **Close:** the palette opened in 19 to 21 ms over 20,000 notes, then took 4 to 5 ms a letter. The index alone answers a search in 9 to 25 ms.
- **Not measured:** the time until the first frame is on a screen, and a scroll frame of the library's list.

`make bench` prints the times on made-up vaults. It takes several minutes. For your own notes, this opens a temporary copy of the vault and times it:

```bash
STACKS_VAULT=~/Vault-trial cargo nextest run -p stacks --release --run-ignored only --no-capture launching
```

| Action | Target | Your Mac |
|---|---|---|
| Launch to the first frame, with the last note shown | 150 ms | |
| A key in a note of 5,000 lines, 99th percentile | 2 ms | |
| Palette results over 21,000 notes | 16 ms | |
| Search of the vault's text, first results | 50 ms | |
| Look for what changed since the last launch | 1 s | |
| One scroll frame of the library's list, 3,000 sources | 8 ms | |

## 11. The switch

When all of the above holds:

1. Turn off the plugin's automatic processing in Obsidian, on the real vault. Both would file the same source twice.
2. Open the real vault in Stacks, and turn on **File, complete and export by itself** in the library's settings.
3. File a week of sources this way.

After that week, tag the release: `v0.1.0`.
