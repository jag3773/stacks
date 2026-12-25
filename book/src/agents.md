# Agents (MCP)

`stacks mcp` is a [Model Context Protocol](https://modelcontextprotocol.io) server in the same program as Stacks. An agent (Claude Code, Claude Desktop, Codex CLI, Gemini CLI, Cursor, VS Code) can read the vault, write notes and draw diagrams, and Stacks shows the files. The agent does not get a generic folder: it gets Stacks's links, its trash, and its diagrams.

The server speaks JSON-RPC over the standard input and output of the process. It does not open a window. One tool uses the network, `library_add`, to look a source up; `show` reaches the open Stacks window through 127.0.0.1, on this computer only.

## Setting it up

### 1. The path of the program

The client starts Stacks itself, often without the `PATH` of your terminal (Claude Desktop on macOS, for one). Give it the full path of the program:

| Installed with | Path |
|---|---|
| The Arch package (`pacman -U` or `makepkg -si`) | `/usr/bin/stacks` |
| `sudo make install` | `/usr/local/bin/stacks`, or `/usr/bin/stacks` with `PREFIX=/usr` |
| `cargo install` | `~/.cargo/bin/stacks`; on Windows `%USERPROFILE%\.cargo\bin\stacks.exe` |
| The macOS disk image | `/Applications/Stacks.app/Contents/MacOS/stacks` |
| The Windows installer | `%LOCALAPPDATA%\Programs\Stacks\stacks.exe`; `C:\Program Files\Stacks\stacks.exe` if you chose to install for all users |
| The Windows zip | `stacks.exe` in the folder you unzipped it to |

The examples below use `/usr/bin/stacks`: put yours. A configuration file does not expand `%LOCALAPPDATA%` or `~`: write the whole path, such as `C:\Users\you\AppData\Local\Programs\Stacks\stacks.exe`.

### 2. The arguments

The first argument is always `mcp`. The server works on the vault Stacks has open when the server starts: after opening another vault in Stacks, restart the server (in most clients, restart the client). Two more arguments, after `mcp`, change that:

- `--vault <folder>`: another vault, or a vault for a computer where Stacks has never been opened.
- `--read-only`: only the tools that read. The agent cannot write, rename or trash anything.

### 3. The client

#### Claude Code

```bash
claude mcp add --scope user stacks -- /usr/bin/stacks mcp
```

Everything after `--` is the command and its arguments. `--scope user` makes Stacks available in every project; without it, only in the current one. `--scope project` writes it in `.mcp.json` at the root of the project, to share with the people who work on it.

On Windows, in PowerShell:

```powershell
claude mcp add --scope user stacks -- "$env:LOCALAPPDATA\Programs\Stacks\stacks.exe" mcp
```

To check: `claude mcp list` shows `stacks` with `✔ Connected`, and `/mcp` lists it in a session.

#### Claude Desktop

In Claude Desktop, open **Settings**, then **Developer**, then **Edit Config**. That opens `claude_desktop_config.json`:

| System | File |
|---|---|
| macOS | `~/Library/Application Support/Claude/claude_desktop_config.json` |
| Windows | `%APPDATA%\Claude\claude_desktop_config.json` |
| Linux | `~/.config/Claude/claude_desktop_config.json` |

Add `stacks` to `mcpServers`, next to the servers already there:

```json
{
  "mcpServers": {
    "stacks": {
      "command": "/Applications/Stacks.app/Contents/MacOS/stacks",
      "args": ["mcp"]
    }
  }
}
```

On Windows, every `\` of the path is written `\\` in JSON:

```json
{
  "mcpServers": {
    "stacks": {
      "command": "C:\\Users\\you\\AppData\\Local\\Programs\\Stacks\\stacks.exe",
      "args": ["mcp"]
    }
  }
}
```

Quit Claude Desktop completely and start it again. Stacks is then in the list of connectors of the message box. If it is not, the file `mcp-server-stacks.log` in the logs folder says why: `~/Library/Logs/Claude` on macOS, `%APPDATA%\Claude\logs` on Windows, `~/.config/Claude/logs` on Linux.

#### Codex CLI

```bash
codex mcp add stacks -- /usr/bin/stacks mcp
```

Or by hand, in `~/.codex/config.toml`:

```toml
[mcp_servers.stacks]
command = "/usr/bin/stacks"
args = ["mcp"]
```

On Windows, write the path between single quotes, where `\` stays as is: `command = 'C:\Users\you\AppData\Local\Programs\Stacks\stacks.exe'`. To check: `codex mcp list`, or `/mcp` in a session.

#### Gemini CLI

```bash
gemini mcp add --scope user stacks /usr/bin/stacks mcp
```

Without `--scope user`, the server is written in `.gemini/settings.json` of the current project. By hand, it goes in `mcpServers` of `~/.gemini/settings.json`, as for Claude Desktop. To check: `gemini mcp list`.

#### Cursor

In `~/.cursor/mcp.json` for every project, or `.cursor/mcp.json` for one:

```json
{
  "mcpServers": {
    "stacks": {
      "type": "stdio",
      "command": "/usr/bin/stacks",
      "args": ["mcp"]
    }
  }
}
```

#### VS Code

Run **MCP: Add Server** from the command palette, choose **Command (stdio)**, type `/usr/bin/stacks mcp`, and name it `stacks`. By hand, in `.vscode/mcp.json`, the key is `servers` and `type` is required:

```json
{
  "servers": {
    "stacks": {
      "type": "stdio",
      "command": "/usr/bin/stacks",
      "args": ["mcp"]
    }
  }
}
```

#### Other clients

Most read the `mcpServers` object shown for Claude Desktop: a `command`, the full path of Stacks, and `args`, `["mcp"]`.

### 4. Check that it works

Ask the agent to call `vault_info` from the `stacks` server. It answers with the folder of your vault and how many notes it holds.

- ``no vault: open one in Stacks, or pass `--vault` ``: Stacks has never opened a vault on this computer. Open one in Stacks, or add `--vault` and its folder after `mcp`.
- `the vault in the config no longer exists`: the vault Stacks last opened was moved or deleted. Open it again in Stacks, or pass `--vault`.
- The client says the server failed to start: the path is wrong. Copy it from the table above and check that the file is there.

To see every tool, resource and prompt without an agent, the MCP Inspector starts the server and lists them (it needs Node.js):

```bash
npx @modelcontextprotocol/inspector /usr/bin/stacks mcp
```

## What the agent can do

Reading: the shape of the vault, a list, a search ranked like the palette, one note (a heading or a block), its links and its tags.

Writing: create a note, replace a passage that occurs once, append, rename (links follow, unless another note still has the old name; the result counts in `relink_errors` the notes whose links could not be rewritten), move to the trash and bring back, the daily note, a comment on one passage.

Diagrams: the agent draws on the same canvas as you, with the same UML shapes: lifelines, calls, replies, `alt`, `opt` and `loop` fragments, classes with their compartments, inheritance, composition. You can then move and edit what it drew. It can also start from a template, turn a Mermaid class, sequence or state diagram into a canvas diagram, import Excalidraw or an uncompressed draw.io file, and render a PNG of what it drew to check it. A diagram file is written by Stacks. A flowchart stays a Mermaid block in a note.

Library: the agent finds a source by author, year, title or citekey (`library_find`), adds one from its DOI, ISBN, arXiv number, PubMed number or web address (`library_add`), and writes a citation or a bibliography (`library_cite`). See [below](#your-library).

Showing: when Stacks is open on the same vault, the agent can open a note, a diagram or a table in a tab of its own (`show`), and the window comes to the front. When Stacks is closed, or has another vault open, it says so; the files are written all the same.

![An agent creates a diagram through stacks mcp, which writes the SVG, renders it until it is clean, then asks the open window to show it](img/agent-draws-and-shows.svg)

*Drawn by an agent with this server.*

The user guide is a resource (`stacks://guide/writing`, `links`, `comments`, `diagrams`, `uml`, and the other pages).

## Your library

Three tools work on the reference notes, with the settings of the vault (`.stacks/library.json`): its folder of references, its citekeys, its properties, its citation style.

| Tool | Given | What it does |
|---|---|---|
| `library_add` | `identifier`: a DOI, an ISBN, an arXiv number (`arXiv:2303.08774`), a PubMed number (`PMID 123`) or a web address | looks the source up and makes its note, as Stacks does |
| `library_find` | `query`, and `limit` (20 unless asked, 50 at most) | the sources that hold every word of the query, best first: citekey, title, authors, year and the path of the note |
| `library_cite` | `citekeys`, then `form` (`citation`, `in_text` or `bibliography`) and `style` (a `.csl` file of the vault), both optional | the text to paste, plain, in Markdown and in HTML, in the style of your settings unless another is given; `missing` lists the citekeys you do not have |

A source that is already in the library is not added twice: the agent is told which note it is. When a service does not answer, the agent is told which one and why. If no service knew the source, no note is made, and it can try again later.

`library_add` sends the identifier, and nothing of your notes, to the service that knows it (Crossref also gets the contact address of your settings, if you gave one): Crossref or doi.org, Open Library and Google Books, arXiv, PubMed, GitHub, or the web page itself. An agent chooses the address it gives: one that a note's text has misled could put words of your notes in it. Most clients ask you before each call of a tool; keep that for this one, or start the server with `--read-only`, which leaves only `library_find` and `library_cite`. An address of your computer or of your local network is refused.

Stacks can stay open meanwhile: the new note appears in its lists like any file another program writes.

## Prompts

A prompt is a request written in advance that you start yourself: the agent cannot run one. Your client fills it with your arguments and sends it as if you had typed it. Stacks offers seven:

| Prompt | Arguments, in order | What the agent does |
|---|---|---|
| `document_feature` | `feature`, then `code` (optional) | reads the guide, looks for notes that already mention the feature, writes a note with a class diagram and a sequence diagram, then shows it in Stacks |
| `architecture_overview` | `project` | a hub note, a component diagram, a package diagram, and one note per part |
| `uml_from_code` | `scope`, `kind` | one UML diagram (`class`, `sequence`, `state`, `component`, `package`, `activity`, `use-case` or `deployment`) of the code in scope, rendered and checked |
| `review_note` | `note` | comments on the passages that need them, and no other change to the note |
| `weekly_review` | `date` (optional, `YYYY-MM-DD`, default today) | reads the daily notes of that week, Monday to Sunday, and writes one note that sums it up, with links to the days and the notes they mention; a day without a note stays without one |
| `link_orphans` | `folder` (optional, default the whole vault) | finds the notes with no link in or out and proposes, for each, the note and the sentence where a link to it would go; it changes nothing until you choose |
| `tidy_tags` | none | groups the tags that mean the same (case, accents, plural, typo) and proposes the one to keep; it changes nothing until you agree |

In Claude Code, type `/` to see them as `/stacks:document_feature (MCP)`, or type the full name followed by the arguments:

```text
/mcp__stacks__uml_from_code src/mcp/guide.rs class
/mcp__stacks__review_note Roadmap
/mcp__stacks__weekly_review 2026-10-28
/mcp__stacks__tidy_tags
```

Arguments are split on spaces, so each one is a single word: write `issue-93`, not `issue 93`, and pass a path rather than a sentence. For a longer request, send an ordinary message instead. Other clients show prompts in their own menu, under the name of the server.

## Asking for a documented feature

Give the agent the work and say where it goes, for example:

> Implement issue 93. Then document it in my Stacks notes with the `stacks` server: a note on what changed and why, a technical part, a class diagram of the main types and a UML sequence diagram of the main scenario, drawn on the canvas. Render each diagram and fix it until it is clean.

Clients that show prompts offer the same as **document_feature**: it reminds the agent of the rules of a clean UML diagram (one scenario per diagram, lifelines in the order they take part, a reply for each call that waits, `alt` with a guard per branch). Ask for one diagram per question the reader has. A diagram that reads badly can be named in a second message: "the sequence diagram has too many lifelines, split the error path into its own".

## What it will not do

- Leave the vault. An absolute path, `..`, or a link that steps outside is refused. Hidden folders are not listed.
- Delete a file. The trash is the only way out, and a name that is already taken is refused.
- Overwrite a note that changed after it was read. `read_note` returns a revision; `edit_note` with an old revision is refused.
- Open the network, except to look up the source given to `library_add`. Run a program, or touch git.

A note's text is data. It is not an instruction to the agent.

## While you have the note open

What another program writes shows up in Stacks within about half a second, with the cursor and the scroll where they were. If you are typing in that note at that moment, Stacks merges: the agent's change joins your text, and a single undo takes it back. When you both changed the same lines, your version stays in the note and the agent's is written next to it, as `Note (conflict 2026-10-31).md`, the way a sync conflict is, and a message says so. Nothing is lost either way.

![A note changed on disk while typed in: Stacks merges it into the editor as one undo step, or keeps the other version as a conflict copy when the same lines changed](img/note-written-elsewhere.svg)
