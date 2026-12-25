# Bref v0.4.9: parity, data safety and home-directory audit

Task 4, step 1 of the first-build plan. Source: [Bref](https://github.com/alarboulletmarin/bref) at commit 747655a (v0.4.9). Paths are relative to its `src/` unless they start with `book/`. Short names: `vault.rs` is `platform/vault.rs`; `mod.rs`, `front.rs` and `lists.rs` are in `logic/markdown/`. Date: 2026-12-24.

## How to read the claims

- **[ran]**: I ran Bref's own unmodified source in a small program, not kept in this repository, and saw the result.
- **[read]**: I read it in the source at the line given. I did not start the GUI, so nothing here is checked on screen.
- **[inferred]**: follows from what I ran or read, but not observed.
- **[unverified]**: needs a check on another machine.

Section 1 and 2 rows with no label are [read]. To repeat the runs: build `probe` with cargo, then `probe case|bytes|text|scan <folder>`; `probe/mkhome.py` builds the test home.

What the probe can and cannot show:

- It ran on Linux. No macOS machine and no case-insensitive disk was available. The case and accent tests used a library, `probe/ci.c`, that imitates such a disk for `open`, `rename` and `unlink`. **Repeat them on a real Mac before relying on them.**
- Timings are from this shared 4-core Linux machine, with warm file cache and made-up notes, in a release build without Bref's LTO setting. They show scale. They do not test the Mac budgets.

## The short version

1. **Fix before anyone opens a real vault.** Changing only the case of a title (`# plan` to `# Plan`) deletes the note in the imitation of a Mac disk (D1). Renaming onto a name spelled with a different accent encoding overwrites another note (D2).
2. **Editing a note's top heading renames its file**, even if the two never matched, with no setting to stop it (D3). In a home folder this renames `README.md`.
3. **Obsidian gaps users meet first, still open:** footnotes, `%%` comments, folding and a reading view. Path links, links to a heading, relative Markdown links, `.obsidian` settings and image sizes are done.
4. **A home folder works for a scan, but is not safe or pleasant.** Test tree: 51,000 notes, 343 MB of memory, 2.5 to 3.0 s to scan, about 0.5 s to rebuild the file tree. In a small test folder, connecting git committed and pushed a stand-in `.ssh/id_ed25519` file [ran]. **Now refused**, and the backup too (`platform::config::holds_home`).
5. **The plan's `VaultPath` needs one change now.** It is NFC-normalized text, so on Linux it cannot open a file whose name on disk is NFD. See H2.

## 1. Design section 6, row by row

| Feature | State | What is missing | Evidence |
|---|---|---|---|
| Live styling editor | has | Folding of headings and lists, reading or source view, spellcheck | commands `shell/command_table.rs:108-136, 267-310`; no fold code found by grep |
| Tabs, panes | has | Nothing found | `shell/command_table.rs:457-517` |
| Command palette | has | Nothing found | `shell/command_table.rs`, `views/palette.rs` |
| File tree | has | Whole tree is rebuilt after each index change | `logic/tree.rs:23`, `shell/sidebar.rs:808, 1344` |
| Quick switcher | has | Builds an entry for every note and file each time it opens | `shell/palette_open.rs:92-119` |
| Vault search and replace | has | Replace works from memory, not from disk (D5). Undo is lost on quit | `shell/search.rs:247-345` |
| Wikilinks | partial | Path links, `.md` in a link, `[[#Heading]]` in the same note and `alias:` work. Of two notes with one name, a plain name opens the one nearest the top of the vault, not the one of the same folder | `logic/wiki.rs`, `store/index/names.rs` |
| Backlinks | has | Unlinked mentions. If two notes share a name, only the first gets backlinks | `logic/wiki.rs:42`, `shell/sidebar.rs:138` |
| Outgoing links | has | In the pane beside the note, under the notes that link to it. Agents can ask for them too | `shell/linked.rs`, `mcp/tools` |
| Embeds | partial | Only when alone on a line. PDF, audio and video | `logic/embed.rs:50` [ran] |
| Tags | partial | Panel is flat; counts are exact-match. YAML gaps are in section 2 | `logic/tree.rs:99`, `shell/sidebar.rs:549` |
| Outline | partial | A palette list, not a panel that stays open | `shell/command_table.rs:318` |
| Graph | has | Whole vault only, no local graph | `views/graph.rs`, `logic/graph.rs` |
| Hover preview | has | Text only: a picture or an attachment shows nothing. Links in the property card have none | `shell/glance.rs` |
| Properties: read | has | Shown as a card, read as YAML; YAML that cannot be read is said, and shown as text. A list page still reads its cells by hand: no nested keys, and a comma in quotes cuts a value | `logic/front/read.rs`, `views/editor/front.rs`; `front_values` in `logic/markdown/front.rs` |
| Properties: edit | has | In the card, a `.base` list or a list page; the other keys, their order and the comments stay. A value over several lines, or with keys inside it, is edited as text. No date picker | `logic/front/edit.rs`, `logic/tests/front_edit.rs` |
| Templates (Bref's placeholders) | has | In `Templates` or `Modèles`, and in the folder that Obsidian's settings name | `store/vault.rs`, `shell/templates.rs` |
| Vim mode | has | Reads `.obsidian.vimrc`. What it covers is in `book/src/vim.md` | `views/editor/vim/`, `shell/vim.rs` |
| `.base` list view | has | Table layout only; its cells can be edited. What it covers is in `book/src/bases.md` | `crates/query`, `views/base/`, `shell/bases.rs` |
| Trash and recovery | partial | A restored item goes back to its folder. No older versions of a note | `store/trash.rs`, `shell/library.rs` |
| Word count | has | Nothing found | `views/editor/mod.rs:669`, `logic/search.rs:170` |
| Random note | has | | `shell/joining.rs` |
| Split and merge notes | has | After a split, a link to a heading of the part that left still names the first note | `shell/joining.rs`, `store/relink/merge.rs` |
| Saved window layouts | has | Named, for each vault. The sizes of the window itself are not kept in one | `shell/layouts.rs`, `logic/layouts.rs` |
| Agents (MCP) | has | Library tools, as planned | `mcp/` |
| Daily-note calendar | has | | `shell/sidebar.rs`, `shell/habits.rs` |
| Kanban | has, as Bref ships it | Nothing found | `book/src/boards.md` |
| Git on demand | has | Refused when the vault is the home folder or holds it | `platform/git.rs`, `shell/sync.rs` |

## 2. What an Obsidian user hits in the first hour

| Feature | State | Detail | Evidence |
|---|---|---|---|
| `[[Folder/Note]]` | has | With `[[Note.md]]`. A missing one is created in its folder, once the index has been asked for the name (`shell/missing.rs`). In the index: the very path, then from the folder of the note, then the end of a path, the same folder first, then the shortest path, then path order. The app's own list of notes does not know the folder of a plain name yet: it takes the note nearest the top | `store/index/names.rs`, `logic/wiki.rs` |
| Relink after a rename | has | Wikilinks and Markdown links, with or without a folder, `.md`, `%20` or `<…>`, written as they were. The app still renames through `vault::relink`, which follows a new name but not a new folder; `Index::rename_and_relink` follows both | `store/relink.rs`, `logic/markdown/relink.rs` |
| `[[#Heading]]` | has | And `[[#^block]]` | `logic/markdown/refs.rs` |
| `[text](note.md)` | has | Relative or from the top of the vault, with `#Heading`. `[text][label]` is not read | `logic/markdown/destination.rs` |
| `[[Note\|alias]]` in a table (escaped bar) | has | | `logic/markdown/wiki.rs` |
| Callouts | partial | Tinted by type. The fold mark (`[!note]-`) and the title are read, not used on screen. No icons, few types | `callout_parts` in `logic/markdown/mod.rs`, `ui/theme.rs` |
| Quotes without a space (`>text`) | has | | `classify` in `logic/markdown/mod.rs` |
| Footnotes `[^1]` | partial | Read, so they are neither links nor tags. Not drawn | `logic/markdown/refs.rs` |
| Math | partial | `$$` blocks work; only the first formula of a line is drawn | `mod.rs:668`, `views/editor/layout.rs:1116` [ran] |
| Mermaid | has | In triple-backtick fences | `views/editor/layout.rs` |
| `~~~` fences | partial | Links, tags and headings inside do not count, nor inside fences of four marks or more. The editor still draws such a block as text | `logic/markdown/fences.rs`; `is_fence` for the editor |
| Comments `%%` | partial | Links and tags inside do not count, nor inside `<!-- -->`. The text is still shown | `logic/markdown/scan.rs` |
| HTML in a note | missing | Only `<u>` and `<mark>` | [read] |
| Block refs `^id` | partial | Existing ids work in links and embeds. A block with no id does not get one | `logic/embed.rs`, `views/editor/completion.rs:108` |
| Aliases | has | `aliases:` and `alias:`, in any case and any form of YAML | `logic/markdown/front.rs` |
| Image size `![[p.png\|300]]` | has | On screen and in print; never wider than the text. Not set with the pointer | `Size::drawn` in `logic/markdown/picture.rs`, `views/editor/layout.rs` |
| Two images on one line | partial | All are read and indexed; only the first is drawn | `images` in `logic/markdown/picture.rs` |
| Nested tags `#a/b` | partial | Parsed, but shown flat | `logic/markdown/tag.rs` |
| YAML tag forms | has | `tags` or `tag`, in any case, as a list, a text with commas or spaces, over several lines, with comments. `B` and `b` are one tag | `front_tags` in `logic/markdown/front.rs` |
| Link completion | partial | Notes and aliases by plain substring, at most 6, with no ranking and no path for duplicates. `![[` offers images only | `views/editor/completion.rs:80` |
| Heading and block completion | has | After `#` and `#^`. Rereads the target from disk | `completion.rs:108` |
| Attachments folder | has | Pasted pictures and dropped files follow it; notes and folders dropped stay beside the note | `shell/habits.rs`, `views/editor/linking.rs` |
| `.obsidian` settings | has | Read when the vault opens, never written: new-note location, attachments, link style, excluded files, daily notes, templates folder. A change made meanwhile counts at the next opening. The index and the agents know only the `Templates` folder | `logic/obsidian.rs`, `platform/obsidian.rs`, `shell/habits.rs` |
| Daily notes | has | Folder, format and template of the vault. A link to a day more than 400 days away is not seen as a day | `shell/habits.rs`, `mcp/notes.rs` |
| Template formats `{{date:FORMAT}}` | has | Seconds are always `00` | `logic/moment.rs` |
| Folder notes | missing | `[[Folder]]` opens a list page | `shell/notes.rs:500` |
| Task states `[/]`, `[-]` | missing | Shown as plain bullets | [ran] |
| `.canvas` files | missing | Bref has its own drawings | [read] |
| `.MD`, `.markdown` | missing | Not listed at all | `platform/vault.rs:112, 193` [ran] |
| Notes that are not UTF-8 | partial | Listed with an empty body and refused on open. The health page calls them "Empty" beside a Trash button | `vault.rs:213`, `logic/health.rs:426`, `shell/health.rs:305` [ran the empty body, read the rest] |
| File changed outside while open | has | Lines are merged; on a clash the other version is kept in a conflict copy | `shell/notes.rs:340-363` |
| Symlinked folders | has | Followed even outside the vault; loops are stopped | `vault.rs:83-91` |
| Symlinked notes | broken | Outside changes are not noticed, and saving replaces the link with a plain file (D6) | [ran] |
| 21,000 notes | has, all in memory | Measured: 21,000 notes, 114 MB of text: 0.50 s to read, 132 MB of memory, 59 ms for a change check. Every launch rereads every file. Bref's own figure is 180 MB for 20,000 | [ran]; `book/src/performance.md` |

## 3. Data safety

### 3.1 Risks, worst first

| # | Severity | What happens | Evidence | Fix |
|---|---|---|---|---|
| D1 | **Loses a note** | On a disk that ignores case, changing `# plan` to `# Plan` writes `Plan.md` over `plan.md`, then deletes `plan.md`, which is the same file. The folder ended up empty. The same happens when a title differs from its file name only in accent encoding | `save`, `vault.rs:681-705` [ran under the imitation; unverified on a Mac] | When both names mean the same file, write in place, then rename. Never write then delete **Fixed:** the text is written in place, then the file is renamed (`store/vault.rs` `save`, `store/tests/names.rs`). Not run on a Mac |
| D2 | **Overwrites another note** | `name_taken` compares lowercase text only. With `Café.md` stored as NFD, renaming `other.md` to the NFC spelling was allowed and replaced the first note | `vault.rs:238-250` [ran under the imitation] | Compare NFC plus case fold, and rename with "do not replace" **Fixed:** names are compared whatever their case and accents, and a rename never replaces (`called` and `rename_new`, `store/tests/names.rs`) |
| D3 | **Renames files unasked** | Adding or changing the top heading switches on file-follows-title. The file is renamed and links across the vault rewritten. `README.md` becomes `My project, renamed.md` | `shell/notes.rs:390-392`, `vault.rs:265` [ran the naming, read the rest] | Off by default. Offer the rename instead. Obsidian does not tie the two together. **Fixed:** the setting `rename`, off by default, and only a file that had its title for a name (`shell/renames.rs`) |
| D4 | **Can overwrite unreadable text** | If an open, edited note becomes unreadable or non-UTF-8 on disk, the outside check answers "fine", and the save overwrites it | `take_outside`, `shell/notes.rs:341` [read] | On any read error, do not write. Keep a copy. **Fixed:** any error but "not found" stops the save and is said (`take_outside`) |
| D5 | **Loses outside edits** | Vault replace computes new text from memory, waits for the user to confirm, then writes without rereading the disk | `shell/search.rs:268-325` [read] | Compare the disk with the text the change was based on just before each write. **Fixed:** each note is read again and written only if unchanged since the count (`shell/replacing.rs`) |
| D6 | **Changes file attributes** | Every save makes a new file. Mode 0600 became 0644, so a private note became readable by others. A symlinked note became a plain file and its target kept the old text. A hard link was split. On macOS, Finder tags and creation date are probably lost [unverified] | `write`, `vault.rs:628` [ran] | Write through symlinks; copy mode, owner and extended attributes to the new file **Fixed:** a write follows the link and keeps the mode and the extended attributes (`platform/atomic.rs`). A hard link is not covered by a test |
| D7 | Rewrites other notes | Renaming a heading updates links in other notes on each autosave, so half-typed headings are written to other files. It has no guard for two notes with the same name | `vault.rs:298` [read] | Do it once, when the cursor leaves the heading, and skip ambiguous names. **Fixed:** once the cursor has left the heading, through the backlinks that reach this very note (`renames.rs`, `store/headings.rs`) |
| D8 | Half-finished rename | A kill during a relink leaves some notes updated and others not. It runs on the interface thread | `vault.rs:325` [read] | Journal the list of files and finish at next launch. **Fixed:** journalled and off the interface thread; a tab closing right after a title change is the one case that waits |
| D9 | Damages front matter | `set_front` with a byte-order mark added a second block before the first. On a block-text value it left the old lines behind. `Title: sub` was written without quotes, which is invalid YAML. A comment on the edited line was dropped. A CRLF note got one LF line | `front.rs:81-95` [ran] | Task 9. Use these as its failing tests, and refuse a block that cannot be edited safely. **Fixed:** one key is rewritten in place, with quotes when it needs them, and a block that cannot be edited safely is refused (`logic/front/`, `logic/tests/front_edit.rs`) |
| D10 | Mixes line endings | Fixed for agents, `capture` and Enter before the end of a line. Left: with the cursor at the very end of a CRLF line, the editor still inserts LF, for its cursor stands after the `\r` | `lists.rs`, `mcp/notes.rs`, `vault.rs` [ran]; `views/editor/edit.rs` [read] | Keep the editor's cursor before the `\r` |
| D11 | Leaves files behind | After a kill, `.bref-PID-N.tmp`, `.NAME.bref-part` and `.bref-export-*` stay forever. A rescan did not remove one. They are hidden, but git commits them | `vault.rs:506, 659` [ran for the first] | At launch, remove our own staging files whose process is gone. **Fixed:** `store::clean` at launch |
| D12 | Destroys `.gitignore` | A `.gitignore` that is not UTF-8 was replaced by `.trash/`. The folder it had excluded was then committed | `platform/git.rs:350-353` [ran] | Append bytes; stop on a read error. **Fixed:** bytes appended, one line at most (`platform/git.rs`) |
| D13 | Small race | Most "is the name free" checks are followed by a separate rename or copy, so a file created in between can be replaced | `vault.rs:250, 435`, `shell/menu.rs:209` [read] | "Do not replace" rename; `create_new` everywhere. **Fixed** for **Duplicate**, as for drops: the name is taken by creating the file (`duplicate` in `store/vault.rs`) |
| D14 | Power cut | The folder is not synced after a rename, so the rename itself may be lost. The old text would remain | `vault.rs:628` [read] | Sync the parent folder |

### 3.2 What happens to a note's bytes

- **Opened and never edited:** not written by a save; only a changed note is written [read]. Other features can still rewrite it: relink, heading rename, vault replace, health fixes, list-page cells, git merge and agents.
- **CRLF:** relink kept it [ran]. See D9 and D10 for where it is mixed.
- **Byte-order mark:** kept as text, but front matter, tags and the title behind it are not recognised [ran].
- **Final newline:** kept in the editor. `capture` and agent appends change the end of the note [read].
- **Not UTF-8:** relink and vault replace leave it alone. Replacing with the pattern `^` made no change on its empty body [ran].

### 3.3 Every place that writes, renames or deletes

Found by grep over non-test code. "Atomic" means temporary file plus rename.

| Place | Action | Can it hurt a note the user did not edit? |
|---|---|---|
| `platform/vault.rs:250` `rename`, `:271` `rename_note`, `:283` `retitle` | rename, change title line | D2, D13 |
| `vault.rs:298` `follow_heading`, `:325` `relink` | rewrite links, atomic | Yes, by design: D7, D8 |
| `vault.rs:355` `trash`, `:407` `restore`, `:414` `move_to_free` | move | No loss found. Fails across disks |
| `vault.rs:371` `save_icons` | writes `.bref-icons` | No |
| `vault.rs:447` `create_free`, `:492` `reserve` | create empty file | No. A kill leaves an empty file |
| `vault.rs:506` `copy_into`, `:536` `import` | copy in, remove own half copy | No |
| `vault.rs:576` `save_image`, `:590` `capture` | new image; append to daily note | `capture`: D10 |
| `vault.rs:628` `write`, `:681` `save` | atomic write; delete old name | D1, D6 |
| `shell/notes.rs:251, 352, 394` | remove own empty note; conflict copy; save | D1, D4 |
| `shell/search.rs:311, 332` | replace, undo | D5. Undo checks the disk first |
| `shell/listing.rs:126`, `shell/health.rs:177, 214-235` | property cell; health fixes | D9; trash of a "blank" non-UTF-8 note |
| `shell/templates.rs:88, 129`, `shell/files.rs:48, 96, 126`, `shell/menu.rs:131-210` | create, move, duplicate | D13 |
| `shell/diagrams.rs:38, 60, 173`, `shell/print.rs:79`, `platform/export.rs:7` | drawings, exports | D13 |
| `views/sheet/disk.rs:144-168` | CSV, atomic, keeps mode | Only the open table |
| `views/editor/clipboard.rs:45` | pasted image | No |
| `platform/git.rs:253, 310, 341-358` | add, commit, merge, conflict copy (not atomic), `.gitignore` | Merge rewrites notes; D12 |
| `mcp/notes.rs:368-740`, `mcp/draw.rs:157, 959`, `mcp/vault.rs:255` | agent edits, drawings, relink | D10 |

Good parts to keep: atomic writes with a flush to disk, three-way merge, conflict copies, deletion only to `.trash`, and no write under `.obsidian` found.

## 4. A whole home folder as the vault

### 4.1 What happens today

Test tree, made up: a 21,000-note vault, 20 projects with 30,000 package READMEs under `node_modules`, and 20,000 JSON files under `Library`. 92,345 folders in all.

| Measure | Vault alone | Home tree |
|---|---|---|
| Notes indexed | 21,000 | 51,000 |
| Other files listed | 0 | 80,000 |
| First scan | 0.50 s | 2.5 and 3.0 s |
| Change check (`fingerprint`) | 59 ms | 1.5 and 1.8 s |
| Rescan with nothing changed | 67 ms | 1.3 and 1.6 s |
| Rebuild the tree, all folders closed | 24 ms | 0.47 and 0.55 s |
| Copy the note list, done before each rescan | 6 ms | 36 ms |
| Memory of the probe after the scan | 132 MB | 343 MB |

All [ran]. A real home folder is often larger, and a cold disk slower [inferred].

| Topic | Finding | Evidence |
|---|---|---|
| Folders skipped | Only names starting with a dot. `.cache` and `.config` are skipped; `node_modules`, `Library`, `target`, `vendor` and cloud folders are not. No ignore list, no `.gitignore` | `vault.rs:104, 185` [ran] |
| Notes in hidden folders | Cannot be seen or opened from the tree, so "every Markdown file" is not met today | same lines [read] |
| Memory | Every `.md` is held whole, with no size limit | `vault.rs:213` [read] |
| Named pipes | A pipe called `something.md` makes the scan wait forever: files are read without checking they are regular files | `vault.rs:193-213` [ran: stopped by a 5 s limit] |
| Unreadable folders | The scan notes them and goes on | `vault.rs:176-181` [ran] |
| Watcher and permissions | One unreadable subfolder makes the whole Linux watcher fail | `vault.rs:141-152` [ran as an unprivileged user] |
| Watcher limit | Linux needs one watch a folder, hidden ones included. Limit here: 128,399; the test tree used about 92,000. Past the limit, the watcher fails as above | [ran below the limit, inferred past it] |
| After the watcher fails | Falls back to a full check every 200 times the check's length: about 5 minutes for this tree | `shell/library.rs:127` [read] |
| Busy folders | Any event outside hidden folders triggers a full check and, if a listed file changed, a full rescan. `Library` on a Mac changes all the time | `vault.rs:129`, `shell/library.rs:107-140` [read] |
| Symlinks and other disks | Loops are stopped. Links and mounts leading outside the home are followed, network disks included | `vault.rs:83-91` [read] |
| macOS privacy prompts | Entering Desktop, Documents or `Library` will probably ask for permission | [unverified] |
| Frozen window | `Shell::rescan` runs a full scan on the interface thread after a template, drop, merge or duplicate | `shell/library.rs:9` [read] |
| Same names | 30,000 notes are called README in the test tree. `[[README]]` goes to an arbitrary one, and link rewrites match by name across unrelated projects | `logic/wiki.rs:11` [ran the count, read the rest] |
| **Git** | Connecting runs `git init` and `git add -A`, then pushes. In a small test folder it committed and pushed `.ssh/id_ed25519` | `platform/git.rs:253, 341-358` [ran, to a local repository] |
| Backup | Archives the whole vault, here the whole home | `platform/backup.rs` [read] |

### 4.2 Design

Principle: **separate what can be opened from what is indexed.** Any regular text file under the root can be browsed to and edited. Only the folders the policy allows are scanned, watched, searched and linked.

**H1. One walk, one policy.** Three copies of the walk exist today (`fingerprint`, `rescan_full`, `capture`). Replace them with one in `crates/store`:

```rust
pub enum Profile { Notes, Folders }          // Folders = a home or a tree of projects
pub struct ScanPolicy {
    pub profile: Profile,
    pub skip_names: Vec<String>,             // whole folder names
    pub use_gitignore: bool,                 // Folders: true, Notes: false
    pub include: Vec<VaultPath>,             // indexed even if a rule says no
    pub exclude: Vec<VaultPath>,
    pub follow_outside_root: bool,           // Folders: false
    pub cross_devices: bool,                 // Folders: false
    pub max_indexed_bytes: u64,              // 5 MB; larger notes are listed, not parsed
}
pub enum Verdict { Index, ListOnly, Skip }
impl ScanPolicy { pub fn judge(&self, entry: &EntryInfo) -> Verdict; }   // pure
pub fn walk(root: &Path, policy: &ScanPolicy, sink: &mut dyn FnMut(Batch)) -> WalkReport;
```

- `judge` is pure and is the only place that decides. The scan, the watcher, search and the MCP server all use it.
- `walk` accepts regular files only (this fixes the pipe hang), sends batches of about 500 so the window fills as it goes, and returns the folders it could not read.
- Default `skip_names` in `Folders`: `node_modules`, `target`, `vendor`, `venv`, `__pycache__`, `dist`, `build`, `Library`, `Applications`, `AppData`. Hidden folders are skipped in both profiles.
- The `ignore` crate reads `.gitignore`; I believe it is MIT or Unlicense, so check before adding it [unverified].
- Choose `Folders` when the root is the home folder or a parent of it. Otherwise choose `Notes`. The user can change it.

**H2. Paths.** `VaultPath` as planned is NFC text. Keep it as the key for lookups, but store the exact name on disk beside it (`disk_name: OsString` in the index and in `list` results) and open files by that name. Otherwise an NFD file name on Linux cannot be opened, and task 7's fixture vault contains one. Two files that differ only in encoding need two keys: reject neither, and mark the second as ambiguous. The same column covers names that are not valid UTF-8.

**H3. Note bodies leave memory.** Remove `body` from `Note`. The index keeps path, size, date, hash, links, tags and properties. Text is read when a note is opened, embedded or searched. Search uses SQLite full-text search to find candidates, then reads those files. This also serves the 21,000-note budget, so it belongs in task 8.

**H4. Lazy tree.** The tree asks `Vault::list(folder)` when a folder is expanded. `list` shows skipped folders dimmed, and hidden ones behind a "show hidden" switch. Opening a file from a skipped folder works normally; it is just not indexed. `tree_rows` then handles visible rows only.

**H5. Watcher.**

- macOS: one recursive watch on the root; drop events with `judge` before doing any work.
- Linux: one watch a folder, added by `walk` for indexed folders only. An error on one folder is recorded and the rest go on.
- Budget: at most half of `max_user_watches`. Expanded folders and folders of open notes come first; a slow timed check covers the rest.
- Events carry paths to `Index::apply(&[VaultPath])`. No full rescan for one changed file.

**H6. Encoding.** A file is text if its first 8 KB has no zero byte and the whole file is valid UTF-8. Anything else opens read-only with its reason, or not at all if binary, and is never written. A note in the index carries `Readable`, `NotUtf8`, `TooLarge` or `Denied`, so the health page can no longer call it empty.

**H7. Writing.** Replace `write` and `save` with calls that say what they expect:

```rust
pub fn write(&self, p: &VaultPath, bytes: &[u8], expect: Expect) -> Result<Stamp, StoreError>;
pub enum Expect { Unchanged(Stamp), Absent }     // otherwise Err(ChangedOnDisk) or Err(NameTaken)
pub fn rename(&self, from: &VaultPath, to: &VaultPath) -> Result<(), StoreError>;
```

- `write` follows a symlink to its target only if policy allows it, copies mode and attributes, and syncs the parent folder.
- `rename` never replaces: `renameat2(RENAME_NOREPLACE)` on Linux, `renamex_np(RENAME_EXCL)` on macOS. A rename that changes only case goes through a temporary name.
- There is no "write the new name, delete the old" path at all.
- A small gap stays between the last check and the rename. No portable call closes it; the stamp makes it short.

**H8. Behaviour in `Folders`.**

| Feature | `Notes` | `Folders` |
|---|---|---|
| File follows title | Off; a setting | Off, no setting |
| Which `[[Note]]` wins | Path match, then same folder, then shortest path | Same, but only inside the nearest project (a folder with `.git` or `.obsidian`) |
| Relink on rename | Whole vault | That project, after showing the count |
| Vault replace | Whole vault | Current folder, after showing the files |
| Connect git, whole-vault backup | As Bref | **Refused**, with the reason. Offered for a folder inside |
| Trash | `.trash` | The system trash |

### 4.3 Functions to change

| Today | Change |
|---|---|
| `vault::fingerprint`, `rescan`, `rescan_full`, `capture`'s walk, `first_visit`, `is_dir` | Replace with `store::walk` and `Index::refresh` (H1, H3) |
| `vault::matters`, `watch` | Use `judge`; watch by folder on Linux; pass paths on (H5) |
| `vault::write`, `staging`, `save` | `Vault::write` with `Expect`; clean up at launch (H7) |
| `vault::name_taken`, `taken_by_other`, `free_path`, `rename`, `rename_note` | One name comparison; rename without replacing (H7) |
| `vault::relink`, `follow_heading`, `wiki::relink_set` | Journal, background thread, scope by profile (H8) |
| `vault::trash`, `restore` | Record the original folder; system trash in `Folders` |
| `Note`, `Note::from_text`, `NoteKey::of`, `wiki::resolve`, `wiki::by_key` | No body; NFC key; path links; stable choice between duplicates |
| `logic::tree::tree_rows`, `Shell::rows_source`, `push_names`, `show_palette` | Visible rows only; read from the index (H4) |
| `Shell::watch`, `rescan`, `sync`, `set_vault` | Batches and changed paths; nothing on the interface thread |
| `Shell::flush_one`, `take_outside`, `replace_in_vault`, `swap_notes` | Pass the stamp; stop on a read error (D4, D5) |
| `Shell::git_connect`, `git::connect`, `git::commit`, `Shell::backup_to` | Refuse at a home root; never `add -A` hidden folders without asking |
| `mcp::Vault::open`, `refresh`, `rescan` | Same walk and policy |

### 4.4 What to do now, and what can wait

The home folder is a secondary goal, so only what is costly to change later belongs in the first build.

- **Now, tasks 6 to 8:** H1 with both profiles in the type and only `Notes` tuned; H2; H3; H6; H7; watcher events as paths; the regular-file check; git and backup refused at a home root.
- **Later:** `.gitignore` support, the Linux watch budget, project-scoped links, the system trash and the settings page for rules.
- **Tests:** a home-shaped fixture with an ignored folder, an unreadable folder, a symlink loop, a link outside the root, a pipe named `x.md`, a non-UTF-8 note and a 50 MB note. Assert that the scan ends, the indexed set is exact, and no byte changes.

## 5. Suggested order for the parity gaps

1. **Done, but for the Mac.** D1 to D6, with task 7. Add tests for case-only titles, NFD names, mode 0600 and a symlinked note, and run them on the macOS CI machine.
2. **Done.** Path links, `[[#Heading]]`, relative Markdown links, the escaped bar in tables, and a stable choice between duplicate names. The index stores links, so settle this before task 8.
3. **Done.** Read (never write) `.obsidian` for the daily-note, template and attachment folders and the link style.
4. **Done.** The task 12 list: outgoing links, hover preview, random note, split and merge, named layouts.
5. Not in design section 6, so the owner decides: footnotes, `%%` comments, inline embeds, callout folding, heading folding, reading view, tag tree, `.canvas`. Image sizes are done.

## 6. Not checked

- Anything on macOS or Windows: real case-insensitive disks, Finder tags, privacy prompts, watcher behaviour.
- Anything on screen: Bref was not started and its test suite was not run here.
- A real home folder, a cold disk, network disks, and running out of watches.
- Killing Bref in the middle of a write. Those findings come from reading, apart from the leftover temporary file.
