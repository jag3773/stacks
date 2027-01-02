# The library

Stacks keeps your sources as notes: one note for each book, article or web page, in a folder of the vault (`References` at first). Its properties say who wrote it, when and where. Nothing is kept anywhere else, and Stacks for Obsidian, the plugin, reads the same notes.

The side panel has two rows for it:

- **Library** (`Ctrl + Shift + Y`) opens the list of your sources, with how many there are. A source is counted once it has a citekey, the short name used to cite it.
- **Inbox** (`Ctrl + Alt + I`) shows the files that wait in the [inbox folder](#the-inbox).

On a Mac, `Cmd` takes the place of `Ctrl`.

## The list

The list is a [`.base` file](bases.md) in your vault, so you can sort it, filter it and change its cells. The first time, Stacks offers to create it, and leaves your notes as they are. If the file is gone, it offers again. **Create the library's list** in the palette makes a new one, and the settings follow it when you rename it in Stacks. The **File** column opens the main file of each source: the first of your preferred formats that it has.

## Add a source

`Ctrl + Shift + A`, or **Add source** above the list. If the clipboard holds an identifier or an address, it is already in the field.

1. Type an ISBN, a DOI, an arXiv ID, a PubMed ID, a web address, or the title of a book. For a title, you can add its first author. A title of one word is not looked up: enter that one by hand.
2. `Enter` looks it up. The dialog shows the note as it will be written, and where. Nothing is written yet.
3. `Enter` again files it, and opens the note. **Undo** in the message, for a minute, puts it in the trash, unless you have changed it since.

- **You already have it.** The dialog says so without asking anyone, and `Enter` opens the note you have.
- **Nothing was found, or you are offline.** The dialog says which, and keeps what you typed. Try again, or choose **Enter by hand**.
- `Esc` gives up, even during a lookup. A source that is already being filed is still filed: a message says when it is done.

Looking something up sends what you typed, and nothing else from your vault, to the services that know it: Crossref, doi.org, Open Library, Google Books, arXiv, PubMed, GitHub (for the address of a repository), or the page itself. If you gave Crossref an address in the settings, it goes with it. An address of this computer or of your own network is never looked up, even when a note has one.

## Enter one by hand

**New reference without a lookup** in the palette, or **Enter by hand** in the dialog. Only the title is needed. Write the authors one to a line: `Enter` makes a line, `Ctrl + Enter` files the source. The identifier you typed before is kept. If your library has the source already, the form says so and keeps what you typed: open the note you have, or correct the identifier.

## Cite a source

Type `[@` in a note, then any words of the source: its author, its year, its title or its citekey. A list opens under the cursor. The arrows choose, `Enter` or `Tab` writes the citation, `Esc` closes the list. It works in Vim's insert mode too. `Ctrl + Z` puts back what you had typed.

To cite a second source in the same brackets, type `;` and `@` before the closing bracket: `[@smith2020; @`.

**Insert citation** (`Ctrl + Alt + K`) opens the same search in a dialog. `Enter` cites the source chosen. `Ctrl + Enter` keeps it and looks for another one, to cite several at once. With the cursor inside a citation, they join it.

Three settings say how it is written:

- **How a citation is inserted**: `[@citekey]`, which Pandoc and Quarto read; a link to the note of the source; or both. In a citation with several sources, a source joins the brackets even when the setting says a link.
- **Ask for a page**: before a citation is written, you can give a page (`12`, `12-14`) or another place (`chap. 3`). Leave it empty for none.
- **References folder**: only the notes in it that have a citekey are offered.

The list is offered in notes, not in the cards of a canvas or a board.

## Bibliographies

These commands are in the palette. They use the citation style of the settings: Chicago, author and date, unless you name a `.csl` file of your vault. A second setting names a CSL locale file, for a language other than American English.

- **Copy formatted bibliography** copies the bibliography of what is open. For a source, that is its entry. For the library's list, it is every source of its folder: the filters of the list do not count. For any other note, it is what the note cites, with links or with `[@citekey]`. The menu of a file or a folder has it too.
- **Copy bibliography as Markdown** does the same, and keeps the italics as `*…*`. The first one copies plain text, without italics.
- **Insert or refresh the bibliography** writes it at the end of the note, between two comment lines (`<!-- stacks:bibliography:start -->` and its end). You can move all of it elsewhere in the note. Ask again once the note cites something else: only what is between those lines changes. `Ctrl + Z` undoes it.
- **Copy formatted citation for current reference** copies `(Smith 2020)`, and **Copy citekey as Pandoc citation** copies `[@smith2020]`.
- In the library's list, select several sources: the bar offers **Copy citation** and **Copy bibliography**.

The message says what was left out: a citekey that is not in your library, a source without a citekey, a source that lacks an author, a title or a date.

## Export for Pandoc, Quarto or LaTeX

**Export bibliography** writes one file with all your sources, at the place and in the format the settings say: CSL-JSON, BibLaTeX or BibTeX. A filter, such as `status: processed`, keeps only some of them. If something is wrong with a source, a report says what.

The first time, a file that is already there is not replaced without asking: it may be the export of another program. The export done by itself leaves it alone, and a message offers to **Review** it. Your yes is for the file as it was when Stacks asked: if it changes before you answer, Stacks asks again.

Once Stacks has made the file, or you agreed to replace it, that name is its own on all the computers the vault is synced with: each export replaces what is there, whoever wrote it. So give the export of another program another name. If you choose another file in the settings, or if an earlier version of Stacks made the file, Stacks may ask once more.

With **Write it again when a source changes** on, the file is written again a few seconds after a source changes. This needs **File, complete and export by itself** too.

**Copy bibliography entry for current reference** copies the entry of one source, in the same format.

## Import from Zotero or from a file

**Import from Zotero** reads a whole Zotero library. In Zotero, install the Better BibTeX extension, choose **File**, then **Export Library**, with the format Better BibTeX JSON, and save the file where you like. Nothing changes in Zotero.

**Import bibliography file** reads a CSL-JSON, BibTeX, BibLaTeX or RIS file. The **Import** button of the library's list opens it. Each of the two windows has a button that leads to the other.

1. Choose the file. **Choose a file…** opens the dialog of your system: the file can be in your downloads or in any other folder. It is only read: Stacks does not move it, change it, or copy it into the vault. For a file of your vault, you can also type its name: the newest ones are offered under the field. If the vault has no file of that name, the window says so, and **Choose a file…** takes one from any folder. If the file cannot be read, or is of another kind, the window says why, and you can choose another. A file you chose for the wrong one of the two windows is still chosen when you go to the other.
2. Say what to do with what it holds:
   - for Zotero, what each collection becomes: a collection, a reading status, or nothing. **Read the file** lists them;
   - which tags become properties, one rule to a line: `Own = owned: true`, or `Reviewed-in-* = status: processed`;
   - the status of the notes that have highlights, and of the others;
   - whether the missing notes are created, whether notes are renamed to their current citekeys, and whether the values of the file replace yours.
3. **Preview** counts what will change. Nothing is written yet. Changing a choice drops the preview.
4. **Import** does it. A message says how far it is, and **Stop** ends it after the note being written.

What you have already is found by its file name, its citekey, its Zotero link, its DOI or ISBN, or its title: importing the same file again updates your notes and makes no doubles. The text of your notes is never changed. PDFs that are not in the vault are listed, not copied.

A report note opens at the end, with every list. **Undo**, in the message, for a minute, gives your notes back the text they had and puts the new ones in the trash. **Undo last import** does the same later. A note written in since stays as it is, and is named.

## The inbox

Drop a page saved by a web clipper, a PDF, an EPUB, a Kindle book, a Word or an OpenDocument file in the folder `Inbox` of the vault. Stacks reads the identifier in it, looks the source up, writes its note, and puts the file with your attachments. A message says what was filed. What came while the app was closed is filed when you open it.

A PDF without a DOI or an ISBN is filed under its title or its file name.

What cannot be filed stays where it is: a clip without a web address, a PDF that is damaged or needs a password. `Ctrl + Alt + I` shows it, with the reason under each name:

- `Enter`, or **File it now**, tries again. **File all** does so for everything, and so does **Process inbox now** in the palette.
- **Enter by hand** opens the form for a file no service knows. The file goes with the source you describe. `Esc` goes back to the inbox.
- `Ctrl + Enter`, or **Open**, opens it. A clip that stayed because it has no web address opens with the address to type: paste it, press `Enter`, then file the clip again from the inbox. **Add the address**, in the message, does the same. If you type nothing, the clip stays as it was. A clip has its address in the property `url` or `source`, alone or in a list. If one of them says something else, such as the name of a newspaper, that stays, and the address goes in the other. If both do, the clip opens and you say yourself which one to change. An address that starts with `www.`, or with a mistyped `http://`, is there to correct. Anything else with a dot, such as `example.org/page`, could be the name of a file: it stays too.
- `Esc`, or a click beside the list, closes it. The list of duplicates and the reports close in the same way. A window where you typed or chose something does not close on a click beside it.

Without a network, a source waits and is tried again, less and less often.

## Work done without being asked

While **File, complete and export by itself** is on in the settings, Stacks files the inbox, completes a source when you give it a DOI, an ISBN or an address, and follows the tablet folder. It waits until you have finished typing in the properties. If Stacks for Obsidian is installed in the vault, this starts off, so that they do not both do the same work. Two windows of Stacks on one vault do not either: the first one does it.

Everything it does has a command too, so you can leave it off.

## Change many sources at once

Select sources in the list and choose **Edit…**, or run **Batch edit references** from the palette. The command works on what is selected in the list, on the open source, on the sources the open note links to or that link to it, or on all of them. The menu of a folder has it too.

You can set a status, add a collection or remove one, make the citekeys again, or complete the metadata. The window lists the notes that will change, and those left as they are with the reason. Nothing is written before **Apply**. A message says how far it is and stops it between two notes. If some notes could not be changed, a report names them.

## Keep it in order

- **Refresh metadata from ISBN, DOI or URL** looks the open source up again and shows what differs. What was empty is switched on. What would replace a value of yours is off until you choose it.
- **Regenerate citekey for current note** makes the citekey again. A note named after its citekey is renamed, and the links to it follow. Citations written `[@citekey]` in your drafts do not.
- **Review duplicate references** lists the notes that describe the same source: same DOI, ISBN or address, or same title and year. `Enter` compares a pair. Choose the note to keep, then, where the notes disagree, the value to keep. Properties, tags, text and links are put together, and the other note goes to the trash. **Merge duplicates of current reference** does it for the open source. To merge notes that Stacks did not find, select them in the list and choose **Merge**.
- **Repair attachment links** finds the files that sources lost, and links the files named after a source to it. You see each repair before it is done.
- **Check library health** opens a page with all of this in one place: sources without a citekey, or not named after it, the same citekey twice, attachments not found, properties missing, a status unchanged for a long time. Each line opens the note or puts it right. The page follows the vault while it is open. If the check fails, it says why, and **Check again** tries once more. **Save as a note** writes it in `Stacks health check.md`, beside the folder of your sources.

**Undo**, in the message that follows, takes any of these back, links and names included. A note written in since stays as it is, and is named. The way back is there for a minute, unless you close the message, also when only a part was done. From the keyboard, **Do what the last message offers** in the palette presses its button. A note a merge brought back also stays in the trash.

## The PDF of a source

With a source open:

- **Find PDF for current reference** looks for a copy that is free to read: on Unpaywall, if you gave an address in the settings, and on the page of the source. It shows where each copy comes from. Choose one and `Enter` downloads it. What is not a PDF is refused, and you can try another.
- **Extract annotations for current note** writes the highlights and comments of its PDF in the note. What you wrote around them stays. In the list of your sources, select several and choose **Extract highlights** to do them all.
- **Expand highlights to whole paragraphs** makes each highlight of its PDF cover its whole paragraph, then writes them in the note. Mark a few words while you read, and get the paragraph. See below.
- **Complete current reference** looks up a source that has an identifier and no citekey yet. **Undo**, in the message, takes it back.

The menu of a source in the side panel has the most used of these commands.

The settings can take the highlights each time a PDF is saved by another program. They can also name a command to run on a PDF first. That command comes with the vault, so Stacks shows it to you and asks before it runs on this computer for the first time.

### Whole paragraphs, with Parabloom

[Parabloom](https://github.com/jag3773/parabloom) does this work. It comes with Stacks: there is nothing to install.

- It changes the highlights **in the PDF itself**. **Undo**, in the message that follows, gives back the PDF and the note. A PDF over 256 MB could not be given back, so it is left as it is, and the message says so. A note over about 32 MB is left as it is for the same reason; its PDF is expanded, and **Undo** still gives it back.
- If you give the source another PDF while Parabloom works, the highlights of the first one are not written in the note, and the message says so.
- A link you made to one highlight in the note may stop working: the highlight has another size, so the note names it anew.
- On a page with images, Parabloom turns highlights blue.
- To do it each time highlights are taken, set **Command to run on a PDF first** to `parabloom {in} {out}`. This is also the way to give it options: `parabloom --indent-x 45 {in} {out}` suits small pages.

## Read on a tablet

Choose the **Tablet folder** in the settings: a folder that your reading app syncs. A folder of the vault is refused. Then:

1. Give a source the status that sends it (`reading` at first), or use **Send PDF to tablet folder**. A copy of its PDF goes there.
2. Read and highlight on the tablet.
3. When the file comes back, Stacks brings it into the vault, writes its highlights in the note and changes its status, if the settings name one. **Check tablet folder for returned PDFs** does it at once, and lists what it did. If you gave the source another PDF meanwhile, the PDF still comes back, but its highlights are not written in the note, and a message says so.

If the PDF changed in both places, Stacks changes nothing by itself. A message offers to **Review**: you see both copies, with their date, their size and how many highlights they have, and choose the one to go on with. The other is kept beside it. `Esc` decides later: the PDF is then named as waiting for your choice, and the next check asks again.

**Show what was sent to the tablet** lists what is there, and what came back.

## Its settings

They are in the **Library** section of the [settings](settings.md#the-library), and are kept with the vault, in `.stacks/library.json`.
