# Reading links, tags and code as Obsidian does

Status: applied on the owner's instruction to keep building and save questions for the end. Review it with the first pull request.

## Problem

Section 2 of the [parity audit](../parity.md) lists what a vault written in Obsidian loses here: links with a folder, links to a heading of the same note, Markdown links to a note, tags in several forms of YAML, and links or tags read inside `~~~` blocks and comments. A rename then leaves some links behind, or rewrites text that is not a link.

Each part of the app read lines on its own, so each had its own gaps. `crates/logic/src/markdown/` and `crates/store` are shared roots, so the change is written down here.

## Change

1. **One reader.** `markdown::read(text)` gives the links, tags and footnotes of a whole note, front matter included. The index, the backlinks, the health page, the agents and the rewriter use it. The editor reads one line at a time with the same code (`links`, `images`).
2. **One rewriter.** `markdown::rewrite` changes the names and headings asked for and no other byte. It reads its own result again: a new name that would change how the text around it reads is not written.
3. **`Link` has a new case, `File`,** for a Markdown link to a file of the vault. `Link::Wiki("#Heading")` is a place in the same note.
4. **The index is rebuilt once** (`schema::VERSION` 2), since what counts as a link changed.
5. **A rename rewrites every form**, and keeps the form. It also protects a link that would reach the renamed file by accident.

## What we chose

Obsidian's documentation does not say what happens here. Each choice can be changed in one place.

- A comment, `%%` or `<!--`, or a `$$` that nothing closes hides nothing. Opened at the start of a line it may run over blank lines; elsewhere it ends with its paragraph.
- A link in a comment or a formula is not in the backlinks, and a rename leaves it as it is.
- A file at the very path of the link wins, even over one in the same folder. So `[[Note]]` means `Note.md` at the top of the vault when there is one.
- `[text](a/b.md)` is looked for from the top of the vault first, then from the folder of the note.
- Case and the encoding of accents do not count. The accents do: `[[Cafe]]` is not `Café`.
- `![300](p.png)` has a text and no size. `![x|300](p.png)` has a size.
- A picture may have spaces in its address without `%20`. A link may not.
- The front matter holds wikilinks, not Markdown links.
- A tag made of digits counts in the front matter, not in the text.
- `[text][label]` and `[[Note#Heading#Subheading]]` are not read. Text indented by four spaces is text, as in the rest of the app.

## Alternatives

- A CommonMark library. It knows neither wikilinks, `%%` nor `#tags`, and reads a whole document where the editor needs one line.
- Leave Markdown links alone when a note is renamed. Obsidian rewrites them, and a vault shared with other tools has many.

## Rules affected

Rule 4 (shared roots). No rule is relaxed.
